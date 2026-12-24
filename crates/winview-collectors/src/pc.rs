use winview_core::{
    CategoryId, Collector, CollectorId, CollectorError, CollectedItem, ItemId,
    Provider, ProviderContext, ProviderError, ProviderId, ProviderRegistry, ProviderRequest,
};

/// PCカテゴリのBasic項目を取得するCollector。
/// 対応する項目を増やす場合は項目マスターとProvider実装を先に追加する。
pub struct PcCollector {
    provider_id: ProviderId,
    item_ids: Vec<ItemId>,
}

impl Default for PcCollector {
    fn default() -> Self {
        Self {
            provider_id: ProviderId::new("windows_system").expect("static provider id"),
            item_ids: ["os_name", "os_architecture", "computer_name", "system_processor_count"]
                .into_iter().map(|id| ItemId::new(id).expect("static item id")).collect(),
        }
    }
}

impl PcCollector {
    pub fn new() -> Self { Self::default() }
    pub fn requested_items(&self) -> &[ItemId] { &self.item_ids }
}

impl Collector for PcCollector {
    fn id(&self) -> CollectorId { CollectorId::new("pc_collector").expect("static collector id") }
    fn category_id(&self) -> CategoryId { CategoryId::new("pc").expect("static category id") }

    fn collect(
        &self,
        context: &ProviderContext,
        providers: &ProviderRegistry,
    ) -> Result<Vec<CollectedItem>, CollectorError> {
        let provider = providers.get(&self.provider_id).ok_or_else(|| {
            CollectorError::Internal(format!("Providerが登録されていません: {}", self.provider_id))
        })?;
        let response = provider.collect(&ProviderRequest { item_ids: self.item_ids.clone() }, context)
            .map_err(CollectorError::Provider)?;
        for item in &response.items {
            if item.category_id != self.category_id() || !self.item_ids.contains(&item.item_id) {
                return Err(CollectorError::Internal("PC Collectorの要求外項目がProviderから返されました".into()));
            }
            if item.source != self.provider_id {
                return Err(CollectorError::Internal("Provider IDと取得結果のSourceが一致しません".into()));
            }
        }
        Ok(response.items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winview_core::{ProviderCapabilities, ProviderResponse};
    use std::sync::Arc;

    struct FakePcProvider;
    impl Provider for FakePcProvider {
        fn id(&self) -> ProviderId { ProviderId::new("windows_system").unwrap() }
        fn capabilities(&self) -> ProviderCapabilities { ProviderCapabilities::default() }
        fn collect(&self, request: &ProviderRequest, _: &ProviderContext) -> Result<ProviderResponse, ProviderError> {
            assert_eq!(request.item_ids.len(), 4);
            Ok(ProviderResponse::default())
        }
    }

    #[test]
    fn requests_only_registered_pc_basic_fields() {
        let collector = PcCollector::new();
        assert_eq!(collector.category_id().as_str(), "pc");
        assert!(collector.requested_items().iter().any(|id| id.as_str() == "computer_name"));
        let mut registry = ProviderRegistry::default();
        registry.register(Arc::new(FakePcProvider)).unwrap();
        assert!(collector.collect(&ProviderContext::default(), &registry).unwrap().is_empty());
    }

    #[test]
    fn reports_missing_provider_without_panicking() {
        let collector = PcCollector::new();
        let registry = ProviderRegistry::default();
        assert!(collector.collect(&ProviderContext::default(), &registry).is_err());
    }
}
