//! Thin wrappers around the external tools the backends shell out to.

use super::Error;
use std::path::MAIN_SEPARATOR;
use std::process::{Command, Output, Stdio};

/// Result alias local to the backend layer.
pub type Result<T> = std::result::Result<T, Error>;

/// Runs a program to completion and returns its trimmed stdout.
///
/// # Errors
///
/// Fails when the program is missing or exits unsuccessfully.
pub fn run_checked(program: &str, args: &[&str]) -> Result<String> {
  let output = execute(program, args)?;
  Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Runs a program and returns nothing but success or failure.
///
/// # Errors
///
/// Fails when the program is missing or exits unsuccessfully.
pub fn run(program: &str, args: &[&str]) -> Result<()> {
  execute(program, args).map(|_| ())
}

/// Starts a program without waiting for it, for tools that stay resident.
///
/// # Errors
///
/// Fails when the program cannot be spawned.
pub fn spawn(program: &str, args: &[&str]) -> Result<()> {
  Command::new(program)
    .args(args)
    .stdin(Stdio::null())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .map(|_child| ())
    .map_err(|error| transport(program, error))
}

/// Returns `true` when `program` resolves on the current `PATH`.
pub fn exists(program: &str) -> bool {
  if program.contains(MAIN_SEPARATOR) {
    return std::path::Path::new(program).is_file();
  }

  std::env::var_os("PATH")
    .map(|paths| {
      std::env::split_paths(&paths).any(|dir| dir.join(program).is_file())
    })
    .unwrap_or(false)
}

/// Runs a program to completion and returns its raw output.
fn execute(program: &str, args: &[&str]) -> Result<Output> {
  let output = Command::new(program)
    .args(args)
    .stdin(Stdio::null())
    .output()
    .map_err(|error| transport(program, error))?;

  if !output.status.success() {
    return Err(Error::Command {
      program: program.to_string(),
      status: output.status.to_string(),
      stderr: String::from_utf8_lossy(&output.stderr).trim().to_string()
    });
  }

  Ok(output)
}

/// Distinguishes "not installed" from every other spawn failure.
fn transport(program: &str, error: std::io::Error) -> Error {
  match error.kind() {
    std::io::ErrorKind::NotFound => Error::Unavailable(program.to_string()),
    _ => Error::Io(error)
  }
}
