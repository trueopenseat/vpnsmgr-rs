//! Typed async client for the SoftEther VPN Server JSON-RPC API.

mod client;
mod error;
mod generated;
mod tls;
pub mod values;

pub use client::{Client, ClientConfig};
pub use error::ApiError;
pub use generated::types;
pub use tls::fingerprint;
pub use values::{Bin, Dt};
