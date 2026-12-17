//! Command line surface.
//!
//! `run` is the only entry point: it parses the arguments, initialises the
//! configuration once, and dispatches to the command handlers below.

mod handler;

pub use handler::{Cli, Command, SearchArgs, SetArgs};

use crate::config::{Config, Monitor};
use crate::wallpaper;
use crate::{Error, Result};
use clap::Parser;
use std::path::{Path, PathBuf};

/// Parses the command line and runs the requested command.
///
/// # Errors
///
/// Propagates configuration, network, and backend failures.
pub async fn run() -> Result<()> {
  let cli = Cli::parse();
  let config = crate::config::init()?;

  match cli.command {
    None | Some(Command::Config) => {
      print!("{config}");
      Ok(())
    }

    Some(Command::Monitors) => {
      if config.monitors.is_empty() {
        println!("No monitors detected.");
      }
      for monitor in &config.monitors {
        print!("{monitor}");
      }
      Ok(())
    }

    Some(Command::Backend) => {
      println!("{}", wallpaper::detect()?);
      Ok(())
    }

    Some(Command::Set(args)) => set(&config, &args).await,

    Some(Command::Search(args)) => search(&config, &args).await
  }
}

/// Applies a wallpaper taken from a file, a URL, or the download cache.
async fn set(config: &Config, args: &SetArgs) -> Result<()> {
  let targets = resolve_monitors(config, args.monitor.as_deref())?;

  let image = match (&args.file, &args.url, args.random) {
    (Some(file), _, _) => {
      require_image(file)?;
      file.clone()
    }
    (_, Some(url), _) => download(config, url, &targets[0]).await?,
    (_, _, true) => random_wallpaper(config, &targets[0])?,
    _ =>
      return Err(Error::Settings(
        "nothing to set: pass --file, --url, or --random".into()
      ))
  };

  let backend = wallpaper::apply(config, &image, &targets, args.style)?;
  println!(
    "Applied {} to {} monitor(s) via {backend}",
    image.display(),
    targets.len()
  );
  Ok(())
}

/// Searches the configured sources, printing the hits and optionally
/// downloading and applying the first one.
async fn search(config: &Config, args: &SearchArgs) -> Result<()> {
  let targets = resolve_monitors(config, args.monitor.as_deref())?;

  let source = config
    .source
    .sources
    .iter()
    .find(|source| {
      source.enabled && source.name.eq_ignore_ascii_case("wallhaven")
    })
    .ok_or_else(|| {
      Error::Settings(format!(
        "no enabled 'wallhaven' source in {} - set `enabled = true` for that \
         source, or delete the file to regenerate it",
        config.path.config_file.display()
      ))
    })?;

  let api = crate::api::wallhaven::Api::new(source.api_key.clone());
  let params = search_params(
    source.wallhaven.as_ref(),
    args.query.as_deref(),
    &targets[0]
  );
  let page = api.search(&params).await?;

  if page.data.is_empty() {
    println!("No wallpapers matched.");
    return Ok(());
  }

  for wallpaper in page.data.iter().take(args.limit as usize) {
    println!(
      "{:<10} {:<12} {:>6} KiB  {}",
      wallpaper.id,
      wallpaper.resolution,
      wallpaper.file_size / 1024,
      wallpaper.url
    );
  }

  if !args.set {
    return Ok(());
  }

  let chosen = &page.data[0];
  let destination = config.path.get_download_dir(&targets[0]).join(format!(
    "{}.{}",
    chosen.id,
    extension_for(&chosen.file_type)
  ));
  api.download_wallpaper(&chosen.path, &destination).await?;

  let backend = wallpaper::apply(config, &destination, &targets, args.style)?;
  println!(
    "Applied {} ({}) to {} monitor(s) via {backend}",
    chosen.id,
    chosen.resolution,
    targets.len()
  );
  Ok(())
}

