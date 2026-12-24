use winview_core::{
    CategoryId, Collector, CollectorId, CollectorError, CollectedItem, ItemId,
    Provider, ProviderContext, ProviderError, ProviderId, ProviderRegistry, ProviderRequest,
};

/// PCカテゴリの基本情報、OS詳細、メモリ、ドライブ情報を取得するCollector。
pub struct PcCollector { provider_id: ProviderId, item_ids: Vec<ItemId> }

impl Default for PcCollector {
    fn default() -> Self {
        Self {
            provider_id: ProviderId::new("windows_system").expect("static provider id"),
            item_ids: [
                "os_name", "os_edition", "os_version", "os_build", "os_build_revision",
                "os_install_date", "os_last_boot", "os_architecture", "computer_name",
                "system_processor_count", "os_uptime", "memory_total", "memory_available",
                "memory_used", "memory_load", "drive_letter", "drive_label", "drive_type",
                "drive_filesystem", "drive_total", "drive_free", "drive_used", "drive_usage",
                "drive_ready",
            ].into_iter().map(|id| ItemId::new(id).expect("static item id")).collect(),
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
    fn collect(&self, context: &ProviderContext, providers: &ProviderRegistry) -> Result<Vec<CollectedItem>, CollectorError> {
        let provider = providers.get(&self.provider_id).ok_or_else(|| CollectorError::Internal(
            format!("Providerが登録されていません: {}", self.provider_id)))?;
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
    use std::sync::Arc;
    use winview_core::{ProviderCapabilities, ProviderResponse};

    struct FakePcProvider;
    impl Provider for FakePcProvider {
        fn id(&self) -> ProviderId { ProviderId::new("windows_system").unwrap() }
        fn capabilities(&self) -> ProviderCapabilities { ProviderCapabilities::default() }
        fn collect(&self, request: &ProviderRequest, _: &ProviderContext) -> Result<ProviderResponse, ProviderError> {
            assert_eq!(request.item_ids.len(), 24);
            Ok(ProviderResponse::default())
        }
    }

    #[test]
    fn requests_os_memory_and_drive_fields() {
        let collector = PcCollector::new();
        assert_eq!(collector.category_id().as_str(), "pc");
        for id in ["os_edition", "os_build", "os_build_revision", "memory_total", "drive_total"] {
            assert!(collector.requested_items().iter().any(|item| item.as_str() == id));
        }
        let mut registry = ProviderRegistry::default();
        registry.register(Arc::new(FakePcProvider)).unwrap();
        assert!(collector.collect(&ProviderContext::default(), &registry).unwrap().is_empty());
    }

    #[test]
    fn reports_missing_provider_without_panicking() {
        let collector = PcCollector::new();
        assert!(collector.collect(&ProviderContext::default(), &ProviderRegistry::default()).is_err());
    }
}
