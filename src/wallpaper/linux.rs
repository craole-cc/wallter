//! Linux wallpaper backends.
//!
//! Linux has no single wallpaper API: every desktop environment owns its own
//! settings database, and each wlroots compositor ships its own CLI.
//! Detection therefore goes desktop first, then session type, then whichever
//! tools happen to be installed.

use super::{command, Error, Result, Style};
use std::env;
use std::path::Path;

/// The backends this module knows how to drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Backend {
  /// GNOME Shell and its derivatives (`gsettings` + `picture-uri`).
  Gnome,
  /// Cinnamon (`gsettings` + `org.cinnamon.desktop.background`).
  Cinnamon,
  /// MATE (`gsettings` + `org.mate.background`).
  Mate,
  /// KDE Plasma 5/6 (`qdbus` + the plasmashell scripting API).
  Kde,
  /// Xfce (`xfconf-query`, one property per monitor).
  Xfce,
  /// Sway (`swaymsg output ... bg`).
  Sway,
  /// Hyprland, via `swww` or `hyprpaper`.
  Hyprland,
  /// Any wlroots compositor running `swww`.
  Swww,
  /// X11 without a known desktop (`feh`).
  Feh
}

impl Backend {
  /// Picks a backend from the environment, or fails when nothing matches.
  ///
  /// # Errors
  ///
  /// Fails with [`Error::NoBackend`] when the desktop cannot be identified.
  pub fn detect() -> Result<Self> {
    let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    if let Some(backend) = Self::from_desktop(&desktop) {
      return Ok(backend);
    }

    let wayland = env::var_os("WAYLAND_DISPLAY").is_some()
      || env::var("XDG_SESSION_TYPE")
        .map(|value| value.eq_ignore_ascii_case("wayland"))
        .unwrap_or(false);

    if wayland {
      if command::exists("swww") {
        return Ok(Self::Swww);
      }
      if command::exists("swaymsg") {
        return Ok(Self::Sway);
      }
      if command::exists("hyprctl") {
        return Ok(Self::Hyprland);
      }
    }

    if command::exists("feh") {
      return Ok(Self::Feh);
    }
    if env::var_os("DISPLAY").is_some() && command::exists("gsettings") {
      return Ok(Self::Gnome);
    }

    Err(Error::NoBackend)
  }

  /// Maps the `XDG_CURRENT_DESKTOP` value onto a backend.
  ///
  /// The variable is a colon separated list, e.g. `ubuntu:GNOME` or
  /// `KDE`, so each entry is compared exactly after lowercasing.
  fn from_desktop(desktop: &str) -> Option<Self> {
    let desktop = desktop.to_ascii_lowercase();
    let has = |needle: &str| desktop.split(':').any(|part| part == needle);

    if has("gnome") || has("unity") || has("pantheon") || has("budgie") {
      Some(Self::Gnome)
    } else if has("cinnamon") || has("x-cinnamon") {
      Some(Self::Cinnamon)
    } else if has("mate") {
      Some(Self::Mate)
    } else if has("kde") || has("plasma") {
      Some(Self::Kde)
    } else if has("xfce") {
      Some(Self::Xfce)
    } else if has("sway") {
      Some(Self::Sway)
    } else if has("hyprland") {
      Some(Self::Hyprland)
    } else {
      None
    }
  }

  /// The name reported to the user.
  pub fn name(&self) -> &'static str {
    match self {
      Self::Gnome => "gnome-gsettings",
      Self::Cinnamon => "cinnamon-gsettings",
      Self::Mate => "mate-gsettings",
      Self::Kde => "kde-plasmashell",
      Self::Xfce => "xfce-xfconf",
      Self::Sway => "sway-swaymsg",
      Self::Hyprland => "hyprland",
      Self::Swww => "swww",
      Self::Feh => "feh"
    }
  }

  /// Whether the backend can target a single output.
  pub fn per_output(&self) -> bool {
    matches!(self, Self::Sway | Self::Hyprland | Self::Swww)
  }

  /// Hands `path` to the desktop.
  ///
  /// # Errors
  ///
  /// Fails when the underlying tool is missing or reports an error.
  pub fn set(
    &self,
    path: &Path,
    monitor: Option<&str>,
    style: Style
  ) -> Result<()> {
    match self {
      Self::Gnome =>
        gsettings(path, "org.gnome.desktop.background", "picture-uri"),
      Self::Cinnamon =>
        gsettings(path, "org.cinnamon.desktop.background", "picture-uri"),
      Self::Mate => mate(path),
      Self::Kde => kde(path),
      Self::Xfce => xfce(path),
      Self::Sway => sway(path, monitor, style),
      Self::Hyprland => hyprland(path, monitor),
      Self::Swww => swww(path, monitor, style),
      Self::Feh => feh(path, style)
    }
  }
}

