//! NetworkカテゴリのWindows WMI Provider。
//! IPアドレス、MACアドレス、GUID、DNSサーバー、ルート宛先等の機微情報は取得しない。
use std::time::{SystemTime, UNIX_EPOCH};
use winview_core::{
    CategoryId, CollectionErrorInfo, CollectionStatus, CollectedItem, ErrorDomain, InstanceId,
    ItemId, Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderId,
    ProviderRequest, ProviderResponse, TypedValue,
};

pub struct NetworkWmiProvider;
const ITEMS: &[&str] = &[
    "network_adapter_name", "network_adapter_description", "network_adapter_index",
    "network_adapter_type", "network_adapter_status", "network_adapter_speed",
    "network_adapter_mtu", "network_adapter_admin_status", "network_adapter_oper_status",
    "network_adapter_virtual", "ipv4_prefix_length", "ipv4_subnet_mask",
    "ipv4_dhcp_enabled", "dhcp_enabled", "dns_suffix",
];

#[cfg(target_os = "windows")]
mod windows_impl {
    use serde::Deserialize;
    use wmi::WMIConnection;

    #[derive(Debug, Deserialize)]
    pub struct AdapterRecord {
        #[serde(rename = "Index")] pub index: Option<u32>,
        #[serde(rename = "Name")] pub name: Option<String>,
        #[serde(rename = "Description")] pub description: Option<String>,
        #[serde(rename = "AdapterType")] pub adapter_type: Option<String>,
        #[serde(rename = "NetConnectionStatus")] pub net_connection_status: Option<u16>,
        #[serde(rename = "Speed")] pub speed: Option<u64>,
        #[serde(rename = "PhysicalAdapter")] pub physical_adapter: Option<bool>,
        #[serde(rename = "NetEnabled")] pub net_enabled: Option<bool>,
    }
    #[derive(Debug, Deserialize)]
    pub struct ConfigurationRecord {
        #[serde(rename = "Index")] pub index: Option<u32>,
        #[serde(rename = "DHCPEnabled")] pub dhcp_enabled: Option<bool>,
        #[serde(rename = "IPSubnet")] pub ip_subnet: Option<Vec<String>>,
        #[serde(rename = "MTU")] pub mtu: Option<u32>,
        #[serde(rename = "DNSDomain")] pub dns_domain: Option<String>,
    }
    pub fn adapters(con: &WMIConnection) -> Result<Vec<AdapterRecord>, String> {
        con.raw_query::<AdapterRecord>("SELECT Index, Name, Description, AdapterType, NetConnectionStatus, Speed, PhysicalAdapter, NetEnabled FROM Win32_NetworkAdapter").map_err(|e| e.to_string())
    }
    pub fn configurations(con: &WMIConnection) -> Result<Vec<ConfigurationRecord>, String> {
        con.raw_query::<ConfigurationRecord>("SELECT Index, DHCPEnabled, IPSubnet, MTU, DNSDomain FROM Win32_NetworkAdapterConfiguration").map_err(|e| e.to_string())
    }
}

