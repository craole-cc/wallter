//! Windows wallpaper backend.
//!
//! Two things have to happen to change the desktop background: the scaling
//! mode is written to the registry (Windows reads it when it paints the
//! screen) and the image path is pushed through `SystemParametersInfoW`.
//!
//! `SystemParametersInfoW` is a Win32 call, so it is the single place in this
//! crate that needs `unsafe`. The crate denies `unsafe_code` by default; the
//! attribute below re-allows it for exactly this function.

use super::{Error, Result, Style};
use std::path::Path;

/// The one backend Windows has today.
pub struct Backend;

impl Backend {
  /// Always succeeds: the Win32 call ships with the OS.
  ///
  /// # Errors
  ///
  /// Currently never fails; the signature matches the other platforms.
  pub fn detect() -> Result<Self> {
    Ok(Self)
  }

  /// The name reported to the user.
  pub fn name(&self) -> &'static str {
    "windows-spi"
  }

  /// `SPI_SETDESKWALLPAPER` always paints every monitor.
  pub fn per_output(&self) -> bool {
    false
  }

  /// Applies `style`, then hands `path` to the shell.
  ///
  /// # Errors
  ///
  /// Fails when the registry cannot be written or the Win32 call reports 0.
  pub fn set(
    &self,
    path: &Path,
    _monitor: Option<&str>,
    style: Style
  ) -> Result<()> {
    apply_style(style)?;
    set_desktop_wallpaper(path)
  }
}

/// Writes the scaling mode the shell uses the next time it paints.
fn apply_style(style: Style) -> Result<()> {
  use winreg::RegKey;
  use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};

  //|-> (WallpaperStyle, TileWallpaper): the pair Windows documents for each
  //|    scaling mode.
  let (wallpaper_style, tile) = match style {
    Style::Fill => ("10", "0"),
    Style::Fit => ("6", "0"),
    Style::Stretch => ("2", "0"),
    Style::Center => ("0", "0"),
    Style::Tile => ("0", "1"),
    Style::Span => ("22", "0")
  };

  let current_user = RegKey::predef(HKEY_CURRENT_USER);
  let desktop = current_user
    .open_subkey_with_flags("Control Panel\\Desktop", KEY_SET_VALUE)?;

  desktop.set_value("WallpaperStyle", &wallpaper_style.to_string())?;
  desktop.set_value("TileWallpaper", &tile.to_string())?;
  Ok(())
}

/// Pushes the image path to the shell.
#[allow(unsafe_code)]
fn set_desktop_wallpaper(path: &Path) -> Result<()> {
  use std::os::windows::ffi::OsStrExt;
  use winapi::um::winuser::{
    SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETDESKWALLPAPER,
    SystemParametersInfoW
  };

  //|-> Win32 wants a NUL-terminated UTF-16 string.
  let image: Vec<u16> = path
    .as_os_str()
    .encode_wide()
    .chain(std::iter::once(0))
    .collect();

  let applied = unsafe {
    SystemParametersInfoW(
      SPI_SETDESKWALLPAPER,
      0,
      image.as_ptr() as *mut _,
      SPIF_UPDATEINIFILE | SPIF_SENDCHANGE
    )
  };

  if applied == 0 {
    return Err(Error::Message(format!(
      "SystemParametersInfoW failed: {}",
      std::io::Error::last_os_error()
    )));
  }

  Ok(())
}
