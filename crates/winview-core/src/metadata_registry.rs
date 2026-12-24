use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::{CategoryId, ItemDefinition, ItemId};

mod builtin_categories;
mod builtin_items;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CollectionLevel {
    Basic,
    Standard,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    Public,
    SystemInfo,
    Personal,
    Sensitive,
    Secret,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsTarget {
    Windows10,
    Windows11,
    Server2019,
    Server2022,
    Server2025,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsSupportStatus {
    Verified,
    Conditional,
    Unsupported,
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CategoryDefinition {
    pub id: CategoryId,
    pub name_key: String,
    pub description_key: String,
    pub sort_order: u16,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemOsSupport {
    pub item_id: ItemId,
    pub target: OsTarget,
    pub status: OsSupportStatus,
    pub note_key: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct MetadataRegistry {
    categories: BTreeMap<CategoryId, CategoryDefinition>,
    items: BTreeMap<ItemId, ItemDefinition>,
    os_support: BTreeMap<(ItemId, OsTarget), ItemOsSupport>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MetadataError {
    #[error("カテゴリIDが重複しています: {0}")]
    DuplicateCategory(CategoryId),
    #[error("項目IDが重複しています: {0}")]
    DuplicateItem(ItemId),
    #[error("未登録のカテゴリが指定されています: {0}")]
    UnknownCategory(CategoryId),
    #[error("Secret項目を既定CSV出力に設定できません: {0}")]
    SecretExportEnabled(ItemId),
    #[error("機微情報を既定CSV出力に設定できません: {0}")]
    SensitiveExportEnabled(ItemId),
    #[error("Provider候補が定義されていません: {0}")]
    MissingProviderCandidate(ItemId),
    #[error("OS対応情報の対象項目が未登録です: {0}")]
    UnknownOsSupportItem(ItemId),
    #[error("OS対応情報が重複しています: {0}")]
    DuplicateOsSupport(ItemId),
}

impl MetadataRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_category(&mut self, category: CategoryDefinition) -> Result<(), MetadataError> {
        let id = category.id.clone();
        if self.categories.contains_key(&id) {
            return Err(MetadataError::DuplicateCategory(id));
        }
        self.categories.insert(id, category);
        Ok(())
    }

    pub fn register_item(&mut self, item: ItemDefinition) -> Result<(), MetadataError> {
        let id = item.id.clone();
        if self.items.contains_key(&id) {
            return Err(MetadataError::DuplicateItem(id));
        }
        if !self.categories.contains_key(&item.category_id) {
            return Err(MetadataError::UnknownCategory(item.category_id));
        }
        if item.provider_candidates.is_empty() {
            return Err(MetadataError::MissingProviderCandidate(id));
        }
        if item.sensitivity == Sensitivity::Secret && item.default_export {
            return Err(MetadataError::SecretExportEnabled(id));
        }
        if matches!(
            item.sensitivity,
            Sensitivity::Personal | Sensitivity::Sensitive
        ) && item.default_export
        {
            return Err(MetadataError::SensitiveExportEnabled(id));
        }
        self.items.insert(id, item);
        Ok(())
    }

    pub fn register_os_support(&mut self, support: ItemOsSupport) -> Result<(), MetadataError> {
        if !self.items.contains_key(&support.item_id) {
            return Err(MetadataError::UnknownOsSupportItem(support.item_id));
        }
        let key = (support.item_id.clone(), support.target);
        if self.os_support.contains_key(&key) {
            return Err(MetadataError::DuplicateOsSupport(support.item_id));
        }
        self.os_support.insert(key, support);
        Ok(())
    }

    pub fn os_support(&self, item_id: &ItemId, target: OsTarget) -> OsSupportStatus {
        self.os_support
            .get(&(item_id.clone(), target))
            .map(|entry| entry.status)
            .unwrap_or(OsSupportStatus::Unverified)
    }

    pub fn category(&self, id: &CategoryId) -> Option<&CategoryDefinition> {
        self.categories.get(id)
    }
    pub fn item(&self, id: &ItemId) -> Option<&ItemDefinition> {
        self.items.get(id)
    }
    pub fn categories(&self) -> impl Iterator<Item = &CategoryDefinition> {
        self.categories.values()
    }
    pub fn items(&self) -> impl Iterator<Item = &ItemDefinition> {
        self.items.values()
    }

    pub fn categories_in_display_order(&self) -> Vec<&CategoryDefinition> {
        let mut categories: Vec<_> = self.categories.values().collect();
        categories.sort_by_key(|category| category.sort_order);
        categories
    }

    pub fn category_items(
        &self,
        category_id: &CategoryId,
    ) -> impl Iterator<Item = &ItemDefinition> {
        self.items
            .values()
            .filter(move |item| &item.category_id == category_id)
    }

    pub fn items_for_level(&self, level: CollectionLevel) -> impl Iterator<Item = &ItemDefinition> {
        self.items.values().filter(move |item| {
            item.collection_level <= level
                && !matches!(
                    item.sensitivity,
                    Sensitivity::Personal | Sensitivity::Sensitive | Sensitivity::Secret
                )
        })
    }

    pub fn default_export_items(&self) -> impl Iterator<Item = &ItemDefinition> {
        self.items.values().filter(|item| {
            item.default_export
                && !matches!(
                    item.sensitivity,
                    Sensitivity::Personal | Sensitivity::Sensitive | Sensitivity::Secret
                )
        })
    }

    pub fn item_count(&self) -> usize {
        self.items.len()
    }
    pub fn category_count(&self) -> usize {
        self.categories.len()
    }
}

pub fn builtin_registry() -> Result<MetadataRegistry, MetadataError> {
    let mut registry = MetadataRegistry::new();
    for category in builtin_categories::definitions() {
        registry.register_category(category)?;
    }
    for item in builtin_items::definitions() {
        registry.register_item(item)?;
    }
    Ok(registry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn built_in_master_contains_all_ten_categories_and_621_items() {
        let registry = builtin_registry().unwrap();
        assert_eq!(registry.category_count(), 10);
        assert_eq!(registry.item_count(), 627);
    }

    #[test]
    fn collection_levels_include_expected_items_without_sensitive_data() {
        let registry = builtin_registry().unwrap();
        let basic: Vec<_> = registry
            .items_for_level(CollectionLevel::Basic)
            .map(|item| item.id.as_str())
            .collect();
        let standard: Vec<_> = registry
            .items_for_level(CollectionLevel::Standard)
            .map(|item| item.id.as_str())
            .collect();
        let full: Vec<_> = registry
            .items_for_level(CollectionLevel::Full)
            .map(|item| item.id.as_str())
            .collect();

        assert!(basic.contains(&"cpu_name"));
        assert!(!basic.contains(&"cpu_socket"));
        assert!(standard.contains(&"cpu_socket"));
        assert!(!standard.contains(&"cpu_current_clock"));
        assert!(full.contains(&"cpu_current_clock"));
        assert!(!full.contains(&"cpu_processor_id"));
        assert!(!full.contains(&"user_name"));
    }

    #[test]
    fn every_item_references_a_registered_category_and_provider_candidate() {
        let registry = builtin_registry().unwrap();
        for item in registry.items() {
            assert!(registry.category(&item.category_id).is_some());
            assert!(!item.name_key.is_empty());
            assert!(!item.description_key.is_empty());
            assert!(!item.provider_candidates.is_empty());
        }
    }

    #[test]
    fn sensitive_items_are_not_enabled_for_default_export() {
        let registry = builtin_registry().unwrap();
        for item in registry.items() {
            if matches!(
                item.sensitivity,
                Sensitivity::Personal | Sensitivity::Sensitive | Sensitivity::Secret
            ) {
                assert!(!item.default_export, "{}", item.id);
            }
        }
    }

    #[test]
    fn network_category_contains_route_items() {
        let registry = builtin_registry().unwrap();
        let network = CategoryId::new("network").unwrap();
        assert!(
            registry
                .category_items(&network)
                .any(|item| item.id.as_str() == "route_destination")
        );
    }

    #[test]
    fn unverified_os_is_never_reported_as_supported() {
        let registry = builtin_registry().unwrap();
        let item = ItemId::new("os_name").unwrap();
        assert_eq!(
            registry.os_support(&item, OsTarget::Windows11),
            OsSupportStatus::Unverified
        );
    }

    #[test]
    fn level_filter_only_returns_enabled_items_at_or_below_level() {
        let registry = builtin_registry().unwrap();
        assert!(
            registry
                .items_for_level(CollectionLevel::Basic)
                .all(|item| item.collection_level == CollectionLevel::Basic)
        );
        assert!(
            registry
                .items_for_level(CollectionLevel::Standard)
                .all(|item| item.collection_level <= CollectionLevel::Standard)
        );
    }

    #[test]
    fn default_export_excludes_sensitive_items() {
        let registry = builtin_registry().unwrap();
        assert!(registry.default_export_items().all(|item| !matches!(
            item.sensitivity,
            Sensitivity::Personal | Sensitivity::Sensitive | Sensitivity::Secret
        )));
    }
}
