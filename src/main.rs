//! Entry point.
//!
//! All the work happens in [`wallter::cli`]; `main` only owns the async
//! runtime, because searching and downloading wallpapers are async.

use wallter::Result;

#[tokio::main]
async fn main() -> Result<()> {
  wallter::cli::run().await
}
