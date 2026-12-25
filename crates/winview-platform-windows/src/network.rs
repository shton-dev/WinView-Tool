//! NetworkカテゴリのWindows WMI Provider。
//! IPアドレス等の機微情報は、UIからの個別許可がある項目だけ取得する。
use std::time::{SystemTime, UNIX_EPOCH};
use winview_core::{
    CategoryId, CollectedItem, CollectionErrorInfo, CollectionStatus, ErrorDomain, InstanceId,
    ItemId, Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderId,
    ProviderRequest, ProviderResponse, TypedValue,
};

pub struct NetworkWmiProvider;
const ITEMS: &[&str] = &[
    "network_adapter_name",
    "network_adapter_description",
    "network_adapter_index",
    "network_adapter_type",
    "network_adapter_status",
    "network_adapter_speed",
    "network_adapter_mtu",
    "network_adapter_admin_status",
    "network_adapter_oper_status",
    "network_adapter_virtual",
    "ipv4_prefix_length",
    "ipv4_subnet_mask",
    "ipv4_dhcp_enabled",
    "dhcp_enabled",
    "ipv4_dhcp_lease_start",
    "ipv4_dhcp_lease_end",
    "dhcp_lease_obtained",
    "dhcp_lease_expires",
    "dns_suffix",
    "proxy_winhttp_enabled",
    "proxy_user_enabled",
    "proxy_auto_detect",
    "ipv6_prefix_length",
    "ipv6_scope_id",
    "ipv6_dad_state",
    "ipv6_preferred_lifetime",
    "ipv6_valid_lifetime",
    "dns_search_list",
    "dns_registration_enabled",
    "ipv4_dhcp_server",
    "dhcp_server_ipv4",
    "ipv4_address",
    "ipv6_address",
    "ipv4_gateway",
    "ipv6_gateway",
    "dns_server_address",
    "gateway_address",
    "interface_metric_ipv4",
    "interface_metric_ipv6",
    "interface_forwarding",
    "interface_weak_host_send",
    "interface_weak_host_receive",
    "interface_router_discovery",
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
    "route_family",
    "route_destination",
    "route_prefix_length",
    "route_next_hop",
    "route_interface_index",
    "route_metric",
    "route_protocol",
    "route_origin",
    "route_age",
    "route_valid_lifetime",
    "route_preferred_lifetime",
    "route_is_default",
];

#[cfg(target_os = "windows")]
mod windows_impl {
    use serde::Deserialize;
    use wmi::WMIConnection;

    #[derive(Debug, Deserialize)]
    pub struct AdapterRecord {
        #[serde(rename = "Index")]
        pub index: Option<u32>,
        #[serde(rename = "InterfaceIndex")]
        pub interface_index: Option<u32>,
        #[serde(rename = "Name")]
        pub name: Option<String>,
        #[serde(rename = "Description")]
        pub description: Option<String>,
        #[serde(rename = "AdapterType")]
        pub adapter_type: Option<String>,
        #[serde(rename = "NetConnectionStatus")]
        pub net_connection_status: Option<u16>,
        #[serde(rename = "Speed")]
        pub speed: Option<u64>,
        #[serde(rename = "PhysicalAdapter")]
        pub physical_adapter: Option<bool>,
        #[serde(rename = "NetEnabled")]
        pub net_enabled: Option<bool>,
    }
    #[derive(Debug, Deserialize)]
    pub struct ConfigurationRecord {
        #[serde(rename = "Index")]
        pub index: Option<u32>,
        #[serde(rename = "DHCPEnabled")]
        pub dhcp_enabled: Option<bool>,
        #[serde(rename = "DHCPLeaseObtained")]
        pub dhcp_lease_obtained: Option<String>,
        #[serde(rename = "DHCPLeaseExpires")]
        pub dhcp_lease_expires: Option<String>,
        #[serde(rename = "MTU")]
        pub mtu: Option<u32>,
        #[serde(rename = "DNSDomain")]
        pub dns_domain: Option<String>,
        #[serde(rename = "DNSDomainSuffixSearchOrder")]
        pub dns_search_order: Option<Vec<String>>,
        #[serde(rename = "FullDNSRegistrationEnabled")]
        pub dns_registration_enabled: Option<bool>,
    }
    #[derive(Debug, Deserialize)]
    pub struct AddressRecord {
        #[serde(rename = "Index")]
        pub index: Option<u32>,
        #[serde(rename = "DHCPServer")]
        pub dhcp_server: Option<String>,
        #[serde(rename = "DHCPEnabled")]
        pub dhcp_enabled: Option<bool>,
        #[serde(rename = "DefaultIPGateway")]
        pub default_gateway: Option<Vec<String>>,
        #[serde(rename = "DNSServerSearchOrder")]
        pub dns_servers: Option<Vec<String>>,
    }

    pub fn addresses(con: &WMIConnection) -> Result<Vec<AddressRecord>, String> {
        con.raw_query::<AddressRecord>("SELECT Index, DHCPServer, DHCPEnabled, DefaultIPGateway, DNSServerSearchOrder FROM Win32_NetworkAdapterConfiguration")
            .map_err(|_| "ネットワークアドレスのWMI取得に失敗しました".into())
    }

    pub fn adapters(con: &WMIConnection) -> Result<Vec<AdapterRecord>, String> {
        con.raw_query::<AdapterRecord>("SELECT Index, InterfaceIndex, Name, Description, AdapterType, NetConnectionStatus, Speed, PhysicalAdapter, NetEnabled FROM Win32_NetworkAdapter").map_err(|e| e.to_string())
    }
    pub fn configurations(con: &WMIConnection) -> Result<Vec<ConfigurationRecord>, String> {
        con.raw_query::<ConfigurationRecord>("SELECT Index, DHCPEnabled, DHCPLeaseObtained, DHCPLeaseExpires, MTU, DNSDomain, DNSDomainSuffixSearchOrder, FullDNSRegistrationEnabled FROM Win32_NetworkAdapterConfiguration").map_err(|e| e.to_string())
    }
}

#[derive(Debug, Clone)]
struct RouteSnapshot {
    family: &'static str,
    destination: std::net::IpAddr,
    prefix_length: u8,
    next_hop: std::net::IpAddr,
    interface_index: u32,
    metric: u32,
    protocol: String,
    origin: String,
    age_seconds: u32,
    valid_lifetime_seconds: u32,
    preferred_lifetime_seconds: u32,
}

