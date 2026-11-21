//! The configuration files a person edits by hand and keeps in a dotfiles repository.
//!
//! This crate knows files, TOML and directories. It has no Tauri and no async runtime,
//! so any front end can use it: reads and writes block, and nothing holds a lock across
//! a wait.
//!
//! - [`config`] keeps one such file in memory and in step with the disk, never
//!   overwriting one it cannot read.
//! - [`file`] reads and writes one bounded file. A symlink is followed and the write
//!   replaces the target, so a link into a dotfiles repository survives.
//! - [`document`] parses TOML and merges a changed value into the person's document
//!   without dropping their comments, ordering or unrelated keys.
//! - [`paths`] decides which directory holds the files.
//! - [`preferences`] is the settings schema, its limits and its store.
//! - [`shortcuts`] is the shortcut settings schema and its storage.
pub mod config;
pub mod document;
pub mod file;
pub mod paths;
pub mod preferences;
pub mod shortcuts;

#[cfg(test)]
mod test_support;
