//! Wallpaper backends.
//!
//! The crate talks to exactly one backend per platform: this module picks the
//! first one that can actually drive the running desktop and hands the image
//! over to it. Callers only need [`detect`] (what would be used) and [`apply`]
//! (stage the image per monitor, then set it).
//!
//! Staging matters: every backend is given a stable path inside
//! `wallpaper_dir` rather than the user's original file, because desktops
//! re-read that path on login and it must not disappear when a download cache
//! is cleaned out.

use crate::config::{Config, Monitor};
use clap::ValueEnum;
use std::path::Path;

mod command;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod unsupported;

#[cfg(target_os = "linux")]
use self::linux as platform;
#[cfg(target_os = "macos")]
use self::macos as platform;
#[cfg(windows)]
use self::windows as platform;
#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
use self::unsupported as platform;

/// How the image should be scaled onto the screen.
///
/// Only Windows honours this fully; the other backends map it onto whichever
/// equivalent their tool exposes and fall back to a fill-style default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum Style {
  /// Scale up to cover the screen, cropping the overflow.
  #[default]
  Fill,
  /// Scale up to fit inside the screen, letterboxing the remainder.
  Fit,
  /// Distort the image to the screen's aspect ratio.
  Stretch,
  /// Place the image at its natural size, centred.
  Center,
  /// Repeat the image across the screen.
  Tile,
  /// Repeat a single image across every monitor as one surface.
  Span
}

impl Style {
  /// The lowercase name used on the command line.
  pub fn as_str(self) -> &'static str {
    match self {
      Style::Fill => "fill",
      Style::Fit => "fit",
      Style::Stretch => "stretch",
      Style::Center => "center",
      Style::Tile => "tile",
      Style::Span => "span"
    }
  }
}

/// Errors raised while handing an image to the desktop.
#[derive(thiserror::Error, Debug)]
pub enum Error {
  /// No backend matched the running desktop.
  #[error("no supported wallpaper backend was found on this system")]
  NoBackend,

  /// The tool a backend depends on is not installed.
  #[error("wallpaper tool '{0}' is not installed or not on PATH")]
  Unavailable(String),

  /// A backend command ran but exited unsuccessfully.
  #[error("{program} failed ({status}): {stderr}")]
  Command {
    program: String,
    status: String,
    stderr: String
  },

  /// Anything else a backend wants to report.
  #[error("{0}")]
  Message(String),

  /// Spawning a backend command failed.
  #[error(transparent)]
  Io(#[from] std::io::Error)
}

/// Result alias local to the backend layer.
pub type Result<T> = std::result::Result<T, Error>;

/// Reports the backend that would be used, without applying anything.
///
/// # Errors
///
/// Fails when the running desktop is not supported.
pub fn detect() -> crate::Result<&'static str> {
  Ok(platform::Backend::detect()?.name())
}

/// Copies `image` into each target monitor's wallpaper directory and asks the
/// backend to use it.
///
/// Returns the name of the backend that was used.
///
/// # Errors
///
/// Fails when no backend is available, when staging the copy fails, or when
/// the backend itself reports a failure.
pub fn apply(
  config: &Config,
  image: &Path,
  targets: &[Monitor],
  style: Style
) -> crate::Result<&'static str> {
  if targets.is_empty() {
    return Err(crate::Error::Settings(
      "no monitors to apply the wallpaper to".into()
    ));
  }

  let backend = platform::Backend::detect()?;
  let extension = image.extension().and_then(|ext| ext.to_str()).unwrap_or("png");

  //|-> Stage one stable copy per monitor before touching the desktop.
  let mut staged = Vec::with_capacity(targets.len());
  for monitor in targets {
    let destination = config
      .path
      .wallpaper_dir
      .join(format!("{}.{}", monitor.name, extension));
    if image != destination.as_path() {
      std::fs::copy(image, &destination)?;
    }
    staged.push(destination);
  }

  if backend.per_output() {
    for (monitor, path) in targets.iter().zip(staged.iter()) {
      backend.set(path, Some(&monitor.name), style)?;
    }
  } else {
    // Backends without per-output control apply one image to every screen.
    backend.set(&staged[0], None, style)?;
  }

  Ok(backend.name())
}