#[cfg(target_os = "windows")]
mod route_api {
    use super::RouteSnapshot;
    use std::{
        net::{IpAddr, Ipv4Addr, Ipv6Addr},
        ptr,
    };
    use windows::Win32::{
        NetworkManagement::IpHelper::{
            FreeMibTable, GetIpForwardTable2, MIB_IPFORWARD_ROW2, MIB_IPFORWARD_TABLE2,
        },
        Networking::WinSock::{ADDRESS_FAMILY, SOCKADDR_INET},
    };

    struct MibTable(*mut MIB_IPFORWARD_TABLE2);
    impl Drop for MibTable {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    FreeMibTable(self.0.cast());
                }
            }
        }
    }

    unsafe fn sockaddr_to_ip(address: &SOCKADDR_INET) -> Option<IpAddr> {
        match unsafe { address.si_family.0 } {
            2 => Some(IpAddr::V4(Ipv4Addr::from(unsafe { address.Ipv4.sin_addr }))),
            23 => Some(IpAddr::V6(Ipv6Addr::from(unsafe {
                address.Ipv6.sin6_addr
            }))),
            _ => None,
        }
    }

    pub fn collect_routes() -> Result<Vec<RouteSnapshot>, String> {
        let mut raw_table: *mut MIB_IPFORWARD_TABLE2 = ptr::null_mut();
        let result = unsafe { GetIpForwardTable2(ADDRESS_FAMILY(0), &mut raw_table) };
        let table = MibTable(raw_table);
        if result != windows::Win32::Foundation::ERROR_SUCCESS {
            // ERROR_NOT_FOUND: 指定されたファミリーの経路が存在しない。
            if result == windows::Win32::Foundation::ERROR_NOT_FOUND {
                return Ok(Vec::new());
            }
            return Err(format!("GetIpForwardTable2 failed: Win32 error {result:?}"));
        }
        if table.0.is_null() {
            return Ok(Vec::new());
        }

        let count = unsafe { (*table.0).NumEntries as usize };
        let first = unsafe { ptr::addr_of!((*table.0).Table).cast::<MIB_IPFORWARD_ROW2>() };
        let mut routes = Vec::with_capacity(count);
        for index in 0..count {
            // Table2の可変長配列はAPI所有メモリ。各要素は構造体境界で読み取る。
            let row = unsafe { first.add(index).read_unaligned() };
            let destination = unsafe { sockaddr_to_ip(&row.DestinationPrefix.Prefix) }
                .ok_or_else(|| format!("ルート宛先のアドレスファミリーが不正です: {}", index))?;
            let next_hop = unsafe { sockaddr_to_ip(&row.NextHop) }.ok_or_else(|| {
                format!("ルート次ホップのアドレスファミリーが不正です: {}", index)
            })?;
            let family = if destination.is_ipv4() {
                "ipv4"
            } else {
                "ipv6"
            };
            routes.push(RouteSnapshot {
                family,
                destination,
                prefix_length: row.DestinationPrefix.PrefixLength,
                next_hop,
                interface_index: row.InterfaceIndex,
                metric: row.Metric,
                protocol: format!("{:?}", row.Protocol),
                origin: format!("{:?}", row.Origin),
                age_seconds: row.Age,
                valid_lifetime_seconds: row.ValidLifetime,
                preferred_lifetime_seconds: row.PreferredLifetime,
            });
        }
        Ok(routes)
    }
}

#[cfg(any(target_os = "windows", test))]
fn interface_metric_item(family: u16) -> Option<&'static str> {
    match family {
        2 => Some("interface_metric_ipv4"),
        23 => Some("interface_metric_ipv6"),
        _ => None,
    }
}

#[cfg(any(target_os = "windows", test))]
struct InterfaceSnapshot {
    family: u16,
    index: u32,
    metric: u32,
    forwarding: bool,
    weak_host_send: bool,
    weak_host_receive: bool,
    router_discovery: i32,
}

#[cfg(any(target_os = "windows", test))]
impl InterfaceSnapshot {
    fn value(&self, id: &str) -> Option<TypedValue> {
        let metric_item = interface_metric_item(self.family)?;
        match id {
            id if id == metric_item => Some(TypedValue::UInt64(u64::from(self.metric))),
            "interface_forwarding" => Some(TypedValue::Boolean(self.forwarding)),
            "interface_weak_host_send" => Some(TypedValue::Boolean(self.weak_host_send)),
            "interface_weak_host_receive" => Some(TypedValue::Boolean(self.weak_host_receive)),
            "interface_router_discovery" => {
                let value = match self.router_discovery {
                    0 => "disabled",
                    1 => "enabled",
                    2 => "dhcp",
                    _ => return None,
                };
                Some(TypedValue::String(value.into()))
            }
            _ => None,
        }
    }

    fn instance(&self, id: &str) -> InstanceId {
        let family = if self.family == 2 { "ipv4" } else { "ipv6" };
        let name = if id.starts_with("interface_metric_") {
            format!("interface_{}", self.index)
        } else {
            format!("interface_{family}_{}", self.index)
        };
        InstanceId::new(name).expect("interface instance id is valid")
    }
}

#[cfg(target_os = "windows")]
mod interface_api {
    use super::{InterfaceSnapshot, interface_metric_item};
    use std::ptr;
    use windows::Win32::{
        Foundation::{ERROR_NOT_FOUND, ERROR_SUCCESS},
        NetworkManagement::IpHelper::{
            FreeMibTable, GetIpInterfaceTable, MIB_IPINTERFACE_ROW, MIB_IPINTERFACE_TABLE,
        },
        Networking::WinSock::AF_UNSPEC,
    };

    struct MibTable(*mut MIB_IPINTERFACE_TABLE);

    impl Drop for MibTable {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    FreeMibTable(self.0.cast());
                }
            }
        }
    }

    pub fn collect_interfaces() -> Result<Vec<InterfaceSnapshot>, String> {
        let mut raw = ptr::null_mut();
        let result = unsafe { GetIpInterfaceTable(AF_UNSPEC, &mut raw) };
        let table = MibTable(raw);
        if result == ERROR_NOT_FOUND {
            return Ok(Vec::new());
        }
        if result != ERROR_SUCCESS {
            return Err(format!("GetIpInterfaceTable failed: {result:?}"));
        }
        if table.0.is_null() {
            return Ok(Vec::new());
        }

        let count = unsafe { (*table.0).NumEntries as usize };
        let first = unsafe { ptr::addr_of!((*table.0).Table).cast::<MIB_IPINTERFACE_ROW>() };
        let mut interfaces = Vec::with_capacity(count);
        for index in 0..count {
            // API所有の可変長テーブル。MibTableが解放するまで読み取れる。
            let row = unsafe { first.add(index).read_unaligned() };
            if interface_metric_item(row.Family.0).is_some() {
                interfaces.push(InterfaceSnapshot {
                    family: row.Family.0,
                    index: row.InterfaceIndex,
                    metric: row.Metric,
                    forwarding: row.ForwardingEnabled,
                    weak_host_send: row.WeakHostSend,
                    weak_host_receive: row.WeakHostReceive,
                    router_discovery: row.RouterDiscoveryBehavior.0,
                });
            }
        }
        Ok(interfaces)
    }
}

