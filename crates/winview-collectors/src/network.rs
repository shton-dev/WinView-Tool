use winview_core::{
    CategoryId, CollectedItem, Collector, CollectorError, CollectorId, ItemId, ProviderContext,
    ProviderId, ProviderRegistry, ProviderRequest,
};

/// Networkカテゴリのうち、現時点でProvider実装済みの項目を取得する。
pub struct NetworkCollector {
    provider_id: ProviderId,
    item_ids: Vec<ItemId>,
}

impl Default for NetworkCollector {
    fn default() -> Self {
        Self {
            provider_id: ProviderId::new("network_windows").expect("static provider id"),
            item_ids: [
                "network_adapter_name",
                "network_adapter_description",
                "network_adapter_index",
                "network_adapter_guid",
                "network_adapter_mac",
                "network_adapter_luid",
                "network_adapter_type",
                "network_adapter_status",
                "network_adapter_speed",
                "network_adapter_mtu",
                "network_adapter_admin_status",
                "network_adapter_oper_status",
                "network_adapter_virtual",
                "ipv4_address",
                "ipv4_apipa",
                "ipv4_prefix_length",
                "ipv4_subnet_mask",
                "ipv4_dhcp_enabled",
                "ipv4_gateway",
                "ipv6_address",
                "ipv6_prefix_length",
                "ipv6_scope_id",
                "ipv6_address_type",
                "ipv6_dad_state",
                "ipv6_preferred_lifetime",
                "ipv6_valid_lifetime",
                "ipv6_gateway",
                "dhcp_enabled",
                "dhcp_server_ipv4",
                "dhcp_lease_obtained",
                "dhcp_lease_expires",
                "dns_server_address",
                "dns_suffix",
                "dns_registration_enabled",
                "dns_domain",
                "vpn_profile_name",
                "vpn_connection_state",
                "virtual_adapter_type",
                "dns_search_list",
                "dns_suffix_devolution",
                "interface_metric_ipv4",
                "interface_ipv6_enabled",
                "interface_metric_ipv6",
                "interface_forwarding",
                "interface_weak_host_send",
                "interface_weak_host_receive",
                "interface_router_discovery",
                "proxy_winhttp_enabled",
                "proxy_winhttp_server",
                "proxy_winhttp_bypass",
                "proxy_user_server",
                "proxy_user_bypass",
                "proxy_pac_url",
                "proxy_user_enabled",
                "proxy_auto_detect",
                "route_family",
                "gateway_metric",
                "gateway_is_default",
                "gateway_interface_index",
                "gateway_family",
                "gateway_address",
                "gateway_interface_name",
                "route_destination",
                "route_prefix_length",
                "route_next_hop",
                "route_interface_index",
                "route_interface_luid",
                "route_metric",
                "route_protocol",
                "route_origin",
                "route_age",
                "route_valid_lifetime",
                "route_preferred_lifetime",
                "route_is_default",
                "network_bytes_received",
                "network_bytes_sent",
                "network_unicast_received",
                "network_unicast_sent",
                "network_packets_received",
                "network_packets_sent",
                "network_in_errors",
                "network_out_errors",
                "network_in_discards",
                "network_out_discards",
            ]
            .into_iter()
            .map(|id| ItemId::new(id).expect("static item id"))
            .collect(),
        }
    }
}

impl NetworkCollector {
    pub fn new() -> Self {
        Self::default()
    }

    /// 調査レベルで選択された項目と、実装済み項目の積集合だけを要求する。
    pub fn with_requested_items(mut self, requested: &[ItemId]) -> Self {
        self.item_ids.retain(|id| requested.contains(id));
        self
    }

    pub fn requested_items(&self) -> &[ItemId] {
        &self.item_ids
    }
}

impl Collector for NetworkCollector {
    fn id(&self) -> CollectorId {
        CollectorId::new("network_collector").expect("static collector id")
    }
    fn category_id(&self) -> CategoryId {
        CategoryId::new("network").expect("static category id")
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
                    "Network Collectorの要求外項目がProviderから返されました".into(),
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
        expected: Vec<ItemId>,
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
            assert_eq!(request.item_ids, self.expected);
            Ok(ProviderResponse::default())
        }
    }

    #[test]
    fn routes_only_implemented_network_items() {
        let collector = NetworkCollector::new();
        for id in [
            "network_adapter_name",
            "network_adapter_mtu",
            "ipv4_prefix_length",
            "dhcp_enabled",
            "interface_metric_ipv4",
            "interface_metric_ipv6",
        ] {
            assert!(
                collector
                    .requested_items()
                    .iter()
                    .any(|item| item.as_str() == id)
            );
        }
        assert!(
            collector
                .requested_items()
                .iter()
                .any(|item| item.as_str() == "route_destination")
        );
        let mut registry = ProviderRegistry::default();
        registry
            .register(Arc::new(FakeProvider {
                id: ProviderId::new("network_windows").unwrap(),
                expected: collector.requested_items().to_vec(),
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
    fn requested_items_are_intersected_with_implemented_items() {
        let selected = vec![
            ItemId::new("network_adapter_name").unwrap(),
            ItemId::new("network_adapter_mac").unwrap(),
            ItemId::new("dhcp_server_ipv6").unwrap(),
        ];
        let collector = NetworkCollector::new().with_requested_items(&selected);
        assert_eq!(
            collector.requested_items(),
            &[
                ItemId::new("network_adapter_name").unwrap(),
                ItemId::new("network_adapter_mac").unwrap(),
            ]
        );
    }

    #[test]
    fn reports_missing_provider_without_panicking() {
        assert!(
            NetworkCollector::new()
                .collect(&ProviderContext::default(), &ProviderRegistry::default())
                .is_err()
        );
    }
}
