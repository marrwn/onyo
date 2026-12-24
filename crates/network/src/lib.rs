//! Updating and changelog. No GPUI here.

mod changelog;
mod update;

pub use changelog::{changelog, is_newer, Entry};
pub use update::{check, download_and_launch, Release, REPO, VERSION, WEBSITE};