#[cfg(any(target_os = "windows", test))]
fn is_address_item(id: &str) -> bool {
    matches!(
        id,
        "ipv4_dhcp_server"
            | "dhcp_server_ipv4"
            | "ipv4_gateway"
            | "ipv6_gateway"
            | "dns_server_address"
            | "gateway_address"
    )
}

#[cfg(any(target_os = "windows", test))]
fn address_values(id: &str, values: &[String]) -> Vec<(usize, TypedValue)> {
    values
        .iter()
        .enumerate()
        .filter_map(|(index, value)| {
            let address = if let Some((ip, scope)) = value.split_once('%') {
                scope.parse::<u32>().ok()?;
                std::net::IpAddr::V6(ip.parse().ok()?)
            } else {
                value.parse::<std::net::IpAddr>().ok()?
            };
            let matches_family = match id {
                "ipv4_address" | "ipv4_gateway" | "ipv4_dhcp_server" | "dhcp_server_ipv4" => {
                    address.is_ipv4()
                }
                "ipv6_address" | "ipv6_gateway" => address.is_ipv6(),
                "dns_server_address" | "gateway_address" => true,
                _ => false,
            };
            matches_family.then(|| (index, TypedValue::IpAddress(address.to_string())))
        })
        .collect()
}

#[cfg(any(target_os = "windows", test))]
fn is_unicast_item(id: &str) -> bool {
    matches!(
        id,
        "ipv4_address"
            | "ipv4_prefix_length"
            | "ipv4_subnet_mask"
            | "ipv6_address"
            | "ipv6_prefix_length"
            | "ipv6_scope_id"
            | "ipv6_dad_state"
            | "ipv6_preferred_lifetime"
            | "ipv6_valid_lifetime"
    )
}

#[cfg(any(target_os = "windows", test))]
struct UnicastSnapshot {
    family: u16,
    index: u32,
    ordinal: usize,
    address: Option<std::net::IpAddr>,
    prefix: u8,
    scope: u32,
    dad: i32,
    preferred: u32,
    valid: u32,
}

#[cfg(any(target_os = "windows", test))]
impl UnicastSnapshot {
    fn supports(&self, id: &str) -> bool {
        (self.family == 2 && id.starts_with("ipv4_"))
            || (self.family == 23 && id.starts_with("ipv6_"))
    }

    fn value(&self, id: &str) -> Option<TypedValue> {
        if !self.supports(id) {
            return None;
        }
        match id {
            "ipv4_address" | "ipv6_address" => self
                .address
                .map(|address| TypedValue::IpAddress(address.to_string())),
            "ipv4_prefix_length" if self.prefix <= 32 => {
                Some(TypedValue::UInt64(u64::from(self.prefix)))
            }
            "ipv4_subnet_mask" if self.prefix <= 32 => {
                let mask = if self.prefix == 0 {
                    0
                } else {
                    u32::MAX << (32 - self.prefix)
                };
                Some(TypedValue::IpAddress(
                    std::net::Ipv4Addr::from(mask).to_string(),
                ))
            }
            "ipv6_prefix_length" if self.prefix <= 128 => {
                Some(TypedValue::UInt64(u64::from(self.prefix)))
            }
            "ipv6_scope_id" => Some(TypedValue::UInt64(u64::from(self.scope))),
            "ipv6_dad_state" => {
                let state = match self.dad {
                    0 => "invalid",
                    1 => "tentative",
                    2 => "duplicate",
                    3 => "deprecated",
                    4 => "preferred",
                    _ => return None,
                };
                Some(TypedValue::String(state.into()))
            }
            "ipv6_preferred_lifetime" => {
                Some(TypedValue::DurationMs(u64::from(self.preferred) * 1000))
            }
            "ipv6_valid_lifetime" => Some(TypedValue::DurationMs(u64::from(self.valid) * 1000)),
            _ => None,
        }
    }

    fn instance(&self) -> InstanceId {
        let family = if self.family == 2 { "ipv4" } else { "ipv6" };
        InstanceId::new(format!(
            "unicast_{family}_if{}_{}",
            self.index, self.ordinal
        ))
        .expect("unicast instance id is valid")
    }
}

#[cfg(target_os = "windows")]
mod unicast_api {
    use super::UnicastSnapshot;
    use std::{
        collections::BTreeMap,
        net::{IpAddr, Ipv4Addr, Ipv6Addr},
        ptr,
    };
    use windows::Win32::{
        Foundation::{ERROR_NOT_FOUND, ERROR_SUCCESS},
        NetworkManagement::IpHelper::{
            FreeMibTable, GetUnicastIpAddressTable, MIB_UNICASTIPADDRESS_ROW,
            MIB_UNICASTIPADDRESS_TABLE,
        },
        Networking::WinSock::AF_UNSPEC,
    };

    struct MibTable(*mut MIB_UNICASTIPADDRESS_TABLE);

    impl Drop for MibTable {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { FreeMibTable(self.0.cast()) };
            }
        }
    }

    pub fn collect(include_ipv4: bool, include_ipv6: bool) -> Result<Vec<UnicastSnapshot>, String> {
        let mut raw = ptr::null_mut();
        let result = unsafe { GetUnicastIpAddressTable(AF_UNSPEC, &mut raw) };
        let table = MibTable(raw);
        if result == ERROR_NOT_FOUND {
            return Ok(Vec::new());
        }
        if result != ERROR_SUCCESS {
            return Err(format!("GetUnicastIpAddressTable failed: {result:?}"));
        }
        if table.0.is_null() {
            return Ok(Vec::new());
        }
        let count = unsafe { (*table.0).NumEntries as usize };
        let first = unsafe { ptr::addr_of!((*table.0).Table).cast::<MIB_UNICASTIPADDRESS_ROW>() };
        let mut ordinals = BTreeMap::<(u16, u32), usize>::new();
        let mut rows = Vec::with_capacity(count);
        for offset in 0..count {
            // APIの表にはアドレスが含まれるが、許可されたファミリーだけ値として保持する。
            let row = unsafe { first.add(offset).read_unaligned() };
            let family = unsafe { row.Address.si_family.0 };
            if !matches!(family, 2 | 23) {
                continue;
            }
            let address = match family {
                2 if include_ipv4 => Some(IpAddr::V4(Ipv4Addr::from(unsafe {
                    row.Address.Ipv4.sin_addr
                }))),
                23 if include_ipv6 => Some(IpAddr::V6(Ipv6Addr::from(unsafe {
                    row.Address.Ipv6.sin6_addr
                }))),
                _ => None,
            };
            let ordinal = ordinals.entry((family, row.InterfaceIndex)).or_default();
            rows.push(UnicastSnapshot {
                family,
                index: row.InterfaceIndex,
                ordinal: *ordinal,
                address,
                prefix: row.OnLinkPrefixLength,
                scope: if family == 23 {
                    unsafe { row.ScopeId.Anonymous.Value }
                } else {
                    0
                },
                dad: row.DadState.0,
                preferred: row.PreferredLifetime,
                valid: row.ValidLifetime,
            });
            *ordinal += 1;
        }
        Ok(rows)
    }
}

