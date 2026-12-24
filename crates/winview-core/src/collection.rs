use std::collections::BTreeMap;

use crate::{
    error::ModelError,
    ids::{CategoryId, InstanceId, ItemId},
    metadata::ItemDefinition,
    models::CollectedItem,
};

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct ResultKey {
    item_id: ItemId,
    instance_id: Option<InstanceId>,
}

#[derive(Debug, Default)]
pub struct CollectionSession {
    items: BTreeMap<ResultKey, CollectedItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SessionError {
    #[error("取得結果の検証に失敗しました: {0}")]
    Validation(#[from] ModelError),
    #[error("Session内でItemIdとInstanceIdが重複しています")]
    Duplicate,
}

impl CollectionSession {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn all(&self) -> impl Iterator<Item = &CollectedItem> {
        self.items.values()
    }

    pub fn category(&self, category_id: &CategoryId) -> Vec<&CollectedItem> {
        self.items
            .values()
            .filter(|item| &item.category_id == category_id)
            .collect()
    }

    pub fn insert(
        &mut self,
        item: CollectedItem,
        definition: &ItemDefinition,
    ) -> Result<(), SessionError> {
        item.validate(definition)?;
        let key = ResultKey {
            item_id: item.item_id.clone(),
            instance_id: item.instance_id.clone(),
        };
        if self.items.contains_key(&key) {
            return Err(SessionError::Duplicate);
        }
        self.items.insert(key, item);
        Ok(())
    }

    /// カテゴリ全体を検証してから置換する。検証失敗時は既存データを変更しない。
    pub fn replace_category(
        &mut self,
        category_id: &CategoryId,
        new_items: Vec<(CollectedItem, ItemDefinition)>,
    ) -> Result<(), SessionError> {
        let mut replacement = BTreeMap::new();

        for (item, definition) in new_items {
            if &item.category_id != category_id {
                return Err(ModelError::CategoryMismatch.into());
            }
            item.validate(&definition)?;
            let key = ResultKey {
                item_id: item.item_id.clone(),
                instance_id: item.instance_id.clone(),
            };
            if replacement.insert(key, item).is_some() {
                return Err(SessionError::Duplicate);
            }
        }

        self.items
            .retain(|_, item| &item.category_id != category_id);
        self.items.extend(replacement);
        Ok(())
    }
}
