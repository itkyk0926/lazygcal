use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{DateTime, Duration, Utc};
use rand::RngCore;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::sync::Mutex;
use url::Url;

const DEFAULT_AUTH_URI: &str = "https://accounts.google.com/o/oauth2/auth";
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";

pub const SCOPE_CALENDAR: &str = "https://www.googleapis.com/auth/calendar";
pub const SCOPE_MEET_READONLY: &str = "https://www.googleapis.com/auth/meetings.space.readonly";
pub const SCOPE_MEET_SETTINGS: &str = "https://www.googleapis.com/auth/meetings.space.settings";
pub const SCOPE_CONTACTS_READONLY: &str = "https://www.googleapis.com/auth/contacts.readonly";
pub const SCOPE_CONTACTS_OTHER_READONLY: &str =
    "https://www.googleapis.com/auth/contacts.other.readonly";
pub const SCOPE_DIRECTORY_READONLY: &str = "https://www.googleapis.com/auth/directory.readonly";

#[derive(Debug, Clone, Deserialize)]
struct CredentialsWrapper {
    installed: Option<ClientCredentials>,
    web: Option<ClientCredentials>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ClientCredentials {
    pub client_id: String,
    #[serde(default)]
    pub client_secret: Option<String>,
    #[serde(default = "default_auth_uri")]
    pub auth_uri: String,
    #[serde(default = "default_token_uri")]
    pub token_uri: String,
}

fn default_auth_uri() -> String {
    DEFAULT_AUTH_URI.to_string()
}

fn default_token_uri() -> String {
    DEFAULT_TOKEN_URI.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenStore {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
    pub expires_at: DateTime<Utc>,
    #[serde(default)]
    pub scope: Option<String>,
    #[serde(default)]
    pub token_type: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    token_type: Option<String>,
}

pub fn load_credentials(path: &Path) -> Result<ClientCredentials> {
    let text = fs::read_to_string(path).with_context(|| {
        format!(
            "OAuth2 credentials file not found at {}.\n\
             Download a Desktop App OAuth client JSON from GCP Console and save it there,\n\
             or run with `--demo` to explore offline.",
            path.display()
        )
    })?;
    let wrapper: CredentialsWrapper = serde_json::from_str(&text)
        .with_context(|| format!("Invalid OAuth2 client JSON in {}", path.display()))?;
    wrapper.installed.or(wrapper.web).ok_or_else(|| {
        anyhow!(
            "Expected top-level \"installed\" (or \"web\") key in {}",
            path.display()
        )
    })
}

pub fn load_token(path: &Path) -> Result<Option<TokenStore>> {
    if !path.exists() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)
        .with_context(|| format!("Failed to read token file {}", path.display()))?;
    let token: TokenStore = serde_json::from_str(&text)
        .with_context(|| format!("Invalid token JSON in {}", path.display()))?;
    Ok(Some(token))
}

pub fn save_token(path: &Path, token: &TokenStore) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create directory {}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(token).context("Failed to serialize token")?;
    fs::write(path, json).with_context(|| format!("Failed to write {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let perms = fs::Permissions::from_mode(0o600);
        fs::set_permissions(path, perms)
            .with_context(|| format!("Failed to set 0600 permissions on {}", path.display()))?;
    }
    Ok(())
}

pub fn delete_token(path: &Path) -> Result<bool> {
    if path.exists() {
        fs::remove_file(path).with_context(|| format!("Failed to remove {}", path.display()))?;
        Ok(true)
    } else {
        Ok(false)
    }
}

pub fn requested_scopes(
    enable_meet_api: bool,
    enable_people_api: bool,
    enable_directory_api: bool,
) -> Vec<&'static str> {
    let mut scopes = vec![SCOPE_CALENDAR];
    if enable_meet_api {
        scopes.push(SCOPE_MEET_READONLY);
        scopes.push(SCOPE_MEET_SETTINGS);
    }
    if enable_people_api {
        scopes.push(SCOPE_CONTACTS_READONLY);
        scopes.push(SCOPE_CONTACTS_OTHER_READONLY);
    }
    if enable_directory_api {
        scopes.push(SCOPE_DIRECTORY_READONLY);
    }
    scopes
}

