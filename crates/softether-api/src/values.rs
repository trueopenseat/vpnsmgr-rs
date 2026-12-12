//! Value wrappers for SoftEther's `_dt` and `_bin` JSON fields.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A `_dt` date-time as the server sent it. Kept verbatim so a value read
/// from the server is sent back unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Dt(pub String);

impl Dt {
    /// Parses `YYYY-MM-DDTHH:MM:SS[.fff][Z]`. Empty or malformed → `None`.
    pub fn to_datetime(&self) -> Option<chrono::NaiveDateTime> {
        let s = self.0.trim().trim_end_matches('Z');
        chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f")
            .or_else(|_| chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
            .ok()
    }

    pub fn from_datetime(dt: chrono::NaiveDateTime) -> Self {
        Dt(dt.format("%Y-%m-%dT%H:%M:%S%.3f").to_string())
    }
}

/// A `_bin` field: bytes, base64-encoded on the wire.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Bin(pub Vec<u8>);

impl Serialize for Bin {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&STANDARD.encode(&self.0))
    }
}

impl<'de> Deserialize<'de> for Bin {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = Option::<String>::deserialize(d)?.unwrap_or_default();
        STANDARD
            .decode(s.trim())
            .map(Bin)
            .map_err(serde::de::Error::custom)
    }
}
