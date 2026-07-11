//! Lenient deserializers for API payloads. UI clients and curl users send flag
//! fields as true/false, 0/1, or "0"/"1" interchangeably — accept all of them
//! instead of bouncing the request with an opaque 422.

use serde::{Deserialize, Deserializer};

pub fn flex_bool_opt<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Flex {
        Bool(bool),
        Int(i64),
        Str(String),
    }

    let v: Option<Flex> = Option::deserialize(deserializer)?;
    Ok(match v {
        None => None,
        Some(Flex::Bool(b)) => Some(b),
        Some(Flex::Int(n)) => Some(n != 0),
        Some(Flex::Str(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "" => None,
            "1" | "true" | "y" | "yes" => Some(true),
            "0" | "false" | "n" | "no" => Some(false),
            other => {
                return Err(serde::de::Error::custom(format!(
                    "cannot interpret {other:?} as a boolean (use true/false or 0/1)"
                )))
            }
        },
    })
}
