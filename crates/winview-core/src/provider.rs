use std::{collections::BTreeMap, sync::Arc};

use crate::{
    error::ModelError,
    ids::{ItemId, ProviderId},
    models::CollectedItem,
};

#[derive(Debug, Clone, Default)]
pub struct ProviderCapabilities {
    pub supported_items: Vec<ItemId>,
    pub requires_elevation: bool,
    pub requires_service: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ProviderContext {
    pub is_elevated: bool,
    pub os_build: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct ProviderRequest {
    pub item_ids: Vec<ItemId>,
}

#[derive(Debug, Clone, Default)]
pub struct ProviderResponse {
    pub items: Vec<CollectedItem>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProviderError {
    #[error("Providerの実行に失敗しました: {0}")]
    Failed(String),
    #[error("要求された項目はこのProviderではサポートされません")]
    Unsupported,
}

pub trait Provider: Send + Sync {
    fn id(&self) -> ProviderId;
    fn capabilities(&self) -> ProviderCapabilities;
    fn collect(
        &self,
        request: &ProviderRequest,
        context: &ProviderContext,
    ) -> Result<ProviderResponse, ProviderError>;
}

#[derive(Default)]
pub struct ProviderRegistry {
    providers: BTreeMap<ProviderId, Arc<dyn Provider>>,
}

impl ProviderRegistry {
    pub fn register(&mut self, provider: Arc<dyn Provider>) -> Result<(), RegistryError> {
        let id = provider.id();
        if self.providers.contains_key(&id) {
            return Err(RegistryError::DuplicateProvider(id));
        }
        self.providers.insert(id, provider);
        Ok(())
    }

    pub fn get(&self, id: &ProviderId) -> Option<Arc<dyn Provider>> {
        self.providers.get(id).cloned()
    }

    pub fn len(&self) -> usize {
        self.providers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RegistryError {
    #[error("Provider IDが重複しています: {0}")]
    DuplicateProvider(ProviderId),
}

pub trait Collector: Send + Sync {
    fn id(&self) -> crate::CollectorId;
    fn category_id(&self) -> crate::CategoryId;
    fn collect(
        &self,
        context: &ProviderContext,
        providers: &ProviderRegistry,
    ) -> Result<Vec<CollectedItem>, CollectorError>;
}

#[derive(Debug, thiserror::Error)]
pub enum CollectorError {
    #[error("Provider実行エラー: {0}")]
    Provider(#[from] ProviderError),
    #[error("取得結果の検証エラー: {0}")]
    Validation(#[from] ModelError),
    #[error("Collector内部エラー: {0}")]
    Internal(String),
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestProvider {
        id: ProviderId,
    }

    impl Provider for TestProvider {
        fn id(&self) -> ProviderId {
            self.id.clone()
        }
        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities::default()
        }
        fn collect(
            &self,
            _: &ProviderRequest,
            _: &ProviderContext,
        ) -> Result<ProviderResponse, ProviderError> {
            Ok(ProviderResponse::default())
        }
    }

    #[test]
    fn registry_rejects_duplicate_ids() {
        let id = ProviderId::new("test_provider").unwrap();
        let provider = Arc::new(TestProvider { id: id.clone() });
        let mut registry = ProviderRegistry::default();
        registry.register(provider.clone()).unwrap();
        assert!(registry.register(provider).is_err());
        assert_eq!(registry.len(), 1);
    }
}
