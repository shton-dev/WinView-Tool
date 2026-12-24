use serde::{Deserialize, Serialize};

use crate::{
    error::{CollectionErrorInfo, ModelError},
    ids::{CategoryId, InstanceId, ItemId, ProviderId},
    metadata::{Cardinality, ItemDefinition, TypedValue},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionStatus {
    Success,
    Partial,
    Unavailable,
    AccessDenied,
    Unsupported,
    NotPresent,
    NotApplicable,
    TimedOut,
    Cancelled,
    Error,
}

impl CollectionStatus {
    pub fn has_value(self) -> bool {
        matches!(self, Self::Success | Self::Partial)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CollectedItem {
    pub category_id: CategoryId,
    pub item_id: ItemId,
    pub instance_id: Option<InstanceId>,
    pub value: Option<TypedValue>,
    pub status: CollectionStatus,
    pub source: ProviderId,
    pub collected_at: String,
    pub duration_ms: Option<u64>,
    pub error: Option<CollectionErrorInfo>,
}

impl CollectedItem {
    pub fn validate(&self, definition: &ItemDefinition) -> Result<(), ModelError> {
        if self.category_id != definition.category_id {
            return Err(ModelError::CategoryMismatch);
        }
        if self.item_id != definition.id {
            return Err(ModelError::InvalidId("ItemId"));
        }

        match (
            definition.cardinality,
            self.instance_id.is_some(),
            self.value.is_some(),
        ) {
            (Cardinality::Single, true, _) => return Err(ModelError::UnexpectedInstanceId),
            (Cardinality::Multiple, false, true) => return Err(ModelError::MissingInstanceId),
            _ => {}
        }

        if self.status.has_value() != self.value.is_some() {
            return Err(ModelError::InvalidStatusValue);
        }

        if let Some(value) = &self.value {
            definition.validate_value(value)?;
        }

        if self.status.has_value() && self.error.is_some() {
            return Err(ModelError::InvalidStatusValue);
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::builtin_registry;

    #[test]
    fn allows_missing_multiple_item_without_instance_id() {
        let registry = builtin_registry().unwrap();
        let item_id = ItemId::new("display_name").unwrap();
        let definition = registry.item(&item_id).unwrap();
        let item = CollectedItem {
            category_id: CategoryId::new("pc").unwrap(),
            item_id,
            instance_id: None,
            value: None,
            status: CollectionStatus::NotPresent,
            source: ProviderId::new("wmi_hardware").unwrap(),
            collected_at: "2026-12-24T00:00:00Z".into(),
            duration_ms: None,
            error: None,
        };
        assert!(item.validate(definition).is_ok());
    }

    #[test]
    fn requires_instance_id_for_multiple_item_with_value() {
        let registry = builtin_registry().unwrap();
        let item_id = ItemId::new("display_name").unwrap();
        let definition = registry.item(&item_id).unwrap();
        let item = CollectedItem {
            category_id: CategoryId::new("pc").unwrap(),
            item_id,
            instance_id: None,
            value: Some(TypedValue::String("Monitor".into())),
            status: CollectionStatus::Success,
            source: ProviderId::new("wmi_hardware").unwrap(),
            collected_at: "2026-12-24T00:00:00Z".into(),
            duration_ms: None,
            error: None,
        };
        assert_eq!(
            item.validate(definition),
            Err(ModelError::MissingInstanceId)
        );
    }
}
