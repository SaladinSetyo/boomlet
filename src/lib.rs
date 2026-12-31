//! Boomlet: speaker tuning for the MSI Prestige 16 AI+ on Linux.
//!
//! The sound is made by PipeWire's own filter-chain. This crate writes that chain ([`chain`]), changes it while music
//! plays ([`pipewire`]) and keeps the settings ([`store`]). The window lives in the `ui` module of the binary.

pub mod chain;
pub mod device;
pub mod pipewire;
pub mod preset;
pub mod response;
pub mod settings;
pub mod spectrum;
pub mod store;