#[cfg(any(target_os = "windows", test))]
const STAT_ITEMS: &[&str] = &[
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
];

#[cfg(any(target_os = "windows", test))]
struct InterfaceCounters {
    index: u32,
    in_octets: u64,
    out_octets: u64,
    in_unicast: u64,
    out_unicast: u64,
    in_non_unicast: u64,
    out_non_unicast: u64,
    in_errors: u64,
    out_errors: u64,
    in_discards: u64,
    out_discards: u64,
}

#[cfg(any(target_os = "windows", test))]
impl InterfaceCounters {
    fn value(&self, id: &str) -> Option<TypedValue> {
        let value = match id {
            "network_bytes_received" => self.in_octets,
            "network_bytes_sent" => self.out_octets,
            "network_unicast_received" => self.in_unicast,
            "network_unicast_sent" => self.out_unicast,
            "network_packets_received" => self.in_unicast.checked_add(self.in_non_unicast)?,
            "network_packets_sent" => self.out_unicast.checked_add(self.out_non_unicast)?,
            "network_in_errors" => self.in_errors,
            "network_out_errors" => self.out_errors,
            "network_in_discards" => self.in_discards,
            "network_out_discards" => self.out_discards,
            _ => return None,
        };
        Some(TypedValue::UInt64(value))
    }

    fn instance(&self) -> InstanceId {
        InstanceId::new(format!("interface_{}", self.index))
            .expect("interface instance id is valid")
    }
}

#[cfg(target_os = "windows")]
mod statistics_api {
    use super::InterfaceCounters;
    use std::ptr;
    use windows::Win32::{
        Foundation::{ERROR_NOT_FOUND, ERROR_SUCCESS},
        NetworkManagement::IpHelper::{FreeMibTable, GetIfTable2, MIB_IF_ROW2, MIB_IF_TABLE2},
    };

    struct MibTable(*mut MIB_IF_TABLE2);

    impl Drop for MibTable {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe { FreeMibTable(self.0.cast()) };
            }
        }
    }

    pub fn collect() -> Result<Vec<InterfaceCounters>, String> {
        let mut raw = ptr::null_mut();
        let result = unsafe { GetIfTable2(&mut raw) };
        let table = MibTable(raw);
        if result == ERROR_NOT_FOUND {
            return Ok(Vec::new());
        }
        if result != ERROR_SUCCESS {
            return Err(format!("GetIfTable2 failed: {result:?}"));
        }
        if table.0.is_null() {
            return Ok(Vec::new());
        }
        let count = unsafe { (*table.0).NumEntries as usize };
        let first = unsafe { ptr::addr_of!((*table.0).Table).cast::<MIB_IF_ROW2>() };
        let mut counters = Vec::with_capacity(count);
        for index in 0..count {
            // API所有メモリから統計カウンターとIndexのみ取り出す。
            let row = unsafe { first.add(index).read_unaligned() };
            counters.push(InterfaceCounters {
                index: row.InterfaceIndex,
                in_octets: row.InOctets,
                out_octets: row.OutOctets,
                in_unicast: row.InUcastPkts,
                out_unicast: row.OutUcastPkts,
                in_non_unicast: row.InNUcastPkts,
                out_non_unicast: row.OutNUcastPkts,
                in_errors: row.InErrors,
                out_errors: row.OutErrors,
                in_discards: row.InDiscards,
                out_discards: row.OutDiscards,
            });
        }
        Ok(counters)
    }
}

#[cfg(target_os = "windows")]
mod proxy_api {
    use windows::Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::WinHttp::{
            WINHTTP_ACCESS_TYPE_NAMED_PROXY, WINHTTP_CURRENT_USER_IE_PROXY_CONFIG,
            WINHTTP_PROXY_INFO, WinHttpGetDefaultProxyConfiguration,
            WinHttpGetIEProxyConfigForCurrentUser,
        },
    };

    #[derive(Default)]
    struct Config(WINHTTP_CURRENT_USER_IE_PROXY_CONFIG);

    impl Drop for Config {
        fn drop(&mut self) {
            for value in [
                self.0.lpszProxy,
                self.0.lpszProxyBypass,
                self.0.lpszAutoConfigUrl,
            ] {
                if !value.is_null() {
                    let _ = unsafe { GlobalFree(Some(HGLOBAL(value.0.cast()))) };
                }
            }
        }
    }

    #[derive(Default)]
    struct DefaultConfig(WINHTTP_PROXY_INFO);

    impl Drop for DefaultConfig {
        fn drop(&mut self) {
            for value in [self.0.lpszProxy, self.0.lpszProxyBypass] {
                if !value.is_null() {
                    let _ = unsafe { GlobalFree(Some(HGLOBAL(value.0.cast()))) };
                }
            }
        }
    }

    pub fn winhttp_enabled() -> Result<bool, String> {
        let mut config = DefaultConfig::default();
        unsafe { WinHttpGetDefaultProxyConfiguration(&mut config.0) }
            .map_err(|error| format!("WinHTTP proxy query failed: {:?}", error.code()))?;
        Ok(config.0.dwAccessType == WINHTTP_ACCESS_TYPE_NAMED_PROXY)
    }

    pub fn flags() -> Result<(bool, bool), String> {
        let mut config = Config::default();
        unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config.0) }
            .map_err(|error| format!("Proxy configuration query failed: {:?}", error.code()))?;
        Ok((
            !config.0.lpszProxy.is_null(),
            config.0.fAutoDetect.as_bool(),
        ))
    }
}

