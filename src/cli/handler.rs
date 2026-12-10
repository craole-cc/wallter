//! Command line definitions.
//!
//! Kept separate from [`super`] so the parsing surface stays declarative: the
//! execution logic lives in `cli::run` and friends.

use crate::wallpaper::Style;
use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

/// A cross-platform dynamic wallpaper manager.
#[derive(Debug, Parser)]
#[command(
  name = "wallter",
  version,
  about = "A cross-platform dynamic wallpaper manager",
  long_about = None
)]
pub struct Cli {
  #[command(subcommand)]
  pub command: Option<Command>
}

/// The subcommands `wallter` understands.
#[derive(Debug, Subcommand)]
pub enum Command {
  /// Print the resolved configuration and exit
  Config,

  /// List the detected monitors
  Monitors,

  /// Show which wallpaper backend would be used on this system
  Backend,

  /// Apply a wallpaper from a file, a URL, or the local download cache
  Set(SetArgs),

  /// Search the configured sources, optionally applying the first match
  Search(SearchArgs)
}

/// Arguments for `wallter set`.
#[derive(Debug, Args)]
pub struct SetArgs {
  /// Local image file to apply
  #[arg(
    short,
    long,
    value_name = "PATH",
    conflicts_with_all = ["url", "random"]
  )]
  pub file: Option<PathBuf>,

  /// Image URL to download and apply
  #[arg(
    short,
    long,
    value_name = "URL",
    conflicts_with_all = ["file", "random"]
  )]
  pub url: Option<String>,

  /// Pick a random image from the local download cache
  #[arg(short, long, conflicts_with_all = ["file", "url"])]
  pub random: bool,

  /// Target a single monitor by name (default: every monitor)
  #[arg(short, long, value_name = "NAME")]
  pub monitor: Option<String>,

  /// Scaling style
  #[arg(long, value_enum, default_value = "fill")]
  pub style: Style
}

/// Arguments for `wallter search`.
#[derive(Debug, Args)]
pub struct SearchArgs {
  /// Search query, overriding the configured default
  #[arg(short, long, value_name = "QUERY")]
  pub query: Option<String>,

  /// How many results to display
  #[arg(short, long, default_value_t = 5)]
  pub limit: u32,

  /// Download and apply the first match
  #[arg(long)]
  pub set: bool,

  /// Target a single monitor by name (default: every monitor)
  #[arg(short, long, value_name = "NAME")]
  pub monitor: Option<String>,

  /// Scaling style
  #[arg(long, value_enum, default_value = "fill")]
  pub style: Style
}
