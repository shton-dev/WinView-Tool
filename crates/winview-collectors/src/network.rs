use std::sync::Arc;

use winview_core::{
    CategoryId, Collector, CollectorError, CollectorId, CollectedItem, ItemId, Provider,
    ProviderContext, ProviderError, ProviderId, ProviderRegistry, ProviderRequest,
};

/// Networkカテゴリの取得要求をWindowsネットワークProviderへ振り分けるCollector。
///
/// API呼び出しやWindows固有型はProvider側に閉じ込める。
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
                "network_adapter_guid",
                "network_adapter_index",
                "network_adapter_luid",
                "network_adapter_type",
                "network_adapter_mac",
                "network_adapter_status",
                "network_adapter_speed",
                "network_adapter_mtu",
                "network_adapter_admin_status",
                "network_adapter_oper_status",
                "network_adapter_virtual",
                "ipv4_address",
                "ipv4_prefix_length",
                "ipv4_subnet_mask",
                "ipv4_gateway",
                "ipv4_dhcp_enabled",
                "ipv4_dhcp_server",
                "ipv4_dhcp_lease_start",
                "ipv4_dhcp_lease_end",
                "ipv4_apipa",
                "ipv6_address",
                "ipv6_prefix_length",
                "ipv6_gateway",
                "ipv6_scope_id",
                "ipv6_address_type",
                "ipv6_temporary",
                "ipv6_dad_state",
                "ipv6_preferred_lifetime",
                "ipv6_valid_lifetime",
                "dhcp_enabled",
                "dhcp_server_ipv4",
                "dhcp_server_ipv6",
                "dhcp_lease_obtained",
                "dhcp_lease_expires",
                "dhcp_domain",
                "dns_server_address",
                "dns_suffix",
                "dns_search_list",
                "dns_suffix_devolution",
                "dns_registration_enabled",
                "dns_domain",
                "gateway_address",
                "gateway_family",
                "gateway_interface_index",
                "gateway_interface_name",
                "gateway_metric",
                "gateway_is_default",
                "route_family",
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
                "interface_metric_ipv4",
                "interface_metric_ipv6",
                "interface_forwarding",
                "interface_weak_host_send",
                "interface_weak_host_receive",
                "interface_router_discovery",
                "interface_ipv6_enabled",
                "proxy_winhttp_enabled",
                "proxy_winhttp_server",
                "proxy_winhttp_bypass",
                "proxy_user_enabled",
                "proxy_user_server",
                "proxy_user_bypass",
                "proxy_auto_detect",
                "proxy_pac_url",
                "vpn_adapter_name",
                "vpn_adapter_description",
                "vpn_adapter_status",
                "vpn_adapter_ip",
                "vpn_adapter_gateway",
                "vpn_profile_name",
                "vpn_connection_state",
                "virtual_adapter_type",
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

    /// 調査レベルで選択された項目だけをProvider要求に残す。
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
    use winview_core::{ProviderCapabilities, ProviderResponse};

    struct FakeProvider {
        id: ProviderId,
        expected_items: Vec<ItemId>,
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
            assert_eq!(request.item_ids, self.expected_items);
            Ok(ProviderResponse::default())
        }
    }

    #[test]
    fn routes_network_items_to_windows_provider() {
        let collector = NetworkCollector::new();
        for id in [
            "network_adapter_name",
            "ipv4_address",
            "ipv6_address",
            "route_destination",
            "route_next_hop",
            "interface_metric_ipv4",
            "proxy_user_enabled",
        ] {
            assert!(collector
                .requested_items()
                .iter()
                .any(|item| item.as_str() == id));
        }

        let mut registry = ProviderRegistry::default();
        registry
            .register(Arc::new(FakeProvider {
                id: ProviderId::new("network_windows").unwrap(),
                expected_items: collector.requested_items().to_vec(),
            }))
            .unwrap();

        assert!(collector
            .collect(&ProviderContext::default(), &registry)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn requested_items_can_be_restricted_by_metadata_selection() {
        let selected = vec![
            ItemId::new("network_adapter_name").unwrap(),
            ItemId::new("route_destination").unwrap(),
        ];
        let collector = NetworkCollector::new().with_requested_items(&selected);
        assert_eq!(collector.requested_items(), selected.as_slice());
    }

    #[test]
    fn reports_missing_provider_without_panicking() {
        assert!(NetworkCollector::new()
            .collect(&ProviderContext::default(), &ProviderRegistry::default())
            .is_err());
    }
}