#[cfg(any(target_os = "windows", test))]
fn is_proxy_item(id: &str) -> bool {
    matches!(
        id,
        "proxy_winhttp_enabled" | "proxy_user_enabled" | "proxy_auto_detect"
    )
}

#[cfg(any(target_os = "windows", test))]
fn is_adapter_item(id: &str) -> bool {
    !id.starts_with("route_")
        && !id.starts_with("interface_")
        && !is_address_item(id)
        && !is_unicast_item(id)
        && !STAT_ITEMS.contains(&id)
        && !is_proxy_item(id)
}

#[cfg(any(target_os = "windows", test))]
fn is_default_route(destination: std::net::IpAddr, prefix_length: u8) -> bool {
    prefix_length == 0 && destination.is_unspecified()
}

#[cfg(any(target_os = "windows", test))]
fn dhcp_lease_value(enabled: Option<bool>, value: Option<&str>) -> Option<TypedValue> {
    if enabled != Some(true) {
        return None;
    }
    value
        .and_then(crate::wmi::WmiHardwareProvider::parse_dmtf_datetime)
        .map(TypedValue::DateTime)
}

impl NetworkWmiProvider {
    fn now() -> String {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let days = (seconds / 86_400) as i64;
        let day_seconds = seconds % 86_400;
        let z = days + 719_468;
        let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
        let doe = z - era * 146_097;
        let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
        let mut year = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let day = doy - (153 * mp + 2) / 5 + 1;
        let month = mp + if mp < 10 { 3 } else { -9 };
        year += i64::from(month <= 2);
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            day_seconds / 3600,
            (day_seconds % 3600) / 60,
            day_seconds % 60
        )
    }
    fn status_code(code: u16) -> &'static str {
        match code {
            0 => "disconnected",
            1 => "connecting",
            2 => "connected",
            3 => "disconnecting",
            4 => "hardware_not_present",
            5 => "hardware_disabled",
            6 => "hardware_malfunction",
            7 => "media_disconnected",
            8 => "authenticating",
            9 => "authentication_succeeded",
            10 => "authentication_failed",
            11 => "invalid_address",
            12 => "credentials_required",
            _ => "unknown",
        }
    }
    fn make_item(
        id: &str,
        instance: Option<InstanceId>,
        value: Option<TypedValue>,
        error: Option<&str>,
        provider: &ProviderId,
        at: &str,
    ) -> CollectedItem {
        let (status, detail) = match (&value, error) {
            (Some(_), _) => (CollectionStatus::Success, None),
            (None, Some(message)) => (CollectionStatus::Error, Some(message.to_string())),
            (None, None) => (CollectionStatus::NotPresent, None),
        };
        let error = detail.map(|detail| CollectionErrorInfo {
            code: "NETWORK_WMI_QUERY_FAILED".into(),
            domain: ErrorDomain::Wmi,
            message_key: "collection.wmi_query_failed".into(),
            detail: Some(detail),
            retryable: true,
        });
        CollectedItem {
            category_id: CategoryId::new("network").unwrap(),
            item_id: ItemId::new(id).unwrap(),
            instance_id: instance,
            value,
            status,
            source: provider.clone(),
            collected_at: at.into(),
            duration_ms: None,
            error,
        }
    }

    #[cfg(target_os = "windows")]
    fn collect_windows(
        &self,
        request: &ProviderRequest,
    ) -> Result<ProviderResponse, ProviderError> {
        let at = Self::now();
        let provider = self.id();
        let mut items = Vec::new();
        if request
            .item_ids
            .iter()
            .any(|item| is_proxy_item(item.as_str()))
        {
            for requested in request
                .item_ids
                .iter()
                .filter(|item| is_proxy_item(item.as_str()))
            {
                let id = requested.as_str();
                let flags = if id == "proxy_winhttp_enabled" {
                    proxy_api::winhttp_enabled()
                } else {
                    proxy_api::flags().map(|(manual, auto)| {
                        if id == "proxy_user_enabled" {
                            manual
                        } else {
                            auto
                        }
                    })
                };
                let value = flags.as_ref().ok().copied().map(TypedValue::Boolean);
                let mut item = Self::make_item(
                    id,
                    None,
                    value,
                    flags.as_ref().err().map(String::as_str),
                    &provider,
                    &at,
                );
                if let Some(error) = item.error.as_mut() {
                    error.code = "NETWORK_PROXY_QUERY_FAILED".into();
                    error.domain = ErrorDomain::Win32;
                    error.message_key = "collection.proxy_query_failed".into();
                }
                items.push(item);
            }
        }
        let adapter_requested = request
            .item_ids
            .iter()
            .any(|item| is_adapter_item(item.as_str()));
        let (adapters, configs, adapter_error, config_error) = if adapter_requested {
            match wmi::WMIConnection::new() {
                Ok(connection) => {
                    let (adapters, adapter_error) = match windows_impl::adapters(&connection) {
                        Ok(rows) => (rows, None),
                        Err(error) => (Vec::new(), Some(error)),
                    };
                    let (configs, config_error) = match windows_impl::configurations(&connection) {
                        Ok(rows) => (rows, None),
                        Err(error) => (Vec::new(), Some(error)),
                    };
                    (adapters, configs, adapter_error, config_error)
                }
                Err(error) => (
                    Vec::new(),
                    Vec::new(),
                    Some(error.to_string()),
                    Some(error.to_string()),
                ),
            }
        } else {
            (Vec::new(), Vec::new(), None, None)
        };
        let config_by_index: std::collections::BTreeMap<u32, _> = configs
            .into_iter()
            .filter_map(|row| row.index.map(|i| (i, row)))
            .collect();
        for requested in request
            .item_ids
            .iter()
            .filter(|item| is_adapter_item(item.as_str()))
        {
            let id = requested.as_str();
            if matches!(
                id,
                "dns_suffix" | "dns_search_list" | "dns_registration_enabled"
            ) {
                if config_by_index.is_empty() {
                    items.push(Self::make_item(
                        id,
                        None,
                        None,
                        config_error.as_deref(),
                        &provider,
                        &at,
                    ));
                }
                for (index, config) in &config_by_index {
                    if id == "dns_search_list" {
                        let mut found = false;
                        for (ordinal, suffix) in config
                            .dns_search_order
                            .as_deref()
                            .unwrap_or_default()
                            .iter()
                            .enumerate()
                        {
                            if suffix.trim().is_empty() {
                                continue;
                            }
                            found = true;
                            items.push(Self::make_item(
                                id,
                                Some(
                                    InstanceId::new(format!("adapter_{index}_dns_{ordinal}"))
                                        .unwrap(),
                                ),
                                Some(TypedValue::String(suffix.clone())),
                                None,
                                &provider,
                                &at,
                            ));
                        }
                        if found {
                            continue;
                        }
                    }
                    let value = match id {
                        "dns_suffix" => config
                            .dns_domain
                            .clone()
                            .filter(|v| !v.is_empty())
                            .map(TypedValue::String),
                        "dns_registration_enabled" => {
                            config.dns_registration_enabled.map(TypedValue::Boolean)
                        }
                        _ => None,
                    };
                    items.push(Self::make_item(
                        id,
                        Some(InstanceId::new(format!("adapter_{index}")).unwrap()),
                        value,
                        None,
                        &provider,
                        &at,
                    ));
                }
                continue;
            }
            if !adapters.iter().any(|adapter| adapter.index.is_some()) {
                items.push(Self::make_item(
                    id,
                    None,
                    None,
                    adapter_error.as_deref(),
                    &provider,
                    &at,
                ));
                continue;
            }
            let detail = if matches!(
                id,
                "network_adapter_mtu"
                    | "ipv4_dhcp_enabled"
                    | "dhcp_enabled"
                    | "ipv4_dhcp_lease_start"
                    | "ipv4_dhcp_lease_end"
                    | "dhcp_lease_obtained"
                    | "dhcp_lease_expires"
            ) {
                config_error.as_deref()
            } else {
                None
            };
            for adapter in &adapters {
                let Some(index) = adapter.index else {
                    continue;
                };
                let config = config_by_index.get(&index);
                let value = match id {
                    "network_adapter_name" => adapter.name.clone().map(TypedValue::String),
                    "network_adapter_description" => {
                        adapter.description.clone().map(TypedValue::String)
                    }
                    "network_adapter_index" => adapter
                        .interface_index
                        .map(|value| TypedValue::UInt64(u64::from(value))),
                    "network_adapter_type" => adapter.adapter_type.clone().map(TypedValue::String),
                    "network_adapter_status" | "network_adapter_oper_status" => adapter
                        .net_connection_status
                        .map(|v| TypedValue::String(Self::status_code(v).into())),
                    "network_adapter_speed" => adapter.speed.map(TypedValue::UInt64),
                    "network_adapter_mtu" => config
                        .and_then(|v| v.mtu)
                        .map(|v| TypedValue::UInt64(u64::from(v))),
                    "network_adapter_admin_status" => adapter
                        .net_enabled
                        .map(|v| TypedValue::String(if v { "enabled" } else { "disabled" }.into())),
                    "network_adapter_virtual" => {
                        adapter.physical_adapter.map(|v| TypedValue::Boolean(!v))
                    }
                    "ipv4_dhcp_enabled" | "dhcp_enabled" => {
                        config.and_then(|v| v.dhcp_enabled).map(TypedValue::Boolean)
                    }
                    "ipv4_dhcp_lease_start" | "dhcp_lease_obtained" => config.and_then(|v| {
                        dhcp_lease_value(v.dhcp_enabled, v.dhcp_lease_obtained.as_deref())
                    }),
                    "ipv4_dhcp_lease_end" | "dhcp_lease_expires" => config.and_then(|v| {
                        dhcp_lease_value(v.dhcp_enabled, v.dhcp_lease_expires.as_deref())
                    }),
                    _ => return Err(ProviderError::Unsupported),
                };
                items.push(Self::make_item(
                    id,
                    Some(InstanceId::new(format!("adapter_{index}")).unwrap()),
                    value,
                    detail,
                    &provider,
                    &at,
                ));
            }
        }

        if request
            .item_ids
            .iter()
            .any(|item| is_address_item(item.as_str()))
        {
            let rows = wmi::WMIConnection::new()
                .map_err(|_| "WMI接続に失敗しました".to_string())
                .and_then(|connection| windows_impl::addresses(&connection));
            for requested in request
                .item_ids
                .iter()
                .filter(|item| is_address_item(item.as_str()))
            {
                let id = requested.as_str();
                let mut found = false;
                if let Ok(rows) = &rows {
                    for row in rows {
                        let Some(index) = row.index else {
                            continue;
                        };
                        let (kind, values): (&str, &[String]) = match id {
                            "ipv4_gateway" | "ipv6_gateway" | "gateway_address" => (
                                "gateway",
                                row.default_gateway.as_deref().unwrap_or_default(),
                            ),
                            "ipv4_dhcp_server" | "dhcp_server_ipv4" => {
                                if row.dhcp_enabled != Some(true) {
                                    continue;
                                }
                                ("dhcp", row.dhcp_server.as_slice())
                            }
                            _ => ("dns", row.dns_servers.as_deref().unwrap_or_default()),
                        };
                        for (ordinal, value) in address_values(id, values) {
                            found = true;
                            items.push(Self::make_item(
                                id,
                                Some(
                                    InstanceId::new(format!("adapter_{index}_{kind}_{ordinal}"))
                                        .unwrap(),
                                ),
                                Some(value),
                                None,
                                &provider,
                                &at,
                            ));
                        }
                    }
                }
                if !found {
                    items.push(Self::make_item(
                        id,
                        None,
                        None,
                        rows.as_ref().err().map(String::as_str),
                        &provider,
                        &at,
                    ));
                }
            }
        }

        if request
            .item_ids
            .iter()
            .any(|item| is_unicast_item(item.as_str()))
        {
            let wants = |id: &str| request.item_ids.iter().any(|item| item.as_str() == id);
            let (rows, query_error) =
                match unicast_api::collect(wants("ipv4_address"), wants("ipv6_address")) {
                    Ok(rows) => (rows, None),
                    Err(error) => (Vec::new(), Some(error)),
                };
            for requested in request
                .item_ids
                .iter()
                .filter(|item| is_unicast_item(item.as_str()))
            {
                let id = requested.as_str();
                let mut found = false;
                for row in rows.iter().filter(|row| row.supports(id)) {
                    found = true;
                    items.push(Self::make_item(
                        id,
                        Some(row.instance()),
                        row.value(id),
                        None,
                        &provider,
                        &at,
                    ));
                }
                if !found {
                    let mut item =
                        Self::make_item(id, None, None, query_error.as_deref(), &provider, &at);
                    if let Some(error) = item.error.as_mut() {
                        error.code = "NETWORK_UNICAST_QUERY_FAILED".into();
                        error.domain = ErrorDomain::Win32;
                        error.message_key = "collection.unicast_query_failed".into();
                    }
                    items.push(item);
                }
            }
        }

        let interface_requested = request
            .item_ids
            .iter()
            .any(|item| item.as_str().starts_with("interface_"));
        if interface_requested {
            let (interfaces, interface_error) = match interface_api::collect_interfaces() {
                Ok(rows) => (rows, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            for requested in request
                .item_ids
                .iter()
                .filter(|item| item.as_str().starts_with("interface_"))
            {
                let id = requested.as_str();
                let mut found = false;
                for interface in &interfaces {
                    if id.starts_with("interface_metric_")
                        && interface_metric_item(interface.family) != Some(id)
                    {
                        continue;
                    }
                    found = true;
                    items.push(Self::make_item(
                        id,
                        Some(interface.instance(id)),
                        interface.value(id),
                        None,
                        &provider,
                        &at,
                    ));
                }
                if !found {
                    let mut item =
                        Self::make_item(id, None, None, interface_error.as_deref(), &provider, &at);
                    if let Some(error) = item.error.as_mut() {
                        error.code = "NETWORK_INTERFACE_QUERY_FAILED".into();
                        error.domain = ErrorDomain::Win32;
                        error.message_key = "collection.interface_query_failed".into();
                    }
                    items.push(item);
                }
            }
        }

        if request
            .item_ids
            .iter()
            .any(|item| STAT_ITEMS.contains(&item.as_str()))
        {
            let (counters, query_error) = match statistics_api::collect() {
                Ok(rows) => (rows, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            for requested in request
                .item_ids
                .iter()
                .filter(|item| STAT_ITEMS.contains(&item.as_str()))
            {
                let id = requested.as_str();
                if counters.is_empty() {
                    let mut item =
                        Self::make_item(id, None, None, query_error.as_deref(), &provider, &at);
                    if let Some(error) = item.error.as_mut() {
                        error.code = "NETWORK_STATISTICS_QUERY_FAILED".into();
                        error.domain = ErrorDomain::Win32;
                        error.message_key = "collection.statistics_query_failed".into();
                    }
                    items.push(item);
                }
                for counter in &counters {
                    items.push(Self::make_item(
                        id,
                        Some(counter.instance()),
                        counter.value(id),
                        None,
                        &provider,
                        &at,
                    ));
                }
            }
        }

        let route_requested = request
            .item_ids
            .iter()
            .any(|item| item.as_str().starts_with("route_"));
        if route_requested {
            let (routes, route_error) = match route_api::collect_routes() {
                Ok(rows) => (rows, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            if routes.is_empty() {
                for requested in request
                    .item_ids
                    .iter()
                    .filter(|item| item.as_str().starts_with("route_"))
                {
                    let mut item = Self::make_item(
                        requested.as_str(),
                        None,
                        None,
                        route_error.as_deref(),
                        &provider,
                        &at,
                    );
                    if let Some(error) = item.error.as_mut() {
                        error.code = "NETWORK_ROUTE_QUERY_FAILED".into();
                        error.domain = ErrorDomain::Win32;
                        error.message_key = "collection.route_query_failed".into();
                    }
                    items.push(item);
                }
            }
            let mut ordinals = std::collections::BTreeMap::<(String, u32), usize>::new();
            for route in &routes {
                let key = (route.family.to_string(), route.interface_index);
                let ordinal = ordinals.entry(key).or_default();
                let instance = InstanceId::new(format!(
                    "route_{}_if{}_{}",
                    route.family, route.interface_index, *ordinal
                ))
                .expect("route instance id is valid");
                *ordinal += 1;
                let default_route = is_default_route(route.destination, route.prefix_length);
                for requested in request
                    .item_ids
                    .iter()
                    .filter(|item| item.as_str().starts_with("route_"))
                {
                    let id = requested.as_str();
                    let value = match id {
                        "route_family" => Some(TypedValue::String(route.family.into())),
                        "route_destination" => {
                            Some(TypedValue::IpAddress(route.destination.to_string()))
                        }
                        "route_prefix_length" => {
                            Some(TypedValue::UInt64(u64::from(route.prefix_length)))
                        }
                        "route_next_hop" => Some(TypedValue::IpAddress(route.next_hop.to_string())),
                        "route_interface_index" => {
                            Some(TypedValue::UInt64(u64::from(route.interface_index)))
                        }
                        "route_metric" => Some(TypedValue::UInt64(u64::from(route.metric))),
                        "route_protocol" => Some(TypedValue::String(route.protocol.clone())),
                        "route_origin" => Some(TypedValue::String(route.origin.clone())),
                        "route_age" => {
                            Some(TypedValue::DurationMs(u64::from(route.age_seconds) * 1000))
                        }
                        "route_valid_lifetime" => Some(TypedValue::DurationMs(
                            u64::from(route.valid_lifetime_seconds) * 1000,
                        )),
                        "route_preferred_lifetime" => Some(TypedValue::DurationMs(
                            u64::from(route.preferred_lifetime_seconds) * 1000,
                        )),
                        "route_is_default" => Some(TypedValue::Boolean(default_route)),
                        _ => return Err(ProviderError::Unsupported),
                    };
                    items.push(Self::make_item(
                        id,
                        Some(instance.clone()),
                        value,
                        None,
                        &provider,
                        &at,
                    ));
                }
            }
        }
        Ok(ProviderResponse { items })
    }
}

impl Provider for NetworkWmiProvider {
    fn id(&self) -> ProviderId {
        ProviderId::new("network_windows").expect("static provider id")
    }
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_items: ITEMS.iter().map(|id| ItemId::new(*id).unwrap()).collect(),
            requires_elevation: false,
            requires_service: None,
        }
    }
    fn collect(
        &self,
        request: &ProviderRequest,
        _context: &ProviderContext,
    ) -> Result<ProviderResponse, ProviderError> {
        if request
            .item_ids
            .iter()
            .any(|id| !ITEMS.contains(&id.as_str()))
        {
            return Err(ProviderError::Unsupported);
        }
        if request.item_ids.is_empty() {
            return Ok(ProviderResponse::default());
        }
        #[cfg(target_os = "windows")]
        {
            self.collect_windows(request)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let at = Self::now();
            let provider = self.id();
            let items = request
                .item_ids
                .iter()
                .map(|id| {
                    Self::make_item(
                        id.as_str(),
                        None,
                        None,
                        Some("Windows専用Providerです"),
                        &provider,
                        &at,
                    )
                })
                .collect();
            Ok(ProviderResponse { items })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicast_values_validate_prefix_and_keep_addresses_optional() {
        let mut row = UnicastSnapshot {
            family: 2,
            index: 7,
            ordinal: 0,
            address: None,
            prefix: 24,
            scope: 0,
            dad: 4,
            preferred: 60,
            valid: u32::MAX,
        };
        assert_eq!(row.value("ipv4_address"), None);
        assert_eq!(
            row.value("ipv4_prefix_length"),
            Some(TypedValue::UInt64(24))
        );
        assert_eq!(
            row.value("ipv4_subnet_mask"),
            Some(TypedValue::IpAddress("255.255.255.0".into()))
        );
        row.prefix = 0;
        assert_eq!(
            row.value("ipv4_subnet_mask"),
            Some(TypedValue::IpAddress("0.0.0.0".into()))
        );
        row.prefix = 33;
        assert_eq!(row.value("ipv4_prefix_length"), None);
        assert_eq!(row.value("ipv4_subnet_mask"), None);
        let ipv4 = row.instance();
        row.family = 23;
        row.prefix = 64;
        row.scope = 7;
        assert_ne!(ipv4, row.instance());
        assert_eq!(row.value("ipv6_address"), None);
        assert_eq!(
            row.value("ipv6_prefix_length"),
            Some(TypedValue::UInt64(64))
        );
        assert_eq!(row.value("ipv6_scope_id"), Some(TypedValue::UInt64(7)));
        assert_eq!(
            row.value("ipv6_dad_state"),
            Some(TypedValue::String("preferred".into()))
        );
        assert_eq!(
            row.value("ipv6_valid_lifetime"),
            Some(TypedValue::DurationMs(4_294_967_295_000))
        );
        row.prefix = 255;
        row.dad = 99;
        assert_eq!(row.value("ipv6_prefix_length"), None);
        assert_eq!(row.value("ipv6_dad_state"), None);
        assert!(!is_adapter_item("ipv6_prefix_length"));
    }

    #[test]
    fn identifies_ipv4_and_ipv6_default_routes() {
        assert!(is_default_route("0.0.0.0".parse().unwrap(), 0));
        assert!(is_default_route("::".parse().unwrap(), 0));
        assert!(!is_default_route("192.168.0.0".parse().unwrap(), 24));
        assert!(!is_default_route("::".parse().unwrap(), 64));
    }

    #[test]
    fn interface_metrics_are_separate_from_adapter_and_route_queries() {
        assert_eq!(interface_metric_item(2), Some("interface_metric_ipv4"));
        assert_eq!(interface_metric_item(23), Some("interface_metric_ipv6"));
        assert_eq!(interface_metric_item(0), None);
        assert!(!is_adapter_item("interface_metric_ipv4"));
        assert!(!is_adapter_item("interface_metric_ipv6"));
        assert!(!is_adapter_item("route_metric"));
        assert!(is_adapter_item("network_adapter_name"));
    }

    #[test]
    fn interface_details_preserve_family_and_unknown_router_state() {
        let mut row = InterfaceSnapshot {
            family: 2,
            index: 7,
            metric: 25,
            forwarding: false,
            weak_host_send: true,
            weak_host_receive: false,
            router_discovery: 2,
        };
        assert_eq!(
            row.value("interface_metric_ipv4"),
            Some(TypedValue::UInt64(25))
        );
        assert_eq!(row.value("interface_metric_ipv6"), None);
        assert_eq!(
            row.value("interface_forwarding"),
            Some(TypedValue::Boolean(false))
        );
        assert_eq!(
            row.value("interface_weak_host_send"),
            Some(TypedValue::Boolean(true))
        );
        assert_eq!(
            row.value("interface_weak_host_receive"),
            Some(TypedValue::Boolean(false))
        );
        assert_eq!(
            row.value("interface_router_discovery"),
            Some(TypedValue::String("dhcp".into()))
        );
        let ipv4 = row.instance("interface_forwarding");
        row.family = 23;
        assert_ne!(ipv4, row.instance("interface_forwarding"));
        row.router_discovery = -1;
        assert_eq!(row.value("interface_router_discovery"), None);
        assert!(!is_adapter_item("interface_forwarding"));
    }

    #[test]
    fn interface_counters_are_cumulative_and_checked() {
        let mut row = InterfaceCounters {
            index: 7,
            in_octets: 100,
            out_octets: 200,
            in_unicast: 5,
            out_unicast: 6,
            in_non_unicast: 2,
            out_non_unicast: 3,
            in_errors: 1,
            out_errors: 0,
            in_discards: 2,
            out_discards: 0,
        };
        for (id, expected) in STAT_ITEMS.iter().zip([100, 200, 5, 6, 7, 9, 1, 0, 2, 0]) {
            assert_eq!(row.value(id), Some(TypedValue::UInt64(expected)));
            assert!(!is_adapter_item(id));
        }
        assert_eq!(row.instance().as_str(), "interface_7");
        row.in_unicast = u64::MAX;
        assert_eq!(row.value("network_packets_received"), None);
        assert_eq!(
            row.value("network_packets_sent"),
            Some(TypedValue::UInt64(9))
        );
    }

    #[test]
    fn address_values_filter_family_and_keep_original_ordinals() {
        let addresses = [
            "192.0.2.1".into(),
            "invalid".into(),
            "fe80::1%12".into(),
            "192.0.2.2%12".into(),
        ];
        assert_eq!(
            address_values("ipv4_address", &addresses),
            vec![(0, TypedValue::IpAddress("192.0.2.1".into()))]
        );
        assert_eq!(
            address_values("ipv6_address", &addresses),
            vec![(2, TypedValue::IpAddress("fe80::1".into()))]
        );
        assert_eq!(address_values("dns_server_address", &addresses).len(), 2);
        assert!(!is_adapter_item("ipv4_address"));
        assert!(!is_adapter_item("dns_server_address"));
    }

    #[test]
    fn dhcp_lease_requires_enabled_dhcp_and_valid_timestamp() {
        let date = "20261225100000.000000+540";
        assert_eq!(
            dhcp_lease_value(Some(true), Some(date)),
            Some(TypedValue::DateTime("2026-12-25T01:00:00Z".into()))
        );
        assert_eq!(dhcp_lease_value(Some(false), Some(date)), None);
        assert_eq!(dhcp_lease_value(None, Some(date)), None);
        assert_eq!(dhcp_lease_value(Some(true), None), None);
        assert_eq!(dhcp_lease_value(Some(true), Some("invalid")), None);
    }

    #[test]
    fn connection_status_mapping_is_stable() {
        assert_eq!(NetworkWmiProvider::status_code(2), "connected");
        assert_eq!(NetworkWmiProvider::status_code(7), "media_disconnected");
        assert_eq!(NetworkWmiProvider::status_code(999), "unknown");
    }
}