/// Builds the Wallhaven query, falling back to the configured defaults and
/// never asking for anything smaller than the target monitor.
fn search_params(
  configured: Option<&crate::config::search::wallhaven::Params>,
  query: Option<&str>,
  monitor: &Monitor
) -> crate::api::wallhaven::SearchParams {
  let mut params = crate::api::wallhaven::SearchParams::new();

  if let Some(defaults) = configured {
    params.categories = defaults.categories;
    params.purity = defaults.purity;
    params.sorting = defaults.sorting;
    params.order = defaults.order;
    params.top_range = defaults.top_range;
    params.atleast = defaults.atleast.clone();
    params.resolutions = defaults.resolutions.clone();
    params.ratios = defaults.ratios.clone();
    params.colors = defaults.colors.clone();
    params.query = query.map(str::to_string).or_else(|| defaults.query.clone());
  } else if let Some(query) = query {
    params.query = Some(query.to_string());
  }

  if params.sorting.is_none() {
    params.sorting = Some(crate::api::wallhaven::Sorting::Random);
  }
  if params.atleast.is_none() {
    params.atleast = Some(monitor.size.resolution_str().to_string());
  }

  params
}

/// Downloads `url` into the monitor's cache directory and returns the file.
async fn download(
  config: &Config,
  url: &str,
  monitor: &Monitor
) -> Result<PathBuf> {
  let filename = url
    .rsplit('/')
    .next()
    .filter(|segment| !segment.is_empty())
    .unwrap_or("wallpaper.png");

  let destination = config.path.get_download_dir(monitor).join(filename);
  let api = crate::api::wallhaven::Api::new(None);
  api.download_wallpaper(url, &destination).await?;
  Ok(destination)
}

/// Picks a random already-downloaded wallpaper for `monitor`.
fn random_wallpaper(config: &Config, monitor: &Monitor) -> Result<PathBuf> {
  let cache = config.path.get_download_dir(monitor);
  let mut candidates = list_images(&cache);
  candidates.extend(list_images(&config.path.favorites_dir));

  if candidates.is_empty() {
    return Err(Error::Settings(format!(
      "no wallpapers in {} or {} - run `wallter search --set` first",
      cache.display(),
      config.path.favorites_dir.display()
    )));
  }

  use rand::Rng;
  let index = rand::rng().random_range(0..candidates.len());
  Ok(candidates[index].clone())
}

/// Resolves `--monitor` into the list of monitors to touch.
fn resolve_monitors(config: &Config, name: Option<&str>) -> Result<Vec<Monitor>> {
  if config.monitors.is_empty() {
    return Err(Error::Settings("no monitors were detected".into()));
  }

  match name {
    None => Ok(config.monitors.clone()),
    Some(name) => config
      .monitors
      .iter()
      .find(|monitor| monitor.name.eq_ignore_ascii_case(name))
      .cloned()
      .map(|monitor| vec![monitor])
      .ok_or_else(|| Error::Settings(format!("no monitor named '{name}'")))
  }
}

/// Lists the image files in `dir`, ignoring anything unreadable.
fn list_images(dir: &Path) -> Vec<PathBuf> {
  let mut images = Vec::new();
  let Ok(entries) = std::fs::read_dir(dir) else {
    return images;
  };

  for entry in entries.flatten() {
    let path = entry.path();
    if path.is_file() && is_image(&path) {
      images.push(path);
    }
  }

  //|-> Sorted so repeated runs stay reproducible before the random pick.
  images.sort();
  images
}

/// Whether `path` has an extension the backends can display.
fn is_image(path: &Path) -> bool {
  let extension = path
    .extension()
    .and_then(|ext| ext.to_str())
    .map(str::to_ascii_lowercase);

  matches!(
    extension.as_deref(),
    Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "avif" | "tif" | "tiff")
  )
}

/// Validates a user supplied path before it reaches a backend.
fn require_image(path: &Path) -> Result<()> {
  if !path.exists() {
    return Err(Error::Settings(format!(
      "no such file: {}",
      path.display()
    )));
  }
  if !path.is_file() {
    return Err(Error::Settings(format!(
      "{} is not a regular file",
      path.display()
    )));
  }
  if !is_image(path) {
    return Err(Error::Settings(format!(
      "{} does not look like an image",
      path.display()
    )));
  }
  Ok(())
}

/// Maps a MIME type onto a file extension.
fn extension_for(file_type: &str) -> &'static str {
  match file_type.rsplit('/').next().unwrap_or_default() {
    "jpeg" | "jpg" => "jpg",
    "webp" => "webp",
    "bmp" => "bmp",
    _ => "png"
  }
}
