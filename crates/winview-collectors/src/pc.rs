use winview_core::{
    CategoryId, CollectedItem, Collector, CollectorError, CollectorId, ItemId, ProviderContext,
    ProviderId, ProviderRegistry, ProviderRequest,
};

/// PCカテゴリのWindows API系・WMI系取得を統合するCollector。
pub struct PcCollector {
    windows_provider_id: ProviderId,
    wmi_provider_id: ProviderId,
    windows_item_ids: Vec<ItemId>,
    wmi_item_ids: Vec<ItemId>,
}
impl Default for PcCollector {
    fn default() -> Self {
        Self {
            windows_provider_id: ProviderId::new("windows_system").expect("static provider id"),
            wmi_provider_id: ProviderId::new("wmi_hardware").expect("static provider id"),
            windows_item_ids: [
                "os_name",
                "os_edition",
                "os_version",
                "os_build",
                "os_build_revision",
                "os_install_date",
                "os_last_boot",
                "os_architecture",
                "computer_name",
                "system_processor_count",
                "os_uptime",
                "power_source",
                "battery_present",
                "system_boot_mode",
                "memory_total",
                "memory_available",
                "memory_used",
                "memory_load",
                "drive_letter",
                "drive_label",
                "drive_type",
                "drive_filesystem",
                "drive_total",
                "drive_free",
                "drive_used",
                "drive_usage",
                "drive_ready",
            ]
            .into_iter()
            .map(|s| ItemId::new(s).expect("static item id"))
            .collect(),
            wmi_item_ids: [
                "manufacturer",
                "model",
                "system_type",
                "bios_manufacturer",
                "bios_version",
                "bios_release_date",
                "display_name",
                "display_resolution",
                "display_refresh_rate",
                "display_adapter",
                "gpu_name",
                "gpu_vendor",
                "gpu_driver_version",
                "battery_status",
                "battery_percent",
                "battery_full_capacity",
                "battery_design_capacity",
                "system_hypervisor",
            ]
            .into_iter()
            .map(|s| ItemId::new(s).expect("static item id"))
            .collect(),
        }
    }
}
impl PcCollector {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_requested_items(mut self, requested: &[ItemId]) -> Self {
        self.windows_item_ids.retain(|id| requested.contains(id));
        self.wmi_item_ids.retain(|id| requested.contains(id));
        self
    }
    pub fn requested_items(&self) -> Vec<&ItemId> {
        self.windows_item_ids
            .iter()
            .chain(&self.wmi_item_ids)
            .collect()
    }
    fn validate(
        items: &[CollectedItem],
        requested: &[ItemId],
        provider: &ProviderId,
    ) -> Result<(), CollectorError> {
        for item in items {
            if item.category_id != CategoryId::new("pc").unwrap()
                || !requested.contains(&item.item_id)
            {
                return Err(CollectorError::Internal(
                    "PC Collectorの要求外項目がProviderから返されました".into(),
                ));
            }
            if item.source != *provider {
                return Err(CollectorError::Internal(
                    "Provider IDと取得結果のSourceが一致しません".into(),
                ));
            }
        }
        Ok(())
    }
}
impl Collector for PcCollector {
    fn id(&self) -> CollectorId {
        CollectorId::new("pc_collector").expect("static collector id")
    }
    fn category_id(&self) -> CategoryId {
        CategoryId::new("pc").expect("static category id")
    }
    fn collect(
        &self,
        context: &ProviderContext,
        providers: &ProviderRegistry,
    ) -> Result<Vec<CollectedItem>, CollectorError> {
        let mut combined = Vec::new();
        for (provider_id, requested) in [
            (&self.windows_provider_id, &self.windows_item_ids),
            (&self.wmi_provider_id, &self.wmi_item_ids),
        ] {
            let provider = providers.get(provider_id).ok_or_else(|| {
                CollectorError::Internal(format!("Providerが登録されていません: {provider_id}"))
            })?;
            let response = provider
                .collect(
                    &ProviderRequest {
                        item_ids: requested.clone(),
                    },
                    context,
                )
                .map_err(CollectorError::Provider)?;
            Self::validate(&response.items, requested, provider_id)?;
            combined.extend(response.items);
        }
        Ok(combined)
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
            _: &ProviderContext,
        ) -> Result<ProviderResponse, ProviderError> {
            assert_eq!(request.item_ids.len(), self.expected);
            Ok(ProviderResponse::default())
        }
    }
    #[test]
    fn routes_requests_to_windows_and_wmi_providers() {
        let collector = PcCollector::new();
        for id in [
            "os_edition",
            "memory_total",
            "drive_total",
            "manufacturer",
            "bios_version",
        ] {
            assert!(
                collector
                    .requested_items()
                    .iter()
                    .any(|item| item.as_str() == id)
            );
        }
        let mut registry = ProviderRegistry::default();
        registry
            .register(Arc::new(FakeProvider {
                id: ProviderId::new("windows_system").unwrap(),
                expected: 27,
            }))
            .unwrap();
        registry
            .register(Arc::new(FakeProvider {
                id: ProviderId::new("wmi_hardware").unwrap(),
                expected: 18,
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
    fn reports_missing_provider_without_panicking() {
        assert!(
            PcCollector::new()
                .collect(&ProviderContext::default(), &ProviderRegistry::default())
                .is_err()
        );
    }
}