fn generate_random_urlsafe(bytes_len: usize) -> String {
    let mut bytes = vec![0u8; bytes_len];
    rand::rng().fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn pkce_challenge(verifier: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(hasher.finalize())
}

pub async fn run_login_flow(
    credentials_path: &Path,
    token_path: &Path,
    enable_meet_api: bool,
    enable_people_api: bool,
    enable_directory_api: bool,
) -> Result<TokenStore> {
    let creds = load_credentials(credentials_path)?;
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .context("Failed to bind local OAuth callback listener on 127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    let redirect_uri = format!("http://127.0.0.1:{port}/callback");

    let verifier = generate_random_urlsafe(48);
    let challenge = pkce_challenge(&verifier);
    let state = generate_random_urlsafe(24);
    let scopes = requested_scopes(enable_meet_api, enable_people_api, enable_directory_api).join(" ");

    let mut auth_url = Url::parse(&creds.auth_uri).context("Invalid auth_uri in credentials")?;
    auth_url
        .query_pairs_mut()
        .append_pair("client_id", &creds.client_id)
        .append_pair("redirect_uri", &redirect_uri)
        .append_pair("response_type", "code")
        .append_pair("scope", &scopes)
        .append_pair("access_type", "offline")
        .append_pair("prompt", "consent")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state);

    let url_str = auth_url.to_string();
    eprintln!("Opening browser for Google OAuth2 authorization...");
    eprintln!("If the browser does not open automatically, visit:\n{url_str}\n");
    let _ = open::that(&url_str);

    let (code, returned_state) = wait_for_oauth_callback(&listener).await?;
    if returned_state != state {
        bail!("OAuth2 state mismatch; aborting login for security.");
    }

    let http = Client::new();
    let mut form_params = vec![
        ("code", code),
        ("client_id", creds.client_id.clone()),
        ("redirect_uri", redirect_uri),
        ("grant_type", "authorization_code".to_string()),
        ("code_verifier", verifier),
    ];
    if let Some(ref secret) = creds.client_secret {
        form_params.push(("client_secret", secret.clone()));
    }

    let resp = http
        .post(&creds.token_uri)
        .form(&form_params)
        .send()
        .await
        .context("Failed to exchange authorization code for tokens")?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        bail!("OAuth2 token exchange failed ({status}): {body}");
    }

    let parsed: TokenResponse = resp
        .json()
        .await
        .context("Failed to parse OAuth2 token response")?;

    let expires_at = Utc::now() + Duration::seconds(parsed.expires_in.unwrap_or(3600));
    let token = TokenStore {
        access_token: parsed.access_token,
        refresh_token: parsed.refresh_token,
        expires_at,
        scope: parsed.scope,
        token_type: parsed.token_type,
    };
    save_token(token_path, &token)?;
    Ok(token)
}

async fn wait_for_oauth_callback(listener: &TcpListener) -> Result<(String, String)> {
    loop {
        let (mut stream, _) = listener
            .accept()
            .await
            .context("Failed waiting for OAuth callback")?;
        let mut buf = vec![0u8; 8192];
        let n = stream.read(&mut buf).await.unwrap_or(0);
        if n == 0 {
            continue;
        }
        let req = String::from_utf8_lossy(&buf[..n]);
        let Some(first_line) = req.lines().next() else {
            continue;
        };
        let Some(path) = first_line.split_whitespace().nth(1) else {
            continue;
        };
        // Ignore favicon requests
        if path.starts_with("/favicon") {
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n")
                .await;
            continue;
        }
        let full_url = Url::parse(&format!("http://127.0.0.1{path}"))
            .context("Malformed callback request URI")?;
        let mut code = None;
        let mut state = None;
        let mut error = None;
        for (k, v) in full_url.query_pairs() {
            match k.as_ref() {
                "code" => code = Some(v.into_owned()),
                "state" => state = Some(v.into_owned()),
                "error" => error = Some(v.into_owned()),
                _ => {}
            }
        }
        if let Some(err) = error {
            let html = format!(
                "<html><body><h2>Authorization failed</h2><p>{err}</p><p>You may close this tab.</p></body></html>"
            );
            let resp = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                html.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            bail!("OAuth2 authorization error: {err}");
        }
        let (Some(code), Some(state)) = (code, state) else {
            let html = "<html><body><h2>Missing code or state</h2></body></html>";
            let resp = format!(
                "HTTP/1.1 400 Bad Request\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
                html.len()
            );
            let _ = stream.write_all(resp.as_bytes()).await;
            bail!("OAuth2 callback did not include code and state parameters");
        };

        let html = "<html><body style=\"font-family:sans-serif;background:#131314;color:#e3e3e3;padding:2rem;\"><h2>lazygcal authenticated</h2><p>You can close this browser tab and return to your terminal.</p></body></html>";
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{html}",
            html.len()
        );
        let _ = stream.write_all(resp.as_bytes()).await;
        return Ok((code, state));
    }
}

