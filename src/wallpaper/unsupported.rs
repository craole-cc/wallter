//! Fallback for platforms without a backend.
//!
//! This exists so the crate still compiles everywhere: detection simply fails,
//! which is what the CLI reports to the user.

use super::{Error, Result, Style};
use std::path::Path;

/// A backend that never resolves.
pub struct Backend;

impl Backend {
  /// Never succeeds.
  ///
  /// # Errors
  ///
  /// Always fails with [`Error::NoBackend`].
  pub fn detect() -> Result<Self> {
    Err(Error::NoBackend)
  }

  /// The name reported to the user.
  pub fn name(&self) -> &'static str {
    "unsupported"
  }

  /// No output targeting on unsupported platforms.
  pub fn per_output(&self) -> bool {
    false
  }

  /// Never succeeds.
  ///
  /// # Errors
  ///
  /// Always fails with [`Error::NoBackend`].
  pub fn set(
    &self,
    _path: &Path,
    _monitor: Option<&str>,
    _style: Style
  ) -> Result<()> {
    Err(Error::NoBackend)
  }
}
