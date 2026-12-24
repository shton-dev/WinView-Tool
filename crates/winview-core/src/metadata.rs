use serde::{Deserialize, Serialize};

use crate::{error::ModelError, ids::CategoryId};
use crate::metadata_registry::{CollectionLevel, Sensitivity};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DataType {
    String,
    Boolean,
    Int64,
    UInt64,
    Float64,
    DateTime,
    Duration,
    Bytes,
    IpAddress,
    MacAddress,
    Version,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cardinality {
    Single,
    Multiple,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionValue {
    pub display: String,
    pub parts: Vec<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum TypedValue {
    String(String),
    Boolean(bool),
    Int64(i64),
    UInt64(u64),
    Float64(f64),
    DateTime(String),
    DurationMs(u64),
    Bytes(u64),
    IpAddress(String),
    MacAddress(String),
    Version(VersionValue),
}

impl TypedValue {
    pub fn data_type(&self) -> DataType {
        match self {
            Self::String(_) => DataType::String,
            Self::Boolean(_) => DataType::Boolean,
            Self::Int64(_) => DataType::Int64,
            Self::UInt64(_) => DataType::UInt64,
            Self::Float64(_) => DataType::Float64,
            Self::DateTime(_) => DataType::DateTime,
            Self::DurationMs(_) => DataType::Duration,
            Self::Bytes(_) => DataType::Bytes,
            Self::IpAddress(_) => DataType::IpAddress,
            Self::MacAddress(_) => DataType::MacAddress,
            Self::Version(_) => DataType::Version,
        }
    }

    pub fn validate(&self) -> Result<(), ModelError> {
        if let Self::Float64(value) = self {
            if !value.is_finite() {
                return Err(ModelError::NonFiniteFloat);
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemDefinition {
    pub id: crate::ItemId,
    pub category_id: CategoryId,
    pub name_key: String,
    pub description_key: String,
    pub data_type: DataType,
    pub cardinality: Cardinality,
    pub unit: Option<String>,
    pub sensitivity: Sensitivity,
    pub default_enabled: bool,
    pub collection_level: CollectionLevel,
    pub provider_candidates: Vec<String>,
    pub default_enabled: bool,
    pub default_export: bool,
}

impl ItemDefinition {
    pub fn validate_value(&self, value: &TypedValue) -> Result<(), ModelError> {
        value.validate()?;
        if value.data_type() != self.data_type {
            return Err(ModelError::ValueTypeMismatch);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_typed_value_to_data_type() {
        assert_eq!(TypedValue::DurationMs(100).data_type(), DataType::Duration);
        assert_eq!(TypedValue::Bytes(512).data_type(), DataType::Bytes);
    }

    #[test]
    fn rejects_non_finite_float() {
        assert!(TypedValue::Float64(f64::NAN).validate().is_err());
        assert!(TypedValue::Float64(f64::INFINITY).validate().is_err());
        assert!(TypedValue::Float64(1.25).validate().is_ok());
    }
}