pub struct OAuthClient {
    creds: ClientCredentials,
    token_path: PathBuf,
    http: Client,
    token: Mutex<TokenStore>,
}

impl OAuthClient {
    pub fn from_files(credentials_path: &Path, token_path: &Path) -> Result<Self> {
        let creds = load_credentials(credentials_path)?;
        let token = load_token(token_path)?.ok_or_else(|| {
            anyhow!(
                "No saved OAuth2 token found at {}.\n\
                 Run `lazygcal auth login` first, or start with `lazygcal --demo`.",
                token_path.display()
            )
        })?;
        Ok(Self {
            creds,
            token_path: token_path.to_path_buf(),
            http: Client::new(),
            token: Mutex::new(token),
        })
    }

    pub async fn valid_access_token(&self) -> Result<String> {
        let mut guard = self.token.lock().await;
        if guard.expires_at > Utc::now() + Duration::seconds(60) {
            return Ok(guard.access_token.clone());
        }
        let refresh = guard
            .refresh_token
            .clone()
            .ok_or_else(|| anyhow!("OAuth2 token expired and no refresh token is stored. Run `lazygcal auth login`."))?;

        let mut form_params = vec![
            ("grant_type", "refresh_token".to_string()),
            ("refresh_token", refresh.clone()),
            ("client_id", self.creds.client_id.clone()),
        ];
        if let Some(ref secret) = self.creds.client_secret {
            form_params.push(("client_secret", secret.clone()));
        }

        let resp = self
            .http
            .post(&self.creds.token_uri)
            .form(&form_params)
            .send()
            .await
            .context("Failed to refresh OAuth2 access token")?;

        if !resp.status().is_success() {
            let status = resp.status();
            let body = resp.text().await.unwrap_or_default();
            bail!("OAuth2 token refresh failed ({status}): {body}");
        }

        let parsed: TokenResponse = resp
            .json()
            .await
            .context("Failed to parse refreshed OAuth2 token response")?;
        guard.access_token = parsed.access_token;
        if parsed.refresh_token.is_some() {
            guard.refresh_token = parsed.refresh_token;
        }
        guard.expires_at = Utc::now() + Duration::seconds(parsed.expires_in.unwrap_or(3600));
        if parsed.scope.is_some() {
            guard.scope = parsed.scope;
        }
        save_token(&self.token_path, &guard)?;
        Ok(guard.access_token.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requested_scopes_separates_contacts_and_directory() {
        let gmail = requested_scopes(false, true, false);
        assert!(gmail.contains(&SCOPE_CALENDAR));
        assert!(gmail.contains(&SCOPE_CONTACTS_READONLY));
        assert!(gmail.contains(&SCOPE_CONTACTS_OTHER_READONLY));
        assert!(!gmail.contains(&SCOPE_DIRECTORY_READONLY));
        assert!(!gmail.contains(&SCOPE_MEET_READONLY));

        let workspace = requested_scopes(true, true, true);
        assert!(workspace.contains(&SCOPE_CALENDAR));
        assert!(workspace.contains(&SCOPE_MEET_READONLY));
        assert!(workspace.contains(&SCOPE_MEET_SETTINGS));
        assert!(workspace.contains(&SCOPE_CONTACTS_READONLY));
        assert!(workspace.contains(&SCOPE_CONTACTS_OTHER_READONLY));
        assert!(workspace.contains(&SCOPE_DIRECTORY_READONLY));

        let minimal = requested_scopes(false, false, false);
        assert_eq!(minimal, vec![SCOPE_CALENDAR]);

        let with_meet = requested_scopes(true, false, false);
        assert_eq!(
            with_meet,
            vec![SCOPE_CALENDAR, SCOPE_MEET_READONLY, SCOPE_MEET_SETTINGS]
        );
    }
}