impl NetworkWmiProvider {
    fn now() -> String {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let days = (seconds / 86_400) as i64; let day_seconds = seconds % 86_400;
        let z = days + 719_468; let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097; let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let mut year = yoe + era * 400; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153; let day = doy - (153 * mp + 2) / 5 + 1;
        let month = mp + if mp < 10 { 3 } else { -9 }; year += i64::from(month <= 2);
        format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", day_seconds / 3600, (day_seconds % 3600) / 60, day_seconds % 60)
    }
    fn status_code(code: u16) -> &'static str {
        match code { 0=>"disconnected",1=>"connecting",2=>"connected",3=>"disconnecting",4=>"hardware_not_present",5=>"hardware_disabled",6=>"hardware_malfunction",7=>"media_disconnected",8=>"authenticating",9=>"authentication_succeeded",10=>"authentication_failed",11=>"invalid_address",12=>"credentials_required",_=>"unknown" }
    }
    fn ipv4_mask_prefix(mask: &str) -> Option<u64> {
        let address: std::net::Ipv4Addr = mask.parse().ok()?; let bits = u32::from_be_bytes(address.octets());
        let prefix = bits.leading_ones(); let expected = if prefix == 0 { 0 } else { u32::MAX << (32-prefix) };
        (bits == expected).then_some(u64::from(prefix))
    }
    fn make_item(id: &str, instance: Option<InstanceId>, value: Option<TypedValue>, error: Option<&str>, provider: &ProviderId, at: &str) -> CollectedItem {
        let (status, detail) = match (&value, error) {
            (Some(_), _) => (CollectionStatus::Success, None),
            (None, Some(message)) => (CollectionStatus::Error, Some(message.to_string())),
            (None, None) => (CollectionStatus::NotPresent, None),
        };
        let error = detail.map(|detail| CollectionErrorInfo { code:"NETWORK_WMI_QUERY_FAILED".into(), domain:ErrorDomain::Wmi, message_key:"collection.wmi_query_failed".into(), detail:Some(detail), retryable:true });
        CollectedItem { category_id:CategoryId::new("network").unwrap(), item_id:ItemId::new(id).unwrap(), instance_id:instance, value, status, source:provider.clone(), collected_at:at.into(), duration_ms:None, error }
    }

    #[cfg(target_os = "windows")]
    fn collect_windows(&self, request: &ProviderRequest) -> Result<ProviderResponse, ProviderError> {
        let connection = wmi::WMIConnection::new().map_err(|e| ProviderError::Failed(e.to_string()))?;
        let adapters = windows_impl::adapters(&connection).map_err(ProviderError::Failed)?;
        let configs = windows_impl::configurations(&connection).map_err(ProviderError::Failed)?;
        let config_by_index: std::collections::BTreeMap<u32, _> = configs.into_iter().filter_map(|row| row.index.map(|i|(i,row))).collect();
        let at = Self::now(); let provider = self.id(); let mut items = Vec::new();
        for requested in &request.item_ids {
            let id = requested.as_str();
            if id == "dns_suffix" {
                for (index, config) in &config_by_index {
                    let value = config.dns_domain.clone().filter(|v|!v.is_empty()).map(TypedValue::String);
                    items.push(Self::make_item(id, Some(InstanceId::new(format!("adapter_{index}")).unwrap()), value, None, &provider, &at));
                }
                continue;
            }
            if adapters.is_empty() { items.push(Self::make_item(id,None,None,None,&provider,&at)); continue; }
            for adapter in &adapters {
                let Some(index) = adapter.index else { continue; };
                let config = config_by_index.get(&index);
                let value = match id {
                    "network_adapter_name" => adapter.name.clone().map(TypedValue::String),
                    "network_adapter_description" => adapter.description.clone().map(TypedValue::String),
                    "network_adapter_index" => Some(TypedValue::UInt64(u64::from(index))),
                    "network_adapter_type" => adapter.adapter_type.clone().map(TypedValue::String),
                    "network_adapter_status"|"network_adapter_oper_status" => adapter.net_connection_status.map(|v|TypedValue::String(Self::status_code(v).into())),
                    "network_adapter_speed" => adapter.speed.map(TypedValue::UInt64),
                    "network_adapter_mtu" => config.and_then(|v|v.mtu).map(|v|TypedValue::UInt64(u64::from(v))),
                    "network_adapter_admin_status" => adapter.net_enabled.map(|v|TypedValue::String(if v {"enabled"} else {"disabled"}.into())),
                    "network_adapter_virtual" => adapter.physical_adapter.map(|v|TypedValue::Boolean(!v)),
                    "ipv4_dhcp_enabled"|"dhcp_enabled" => config.and_then(|v|v.dhcp_enabled).map(TypedValue::Boolean),
                    "ipv4_subnet_mask" => config.and_then(|v|v.ip_subnet.as_ref()).and_then(|m|m.iter().find(|s|s.parse::<std::net::Ipv4Addr>().is_ok())).cloned().map(TypedValue::IpAddress),
                    "ipv4_prefix_length" => config.and_then(|v|v.ip_subnet.as_ref()).and_then(|m|m.iter().find_map(|s|Self::ipv4_mask_prefix(s))).map(TypedValue::UInt64),
                    _ => return Err(ProviderError::Unsupported),
                };
                items.push(Self::make_item(id,Some(InstanceId::new(format!("adapter_{index}")).unwrap()),value,None,&provider,&at));
            }
        }
        Ok(ProviderResponse { items })
    }
}

impl Provider for NetworkWmiProvider {
    fn id(&self) -> ProviderId { ProviderId::new("network_windows").expect("static provider id") }
    fn capabilities(&self) -> ProviderCapabilities { ProviderCapabilities { supported_items:ITEMS.iter().map(|id|ItemId::new(*id).unwrap()).collect(), requires_elevation:false, requires_service:None } }
    fn collect(&self, request:&ProviderRequest, _context:&ProviderContext) -> Result<ProviderResponse,ProviderError> {
        if request.item_ids.iter().any(|id|!ITEMS.contains(&id.as_str())) { return Err(ProviderError::Unsupported); }
        if request.item_ids.is_empty() { return Ok(ProviderResponse::default()); }
        #[cfg(target_os = "windows")]
        { self.collect_windows(request) }
        #[cfg(not(target_os = "windows"))]
        {
            let at=Self::now(); let provider=self.id();
            let items=request.item_ids.iter().map(|id|Self::make_item(id.as_str(),None,None,Some("Windows専用Providerです"),&provider,&at)).collect();
            Ok(ProviderResponse { items })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn converts_only_contiguous_ipv4_masks() {
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("255.255.255.0"),Some(24));
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("255.255.0.0"),Some(16));
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("0.0.0.0"),Some(0));
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("255.0.255.0"),None);
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("not-an-address"),None);
    }
    #[test]
    fn connection_status_mapping_is_stable() {
        assert_eq!(NetworkWmiProvider::status_code(2),"connected");
        assert_eq!(NetworkWmiProvider::status_code(7),"media_disconnected");
        assert_eq!(NetworkWmiProvider::status_code(999),"unknown");
    }
}
