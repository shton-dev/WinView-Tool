use winview_core::{
    CategoryId, CollectedItem, Collector, CollectorError, CollectorId, ItemId, ProviderContext,
    ProviderId, ProviderRegistry, ProviderRequest,
};

/// CPUカテゴリのWMI取得を統合するCollector。
pub struct CpuCollector {
    provider_id: ProviderId,
    item_ids: Vec<ItemId>,
}

impl Default for CpuCollector {
    fn default() -> Self {
        Self {
            provider_id: ProviderId::new("cpu_wmi").expect("static provider id"),
            item_ids: [
                "cpu_name",
                "cpu_vendor",
                "cpu_vendor_name",
                "cpu_architecture",
                "cpu_socket",
                "cpu_package_count",
                "cpu_physical_cores",
                "cpu_logical_processors",
                "cpu_max_clock",
                "cpu_current_clock",
                "cpu_l2_cache",
                "cpu_l3_cache",
                "cpu_virtualization_supported",
                "cpu_virtualization_enabled",
            ]
            .into_iter()
            .map(|id| ItemId::new(id).expect("static item id"))
            .collect(),
        }
    }
}

impl CpuCollector {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_requested_items(mut self, requested: &[ItemId]) -> Self {
        self.item_ids.retain(|id| requested.contains(id));
        self
    }

    pub fn requested_items(&self) -> &[ItemId] {
        &self.item_ids
    }
}

impl Collector for CpuCollector {
    fn id(&self) -> CollectorId {
        CollectorId::new("cpu_collector").expect("static collector id")
    }

    fn category_id(&self) -> CategoryId {
        CategoryId::new("cpu").expect("static category id")
    }

    fn collect(
        &self,
        context: &ProviderContext,
        providers: &ProviderRegistry,
    ) -> Result<Vec<CollectedItem>, CollectorError> {
        let provider = providers.get(&self.provider_id).ok_or_else(|| {
            CollectorError::Internal(format!(
                "Providerが登録されていません: {}",
                self.provider_id
            ))
        })?;
        let response = provider
            .collect(
                &ProviderRequest {
                    item_ids: self.item_ids.clone(),
                },
                context,
            )
            .map_err(CollectorError::Provider)?;
        for item in &response.items {
            if item.category_id != self.category_id() || !self.item_ids.contains(&item.item_id) {
                return Err(CollectorError::Internal(
                    "CPU Collectorの要求外項目がProviderから返されました".into(),
                ));
            }
            if item.source != self.provider_id {
                return Err(CollectorError::Internal(
                    "Provider IDと取得結果のSourceが一致しません".into(),
                ));
            }
        }
        Ok(response.items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use winview_core::{Provider, ProviderError};
    use winview_core::{ProviderCapabilities, ProviderResponse};

    struct FakeProvider {
        id: ProviderId,
        expected: usize,
    }

    impl Provider for FakeProvider {
        fn id(&self) -> ProviderId {
            self.id.clone()
        }
        fn capabilities(&self) -> ProviderCapabilities {
            ProviderCapabilities::default()
        }
        fn collect(
            &self,
            request: &ProviderRequest,
            _context: &ProviderContext,
        ) -> Result<ProviderResponse, ProviderError> {
            assert_eq!(request.item_ids.len(), self.expected);
            Ok(ProviderResponse::default())
        }
    }

    #[test]
    fn routes_cpu_items_to_wmi_provider() {
        let collector = CpuCollector::new();
        assert!(
            collector
                .requested_items()
                .iter()
                .any(|id| id.as_str() == "cpu_physical_cores")
        );
        let mut registry = ProviderRegistry::default();
        registry
            .register(Arc::new(FakeProvider {
                id: ProviderId::new("cpu_wmi").unwrap(),
                expected: 14,
            }))
            .unwrap();
        assert!(
            collector
                .collect(&ProviderContext::default(), &registry)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn reports_missing_provider() {
        assert!(
            CpuCollector::new()
                .collect(&ProviderContext::default(), &ProviderRegistry::default())
                .is_err()
        );
    }
}
