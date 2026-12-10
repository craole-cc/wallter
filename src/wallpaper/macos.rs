//! macOS wallpaper backend.
//!
//! macOS exposes wallpaper control through System Events, so a single
//! AppleScript call sets the picture for every desktop. Per-monitor images
//! exist in the OS but are not reachable without scripting `desktoppicture.db`
//! directly, which is deliberately out of scope here.

use super::{command, Result, Style};
use std::path::Path;

/// The one backend macOS has today.
pub struct Backend;

impl Backend {
  /// Always succeeds: System Events ships with the OS.
  ///
  /// # Errors
  ///
  /// Currently never fails; the signature matches the other platforms.
  pub fn detect() -> Result<Self> {
    Ok(Self)
  }

  /// The name reported to the user.
  pub fn name(&self) -> &'static str {
    "macos-system-events"
  }

  /// System Events applies the picture to every desktop at once.
  pub fn per_output(&self) -> bool {
    false
  }

  /// Hands `path` to System Events.
  ///
  /// # Errors
  ///
  /// Fails when `osascript` is missing or the script errors out.
  pub fn set(
    &self,
    path: &Path,
    _monitor: Option<&str>,
    _style: Style
  ) -> Result<()> {
    let picture = escape(path.to_string_lossy().as_ref());
    let script = format!(
      "tell application \"System Events\" to set picture of every desktop \
       to \"{picture}\""
    );

    command::run("osascript", &["-e", &script])
  }
}

/// Escapes a path for embedding inside an AppleScript string literal.
fn escape(path: &str) -> String {
  path.replace('\\', "\\\\").replace('"', "\\\"")
}
