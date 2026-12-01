//! Core domain types, extension traits, registries, scanner and action executor.
//!
//! This crate has no OS-specific knowledge. Anything that shells out to `lsof`,
//! `ps`, `netstat` or PowerShell belongs in a `Platform` implementation.

pub mod actions;
pub mod error;
pub mod health;
pub mod registry;
pub mod scanner;
pub mod serde_time;
pub mod settings;
pub mod startup;
pub mod traits;
pub mod types;
pub mod util;

pub use error::{Error, Result};
