use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

use crate::error::ModelError;

macro_rules! define_id {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, ModelError> {
                let value = value.into();
                let valid = !value.is_empty()
                    && value.trim() == value
                    && value
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
                if !valid {
                    return Err(ModelError::InvalidId(stringify!($name)));
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
            where
                D: Deserializer<'de>,
            {
                let value = String::deserialize(deserializer)?;
                Self::new(value).map_err(serde::de::Error::custom)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

define_id!(CategoryId);
define_id!(ItemId);
define_id!(InstanceId);
define_id!(ProviderId);
define_id!(CollectorId);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_snake_case_ids() {
        let id = ItemId::new("network_adapter_name").unwrap();
        assert_eq!(id.as_str(), "network_adapter_name");
    }

    #[test]
    fn rejects_empty_or_invalid_ids() {
        assert!(ItemId::new("").is_err());
        assert!(ItemId::new("Network Adapter").is_err());
        assert!(ItemId::new(" item").is_err());
        assert!(ItemId::new("bad-id").is_err());
    }

    #[test]
    fn rejects_invalid_ids_during_deserialization() {
        assert!(serde_json::from_str::<ItemId>(r#""Bad ID""#).is_err());
        assert_eq!(
            serde_json::from_str::<ItemId>(r#""valid_item_01""#)
                .unwrap()
                .as_str(),
            "valid_item_01"
        );
    }
}
