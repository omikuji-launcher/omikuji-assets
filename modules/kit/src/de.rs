//! Serde helpers for the loose json that game apis send.

use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::Value;

/// Reads a `u64` that the api sends as a number or as a string of digits.
/// Use it with `#[serde(deserialize_with = "kit::de::number")]`.
pub fn number<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    match Value::deserialize(d)? {
        Value::Number(n) => n.as_u64().ok_or_else(|| Error::custom("not a u64")),
        Value::String(s) => s.parse().map_err(Error::custom),
        other => Err(Error::custom(format!("unexpected number: {other}"))),
    }
}

/// Like [`number`] but a missing field, `null` or `""` reads as 0.
/// Pair it with `#[serde(default)]` for fields the api can leave out.
pub fn number_or_zero<'de, D: Deserializer<'de>>(d: D) -> Result<u64, D::Error> {
    match Option::<Value>::deserialize(d)? {
        None | Some(Value::Null) => Ok(0),
        Some(Value::String(s)) if s.is_empty() => Ok(0),
        Some(value) => number(value).map_err(Error::custom),
    }
}
