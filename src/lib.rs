//! Shared transport core for Tethr. The Rune presentation layer lives in
//! the binary crate; nothing here depends on a UI framework.
pub mod adapters;
pub mod identity;
mod lanes;
pub mod network;
pub mod transfer;
