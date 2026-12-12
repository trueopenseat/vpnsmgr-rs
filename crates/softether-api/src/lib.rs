//! Typed async client for the SoftEther VPN Server JSON-RPC API.

mod client;
mod error;
mod generated;
pub mod supplement;
mod tls;
pub mod update;
pub mod values;

#[cfg(feature = "test-util")]
pub mod test_util;

pub use client::{Client, ClientConfig, ProxyConfig, ProxyKind};
pub use error::ApiError;
pub use generated::{schema, types};
pub use tls::fingerprint;
pub use values::{Bin, Dt};

impl schema::TypeSchema {
    /// Looks up a generated type by name.
    pub fn find(name: &str) -> Option<&'static schema::TypeSchema> {
        schema::TYPES
            .iter()
            .chain(supplement::TYPES)
            .find(|t| t.name == name)
    }

    pub fn field(&self, json: &str) -> Option<&'static schema::FieldSchema> {
        self.fields.iter().find(|f| f.json == json)
    }
}

impl schema::MethodSchema {
    /// Looks up an RPC method by its wire name.
    pub fn find(name: &str) -> Option<&'static schema::MethodSchema> {
        supplement::all_methods().find(|m| m.name == name)
    }
}
