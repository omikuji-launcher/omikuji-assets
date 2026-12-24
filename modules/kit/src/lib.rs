//! Helpers shared by the modules in this workspace.
//!
//! Anything more than one module needs goes here instead of the [`omikuji_module`] contract.
//! A new helper here never needs an Omikuji release.

#[cfg(feature = "crypto")]
pub mod crypto;
pub mod de;
pub mod gzip;
pub mod hex;
pub mod path;
pub mod plan;
pub mod showcase;
pub mod version;
pub mod web_cache;
pub mod zip;
