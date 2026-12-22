use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum ViewArg {
    Month,
    Week,
    Day,
}

#[derive(Debug, Parser)]
#[command(
    name = "lazygcal",
    version,
    about = "A Vim-friendly terminal UI for Google Calendar"
)]
pub struct Cli {
    /// Run with offline demo data (no GCP OAuth2 credentials required)
    #[arg(long)]
    pub demo: bool,

    /// Override initial calendar view
    #[arg(long, value_enum)]
    pub view: Option<ViewArg>,

    /// Override path to GCP OAuth2 client credentials JSON
    #[arg(long)]
    pub credentials: Option<PathBuf>,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Manage Google OAuth2 authentication
    Auth {
        #[command(subcommand)]
        action: AuthCommand,
    },
    /// Generate starter YAML config files under ~/.config/lazygcal/
    Init {
        /// Overwrite existing configuration files
        #[arg(long)]
        force: bool,
    },
    /// Discover and sync Workspace meeting rooms into config.yaml
    Rooms {
        #[command(subcommand)]
        action: RoomsCommand,
    },
}

#[derive(Debug, Subcommand)]
pub enum RoomsCommand {
    /// Scan calendarList and event history to merge discovered rooms into config.yaml
    Sync {
        /// Days in the past to scan event history
        #[arg(long, default_value_t = 365)]
        past_days: i64,

        /// Days in the future to scan event history
        #[arg(long, default_value_t = 90)]
        future_days: i64,

        /// Preview discovered rooms without modifying config.yaml
        #[arg(long)]
        dry_run: bool,
    },
}

#[derive(Debug, Subcommand)]
pub enum AuthCommand {
    /// Run OAuth2 browser authorization flow and store refresh token
    Login,
    /// Remove the stored OAuth2 token file
    Logout,
    /// Show OAuth2 credentials and token status
    Status,
}