/// Sets the wallpaper through a `gsettings` schema that uses `picture-uri`.
fn gsettings(path: &Path, schema: &str, key: &str) -> Result<()> {
  let uri = file_uri(path);
  command::run("gsettings", &["set", schema, key, &uri])?;

  //|-> GNOME 42+ keeps a second key for dark mode; other desktops lack it, so
  //|    a failure here is expected and ignored.
  let _ = command::run("gsettings", &["set", schema, "picture-uri-dark", &uri]);

  //|-> `zoom` is the closest match to fill and exists in every schema above.
  let _ = command::run("gsettings", &["set", schema, "picture-options", "zoom"]);
  Ok(())
}

/// MATE stores a plain filesystem path rather than a URI.
fn mate(path: &Path) -> Result<()> {
  let filename = path.to_string_lossy().to_string();
  command::run(
    "gsettings",
    &["set", "org.mate.background", "picture-filename", &filename]
  )
}

/// Xfce keeps one `last-image` property per monitor, so every one is set.
fn xfce(path: &Path) -> Result<()> {
  let filename = path.to_string_lossy().to_string();
  let listing =
    command::run_checked("xfconf-query", &["-c", "xfce4-desktop", "-l"])?;

  let mut applied = 0_u32;
  for property in listing.lines() {
    if !property.ends_with("last-image") {
      continue;
    }
    command::run(
      "xfconf-query",
      &["-c", "xfce4-desktop", "-p", property, "-s", &filename]
    )?;
    applied += 1;
  }

  if applied == 0 {
    return Err(Error::Message(
      "xfconf-query reported no last-image property to set".into()
    ));
  }

  Ok(())
}

/// Plasma is driven through a short script evaluated by plasmashell itself.
fn kde(path: &Path) -> Result<()> {
  let uri = file_uri(path);
  let script = format!(
    "var desktops = desktops();\
     for (var i = 0; i < desktops.length; i++) {{\
       var d = desktops[i];\
       d.wallpaperPlugin = 'org.kde.image';\
       d.currentConfigGroup = ['Wallpaper', 'org.kde.image', 'General'];\
       d.writeConfig('Image', '{uri}');\
     }}"
  );

  let program = ["qdbus6", "qdbus-qt6", "qdbus"]
    .into_iter()
    .find(|candidate| command::exists(candidate))
    .ok_or_else(|| Error::Unavailable("qdbus".to_string()))?;

  command::run(
    program,
    &[
      "org.kde.plasmashell",
      "/PlasmaShell",
      "org.kde.PlasmaShell.evaluateScript",
      &script
    ]
  )
}

/// `swaymsg output <name> bg <path> <scaling>`.
fn sway(path: &Path, monitor: Option<&str>, style: Style) -> Result<()> {
  let filename = path.to_string_lossy().to_string();
  let output = monitor.unwrap_or("*");
  let scaling = match style {
    //|-> Sway has no notion of spanning a single image across outputs.
    Style::Span => "fill",
    other => other.as_str()
  };

  command::run("swaymsg", &["output", output, "bg", &filename, scaling])
}

/// Hyprland delegates wallpapers to `swww` or `hyprpaper`.
fn hyprland(path: &Path, monitor: Option<&str>) -> Result<()> {
  if command::exists("swww") {
    return swww(path, monitor, Style::Fill);
  }

  //|-> An empty monitor name means "every monitor" to hyprpaper.
  let target =
    format!("{},{}", monitor.unwrap_or(""), path.to_string_lossy());
  command::run("hyprctl", &["hyprpaper", "wallpaper", &target])
}

/// `swww img [--outputs <name>] <path> --resize <crop|fit>`.
fn swww(path: &Path, monitor: Option<&str>, style: Style) -> Result<()> {
  let filename = path.to_string_lossy().to_string();
  let resize = match style {
    Style::Fit => "fit",
    _ => "crop"
  };

  match monitor {
    Some(name) =>
      command::run("swww", &["img", "--outputs", name, &filename, "--resize", resize]),
    None => command::run("swww", &["img", &filename, "--resize", resize])
  }
}

/// `feh --bg-*`, the portable X11 fallback.
fn feh(path: &Path, style: Style) -> Result<()> {
  let filename = path.to_string_lossy().to_string();
  let mode = match style {
    Style::Fit => "--bg-max",
    Style::Stretch => "--bg-scale",
    Style::Center => "--bg-center",
    Style::Tile => "--bg-tile",
    Style::Fill | Style::Span => "--bg-fill"
  };

  command::run("feh", &[mode, &filename])
}

/// Builds a `file://` URI, percent-encoding everything a URI cannot carry as
/// is (spaces and non-ASCII in particular).
fn file_uri(path: &Path) -> String {
  let mut uri = String::from("file://");
  for byte in path.to_string_lossy().bytes() {
    match byte {
      b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'/' | b'-' | b'.' | b'_'
      | b'~' => uri.push(char::from(byte)),
      _ => uri.push_str(&format!("%{byte:02X}"))
    }
  }
  uri
}
