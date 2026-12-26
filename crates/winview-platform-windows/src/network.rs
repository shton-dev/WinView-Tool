//! NetworkカテゴリのWMI・IP Helper・WinHTTP Provider。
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
    "vpn_connection_state",
    "vpn_profile_name",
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
    "gateway_family",
    "gateway_address",
    "gateway_interface_name",
    "gateway_interface_index",
    "gateway_is_default",
    "gateway_metric",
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
    pub fn adapters(con: &WMIConnection) -> Result<Vec<AdapterRecord>, String> {
        con.raw_query::<AdapterRecord>("SELECT Index, InterfaceIndex, Name, Description, AdapterType, NetConnectionStatus, Speed, PhysicalAdapter, NetEnabled FROM Win32_NetworkAdapter").map_err(|e| e.to_string())
    }
}

#[cfg(target_os = "windows")]
mod configuration;
#[cfg(target_os = "windows")]
mod proxy;
#[cfg(target_os = "windows")]
mod statistics;
#[cfg(target_os = "windows")]
mod vpn;

#[derive(Debug, Clone)]
struct RouteSnapshot {
    family: &'static str,
    destination: Option<std::net::IpAddr>,
    is_default: bool,
    has_gateway: bool,
    prefix_length: u8,
    next_hop: Option<std::net::IpAddr>,
    interface_index: u32,
    interface_luid: u64,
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

    pub fn collect_routes(
        include_destination: bool,
        include_next_hop: bool,
    ) -> Result<Vec<RouteSnapshot>, String> {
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
            let next_hop = unsafe { sockaddr_to_ip(&row.NextHop) };
            let has_gateway = next_hop.is_some_and(|ip| !ip.is_unspecified());
            let family = if destination.is_ipv4() {
                "ipv4"
            } else {
                "ipv6"
            };
            routes.push(RouteSnapshot {
                family,
                // 宛先はデフォルト経路の判定に使用し、許可時のみ保持する。
                is_default: super::is_default_route(
                    destination,
                    row.DestinationPrefix.PrefixLength,
                ),
                destination: include_destination.then_some(destination),
                prefix_length: row.DestinationPrefix.PrefixLength,
                next_hop: if include_next_hop { next_hop } else { None },
                has_gateway,
                interface_index: row.InterfaceIndex,
                interface_luid: unsafe { row.InterfaceLuid.Value },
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

#[cfg(target_os = "windows")]
mod interface_api {
    use super::{TypedValue, interface_metric_item};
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

    pub fn value(row: &MIB_IPINTERFACE_ROW, id: &str) -> Option<(String, TypedValue)> {
        let metric_id = interface_metric_item(row.Family.0)?;
        let index = row.InterfaceIndex;
        if id == metric_id {
            return Some((
                format!("interface_{index}"),
                TypedValue::UInt64(u64::from(row.Metric)),
            ));
        }
        let value = match id {
            "interface_forwarding" => TypedValue::Boolean(row.ForwardingEnabled),
            "interface_weak_host_send" => TypedValue::Boolean(row.WeakHostSend),
            "interface_weak_host_receive" => TypedValue::Boolean(row.WeakHostReceive),
            "interface_router_discovery" => {
                TypedValue::String(match row.RouterDiscoveryBehavior.0 {
                    0 => "disabled".into(),
                    1 => "enabled".into(),
                    2 => "dhcp".into(),
                    other => format!("unknown ({other})"),
                })
            }
            _ => return None,
        };
        let family = if row.Family.0 == 2 { "ipv4" } else { "ipv6" };
        Some((format!("interface_{index}_{family}"), value))
    }

    pub fn ipv6_enabled() -> Result<Vec<(String, TypedValue)>, String> {
        use windows::Win32::{
            Foundation::{ERROR_BUFFER_OVERFLOW, ERROR_NO_DATA},
            NetworkManagement::IpHelper::{
                GAA_FLAG_INCLUDE_ALL_INTERFACES, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
                GAA_FLAG_SKIP_MULTICAST, GAA_FLAG_SKIP_UNICAST, GetAdaptersAddresses,
                IP_ADAPTER_ADDRESSES_LH,
            },
        };

        // IPアドレスのリストを要求せず、有効状態のフラグだけを使用する。
        let flags = GAA_FLAG_INCLUDE_ALL_INTERFACES
            | GAA_FLAG_SKIP_UNICAST
            | GAA_FLAG_SKIP_ANYCAST
            | GAA_FLAG_SKIP_MULTICAST
            | GAA_FLAG_SKIP_DNS_SERVER;
        let mut bytes = 15_000_u32;
        for _ in 0..3 {
            if bytes > 16 * 1024 * 1024 {
                return Err("GetAdaptersAddresses buffer too large".into());
            }
            let size = std::mem::size_of::<IP_ADAPTER_ADDRESSES_LH>();
            let count = (bytes as usize).div_ceil(size);
            let mut buffer = vec![IP_ADAPTER_ADDRESSES_LH::default(); count.max(1)];
            let status = unsafe {
                GetAdaptersAddresses(0, flags, None, Some(buffer.as_mut_ptr()), &mut bytes)
            };
            if status == ERROR_BUFFER_OVERFLOW.0 {
                continue;
            }
            if status == ERROR_NO_DATA.0 {
                return Ok(Vec::new());
            }
            if status != ERROR_SUCCESS.0 {
                return Err(format!("GetAdaptersAddresses failed: {status}"));
            }
            let mut result = Vec::new();
            let mut current = buffer.as_ptr();
            let start = current as usize;
            let end = start + buffer.len() * size;
            let mut seen = std::collections::BTreeSet::new();
            while !current.is_null() {
                let address = current as usize;
                if address < start
                    || address.checked_add(size).is_none_or(|last| last > end)
                    || !address.is_multiple_of(std::mem::align_of::<IP_ADAPTER_ADDRESSES_LH>())
                    || !seen.insert(address)
                {
                    return Err("Invalid GetAdaptersAddresses list".into());
                }
                let row = unsafe { &*current };
                let index = unsafe { row.Anonymous1.Anonymous.IfIndex };
                let index = if index == 0 { row.Ipv6IfIndex } else { index };
                let instance = if index == 0 {
                    format!("interface_luid_{:016X}", unsafe { row.Luid.Value })
                } else {
                    format!("interface_{index}")
                };
                let enabled = unsafe { row.Anonymous2.Flags } & 0x0100 != 0;
                result.push((instance, TypedValue::Boolean(enabled)));
                current = row.Next;
            }
            return Ok(result);
        }
        Err("GetAdaptersAddresses buffer changed repeatedly".into())
    }

    pub fn alias(index: u32) -> Option<String> {
        use windows::Win32::NetworkManagement::IpHelper::{GetIfEntry2, MIB_IF_ROW2};

        let mut row = MIB_IF_ROW2 {
            InterfaceIndex: index,
            ..Default::default()
        };
        if unsafe { GetIfEntry2(&mut row) } != ERROR_SUCCESS {
            return None;
        }
        let len = row.Alias.iter().position(|&unit| unit == 0)?;
        let name = String::from_utf16(&row.Alias[..len]).ok()?;
        (!name.is_empty()).then_some(name)
    }

    pub fn collect_interfaces() -> Result<Vec<MIB_IPINTERFACE_ROW>, String> {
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
        // API所有の可変長テーブル。解放前に行をコピーする。
        Ok(unsafe { std::slice::from_raw_parts(first, count) }.to_vec())
    }
}

#[cfg(any(target_os = "windows", test))]
fn is_adapter_item(id: &str) -> bool {
    id.starts_with("network_adapter_")
        && !matches!(
            id,
            "network_adapter_mtu" | "network_adapter_guid" | "network_adapter_mac"
        )
}

#[cfg(any(target_os = "windows", test))]
fn is_default_route(destination: std::net::IpAddr, prefix_length: u8) -> bool {
    prefix_length == 0 && destination.is_unspecified()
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
    fn ipv4_mask_prefix(mask: &str) -> Option<u64> {
        let address: std::net::Ipv4Addr = mask.parse().ok()?;
        let bits = u32::from_be_bytes(address.octets());
        let prefix = bits.leading_ones();
        let expected = if prefix == 0 {
            0
        } else {
            u32::MAX << (32 - prefix)
        };
        (bits == expected).then_some(u64::from(prefix))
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
    fn append_adapters(
        items: &mut Vec<CollectedItem>,
        ids: &[&str],
        result: Result<Vec<windows_impl::AdapterRecord>, String>,
        provider: &ProviderId,
        at: &str,
    ) {
        let adapters = result.as_deref().unwrap_or_default();
        for &id in ids {
            if !adapters.iter().any(|adapter| adapter.index.is_some()) {
                items.push(Self::make_item(
                    id,
                    None,
                    None,
                    result.as_ref().err().map(String::as_str),
                    provider,
                    at,
                ));
                continue;
            }
            for adapter in adapters {
                let Some(index) = adapter.index else {
                    continue;
                };
                let value = match id {
                    "network_adapter_name" => adapter.name.clone().map(TypedValue::String),
                    "network_adapter_description" => {
                        adapter.description.clone().map(TypedValue::String)
                    }
                    "network_adapter_index" => adapter
                        .interface_index
                        .map(|value| TypedValue::UInt64(u64::from(value))),
                    "network_adapter_luid" => adapter.interface_index.and_then(|index| {
                        use windows::Win32::{
                            Foundation::ERROR_SUCCESS,
                            NetworkManagement::IpHelper::ConvertInterfaceIndexToLuid,
                        };
                        let mut luid = Default::default();
                        let status = unsafe { ConvertInterfaceIndexToLuid(index, &mut luid) };
                        (status == ERROR_SUCCESS)
                            .then(|| TypedValue::String(format!("{:016X}", unsafe { luid.Value })))
                    }),
                    "network_adapter_type" => adapter.adapter_type.clone().map(TypedValue::String),
                    "network_adapter_status" | "network_adapter_oper_status" => adapter
                        .net_connection_status
                        .map(|v| TypedValue::String(Self::status_code(v).into())),
                    "network_adapter_speed" => adapter.speed.map(TypedValue::UInt64),
                    "network_adapter_admin_status" => adapter
                        .net_enabled
                        .map(|v| TypedValue::String(if v { "enabled" } else { "disabled" }.into())),
                    "network_adapter_virtual" => {
                        adapter.physical_adapter.map(|v| TypedValue::Boolean(!v))
                    }
                    _ => unreachable!("adapter fields are selected by is_adapter_item"),
                };
                items.push(Self::make_item(
                    id,
                    Some(InstanceId::new(format!("adapter_{index}")).unwrap()),
                    value,
                    None,
                    provider,
                    at,
                ));
            }
        }
    }

    #[cfg(target_os = "windows")]
    fn collect_adapter_identifiers(
        items: &mut Vec<CollectedItem>,
        request: &ProviderRequest,
        provider: &ProviderId,
        at: &str,
    ) {
        use wmi::{Variant, WMIConnection};

        for (id, column) in [
            ("network_adapter_guid", "GUID"),
            ("network_adapter_mac", "MACAddress"),
        ] {
            if !request.item_ids.iter().any(|item| item.as_str() == id) {
                continue;
            }
            let result = (|| -> Result<Vec<CollectedItem>, String> {
                let con =
                    WMIConnection::new().map_err(|_| "NIC識別情報に接続できません".to_string())?;
                let rows = con
                    .exec_query(format!("SELECT Index, {column} FROM Win32_NetworkAdapter"))
                    .map_err(|_| "NIC識別情報を取得できません".to_string())?;
                let mut result = Vec::new();
                for row in rows {
                    let row = row.map_err(|_| "NICを列挙できません".to_string())?;
                    let index = row
                        .get_property("Index")
                        .and_then(u32::try_from)
                        .map_err(|_| "NICのIndexを取得できません".to_string())?;
                    let instance = InstanceId::new(format!("adapter_{index}")).unwrap();
                    let (value, error) = match row.get_property(column) {
                        Ok(Variant::Null | Variant::Empty) => (None, None),
                        Ok(Variant::String(s)) if s.trim().is_empty() => (None, None),
                        Ok(Variant::String(s)) if id == "network_adapter_guid" => {
                            (Some(TypedValue::String(s)), None)
                        }
                        Ok(Variant::String(s)) => {
                            let octets: Vec<_> = s.split(':').collect();
                            if octets.len() == 6
                                && octets.iter().all(|part| {
                                    part.len() == 2 && u8::from_str_radix(part, 16).is_ok()
                                })
                            {
                                (Some(TypedValue::MacAddress(s.to_ascii_uppercase())), None)
                            } else {
                                (None, Some("MACアドレスの形式が不正です"))
                            }
                        }
                        _ => (None, Some("NIC識別情報の列を取得できません")),
                    };
                    result.push(Self::make_item(
                        id,
                        Some(instance),
                        value,
                        error,
                        provider,
                        at,
                    ));
                }
                Ok(result)
            })();
            match result {
                Ok(rows) if !rows.is_empty() => items.extend(rows),
                result => items.push(Self::make_item(
                    id,
                    None,
                    None,
                    result.as_ref().err().map(String::as_str),
                    provider,
                    at,
                )),
            }
        }
    }

    #[cfg(target_os = "windows")]
    fn collect_dns_domain(
        items: &mut Vec<CollectedItem>,
        request: &ProviderRequest,
        provider: &ProviderId,
        at: &str,
    ) {
        use windows::{
            Win32::System::SystemInformation::{ComputerNameDnsDomain, GetComputerNameExW},
            core::PWSTR,
        };
        if !request
            .item_ids
            .iter()
            .any(|id| id.as_str() == "dns_domain")
        {
            return;
        }
        let mut buffer = [0u16; 256];
        let mut len = buffer.len() as u32;
        let result = unsafe {
            GetComputerNameExW(
                ComputerNameDnsDomain,
                Some(PWSTR(buffer.as_mut_ptr())),
                &mut len,
            )
        };
        let (value, error) = match result {
            Ok(()) if len as usize <= buffer.len() => {
                match String::from_utf16(&buffer[..len as usize]) {
                    Ok(s) => ((!s.is_empty()).then_some(TypedValue::String(s)), None),
                    Err(_) => (None, Some("DNSドメインの文字列形式が不正です".into())),
                }
            }
            Ok(()) => (None, Some("DNSドメインの長さが不正です".into())),
            Err(error) => (None, Some(format!("GetComputerNameExW: {}", error.code()))),
        };
        let mut item = Self::make_item("dns_domain", None, value, error.as_deref(), provider, at);
        if let Some(error) = item.error.as_mut() {
            error.domain = ErrorDomain::Win32;
        }
        items.push(item);
    }

    #[cfg(target_os = "windows")]
    fn collect_virtual_type(
        items: &mut Vec<CollectedItem>,
        request: &ProviderRequest,
        provider: &ProviderId,
        at: &str,
    ) {
        use wmi::WMIConnection;
        if !request
            .item_ids
            .iter()
            .any(|id| id.as_str() == "virtual_adapter_type")
        {
            return;
        }
        let result = (|| -> Result<Vec<CollectedItem>, String> {
            let con = WMIConnection::with_namespace_path("ROOT\\StandardCimv2")
                .map_err(|_| "NetAdapter CIMに接続できません".to_string())?;
            let rows = con
                .exec_query("SELECT InterfaceIndex, InterfaceType FROM MSFT_NetAdapter WHERE Virtual = TRUE")
                .map_err(|_| "仮想NICを取得できません".to_string())?;
            let mut result = Vec::new();
            for row in rows {
                let row = row.map_err(|_| "仮想NICを列挙できません".to_string())?;
                let index = row
                    .get_property("InterfaceIndex")
                    .and_then(u32::try_from)
                    .map_err(|_| "仮想NICのIndexを取得できません".to_string())?;
                let kind = row.get_property("InterfaceType").and_then(u32::try_from);
                let (value, error) = match kind {
                    Ok(kind) => (Some(TypedValue::String(format!("if_type_{kind}"))), None),
                    Err(_) => (None, Some("仮想NICのInterfaceTypeを取得できません")),
                };
                result.push(Self::make_item(
                    "virtual_adapter_type",
                    Some(InstanceId::new(format!("interface_{index}")).unwrap()),
                    value,
                    error,
                    provider,
                    at,
                ));
            }
            Ok(result)
        })();
        match result {
            Ok(rows) if !rows.is_empty() => items.extend(rows),
            result => items.push(Self::make_item(
                "virtual_adapter_type",
                None,
                None,
                result.as_ref().err().map(String::as_str),
                provider,
                at,
            )),
        }
    }

    #[cfg(target_os = "windows")]
    fn collect_dns_global(
        items: &mut Vec<CollectedItem>,
        request: &ProviderRequest,
        provider: &ProviderId,
        at: &str,
    ) {
        use wmi::{Variant, WMIConnection};

        for (id, column) in [
            ("dns_search_list", "SuffixSearchList"),
            ("dns_suffix_devolution", "UseDevolution"),
        ] {
            if !request.item_ids.iter().any(|item| item.as_str() == id) {
                continue;
            }
            let result = (|| -> Result<Vec<TypedValue>, String> {
                let connection = WMIConnection::with_namespace_path("ROOT\\StandardCimv2")
                    .map_err(|_| "DNS設定に接続できません".to_string())?;
                let rows = connection
                    .exec_query(format!("SELECT {column} FROM MSFT_DNSClientGlobalSetting"))
                    .map_err(|_| "DNS設定を取得できません".to_string())?;
                let mut values = Vec::new();
                for row in rows {
                    let row = row.map_err(|_| "DNS設定を列挙できません".to_string())?;
                    let raw = row
                        .get_property(column)
                        .map_err(|_| "DNS設定の列を取得できません".to_string())?;
                    match (id, raw) {
                        (_, Variant::Null | Variant::Empty) => {}
                        ("dns_search_list", Variant::Array(entries)) => {
                            for entry in entries {
                                let Variant::String(suffix) = entry else {
                                    return Err("DNS検索リストの形式が不正です".into());
                                };
                                if !suffix.trim().is_empty() {
                                    values.push(TypedValue::String(suffix));
                                }
                            }
                        }
                        ("dns_suffix_devolution", Variant::Bool(enabled)) => {
                            values.push(TypedValue::Boolean(enabled));
                        }
                        _ => return Err("DNS設定の形式が不正です".into()),
                    }
                }
                if id == "dns_suffix_devolution" && values.len() > 1 {
                    return Err("DNS設定が複数返されました".into());
                }
                Ok(values)
            })();
            match result {
                Ok(values) if !values.is_empty() => {
                    for (index, value) in values.into_iter().enumerate() {
                        let instance = if id == "dns_search_list" {
                            Some(InstanceId::new(format!("system_dns_{}", index + 1)).unwrap())
                        } else {
                            None
                        };
                        items.push(Self::make_item(
                            id,
                            instance,
                            Some(value),
                            None,
                            provider,
                            at,
                        ));
                    }
                }
                result => items.push(Self::make_item(
                    id,
                    None,
                    None,
                    result.as_ref().err().map(String::as_str),
                    provider,
                    at,
                )),
            }
        }
    }

    #[cfg(target_os = "windows")]
    fn collect_ipv6_details(
        items: &mut Vec<CollectedItem>,
        request: &ProviderRequest,
        provider: &ProviderId,
        at: &str,
    ) {
        use windows::Win32::{
            Foundation::{ERROR_NOT_FOUND, ERROR_SUCCESS},
            NetworkManagement::IpHelper::{
                FreeMibTable, GetUnicastIpAddressTable, MIB_UNICASTIPADDRESS_ROW,
                MIB_UNICASTIPADDRESS_TABLE,
            },
            Networking::WinSock::AF_INET6,
        };

        let ids: Vec<_> = request
            .item_ids
            .iter()
            .map(ItemId::as_str)
            .filter(|id| {
                matches!(
                    *id,
                    "ipv6_address"
                        | "ipv6_prefix_length"
                        | "ipv6_address_type"
                        | "ipv6_scope_id"
                        | "ipv6_dad_state"
                        | "ipv6_preferred_lifetime"
                        | "ipv6_valid_lifetime"
                )
            })
            .collect();
        if ids.is_empty() {
            return;
        }
        struct Table(*mut MIB_UNICASTIPADDRESS_TABLE);
        impl Drop for Table {
            fn drop(&mut self) {
                if !self.0.is_null() {
                    unsafe { FreeMibTable(self.0.cast()) };
                }
            }
        }
        let mut raw = std::ptr::null_mut();
        let status = unsafe { GetUnicastIpAddressTable(AF_INET6, &mut raw) };
        let table = Table(raw);
        if status != ERROR_SUCCESS || table.0.is_null() {
            let error = (status != ERROR_SUCCESS && status != ERROR_NOT_FOUND)
                .then(|| format!("GetUnicastIpAddressTable failed: {status:?}"));
            for id in ids {
                let mut item = Self::make_item(id, None, None, error.as_deref(), provider, at);
                if let Some(detail) = item.error.as_mut() {
                    detail.domain = ErrorDomain::Win32;
                }
                items.push(item);
            }
            return;
        }
        let count = unsafe { (*table.0).NumEntries as usize };
        let first =
            unsafe { std::ptr::addr_of!((*table.0).Table).cast::<MIB_UNICASTIPADDRESS_ROW>() };
        let mut ordinals = std::collections::BTreeMap::<u32, usize>::new();
        for index in 0..count {
            let row = unsafe { first.add(index).read_unaligned() };
            let ordinal = ordinals.entry(row.InterfaceIndex).or_default();
            *ordinal += 1;
            let instance =
                InstanceId::new(format!("interface_{}_ipv6_{}", row.InterfaceIndex, ordinal))
                    .unwrap();
            for &id in &ids {
                let value = match id {
                    "ipv6_address" => {
                        let address =
                            std::net::Ipv6Addr::from(unsafe { row.Address.Ipv6.sin6_addr });
                        let scope = unsafe { row.ScopeId.Anonymous.Value };
                        let text = if scope == 0 {
                            address.to_string()
                        } else {
                            format!("{address}%{scope}")
                        };
                        Some(TypedValue::IpAddress(text))
                    }
                    "ipv6_prefix_length" => (row.OnLinkPrefixLength <= 128)
                        .then(|| TypedValue::UInt64(u64::from(row.OnLinkPrefixLength))),
                    "ipv6_address_type" => {
                        let address =
                            std::net::Ipv6Addr::from(unsafe { row.Address.Ipv6.sin6_addr });
                        let kind = if address.is_loopback() {
                            "loopback"
                        } else if address.is_unspecified() {
                            "unspecified"
                        } else if address.is_unicast_link_local() {
                            "link_local"
                        } else if address.is_unique_local() {
                            "unique_local"
                        } else if address.to_ipv4_mapped().is_some() {
                            "ipv4_mapped"
                        } else {
                            "other_unicast"
                        };
                        Some(TypedValue::String(kind.into()))
                    }
                    "ipv6_scope_id" => {
                        Some(TypedValue::UInt64(u64::from(unsafe {
                            row.ScopeId.Anonymous.Value
                        })))
                    }
                    "ipv6_dad_state" => Some(TypedValue::String(match row.DadState.0 {
                        0 => "invalid".into(),
                        1 => "tentative".into(),
                        2 => "duplicate".into(),
                        3 => "deprecated".into(),
                        4 => "preferred".into(),
                        other => format!("unknown ({other})"),
                    })),
                    "ipv6_preferred_lifetime" => (row.PreferredLifetime != u32::MAX)
                        .then(|| TypedValue::DurationMs(u64::from(row.PreferredLifetime) * 1000)),
                    "ipv6_valid_lifetime" => (row.ValidLifetime != u32::MAX)
                        .then(|| TypedValue::DurationMs(u64::from(row.ValidLifetime) * 1000)),
                    _ => None,
                };
                items.push(Self::make_item(
                    id,
                    Some(instance.clone()),
                    value,
                    None,
                    provider,
                    at,
                ));
            }
        }
        if count == 0 {
            for id in ids {
                items.push(Self::make_item(id, None, None, None, provider, at));
            }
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
        let adapter_ids: Vec<_> = request
            .item_ids
            .iter()
            .map(ItemId::as_str)
            .filter(|id| is_adapter_item(id))
            .collect();
        let config_ids: Vec<_> = request
            .item_ids
            .iter()
            .map(ItemId::as_str)
            .filter(|id| !matches!(*id, "ipv6_address" | "ipv6_prefix_length"))
            .filter(|id| configuration::column(id).is_some())
            .collect();
        if !adapter_ids.is_empty() || !config_ids.is_empty() {
            let connection = wmi::WMIConnection::new().map_err(|e| e.to_string());
            if !adapter_ids.is_empty() {
                let adapters = connection
                    .as_ref()
                    .map_err(Clone::clone)
                    .and_then(windows_impl::adapters);
                Self::append_adapters(&mut items, &adapter_ids, adapters, &provider, &at);
            }
            if !config_ids.is_empty() {
                configuration::collect(&mut items, &config_ids, connection, &provider, &at);
            }
        }
        Self::collect_adapter_identifiers(&mut items, request, &provider, &at);
        Self::collect_dns_global(&mut items, request, &provider, &at);
        Self::collect_dns_domain(&mut items, request, &provider, &at);
        Self::collect_virtual_type(&mut items, request, &provider, &at);
        vpn::collect(&mut items, request, &provider, &at);
        Self::collect_ipv6_details(&mut items, request, &provider, &at);
        statistics::collect(&mut items, request, &provider, &at);

        proxy::collect(&mut items, request, &provider, &at);

        if request
            .item_ids
            .iter()
            .any(|item| item.as_str() == "interface_ipv6_enabled")
        {
            match interface_api::ipv6_enabled() {
                Ok(rows) if !rows.is_empty() => {
                    for (instance, value) in rows {
                        items.push(Self::make_item(
                            "interface_ipv6_enabled",
                            Some(InstanceId::new(instance).unwrap()),
                            Some(value),
                            None,
                            &provider,
                            &at,
                        ));
                    }
                }
                result => {
                    let mut item = Self::make_item(
                        "interface_ipv6_enabled",
                        None,
                        None,
                        result.as_ref().err().map(String::as_str),
                        &provider,
                        &at,
                    );
                    if let Some(error) = item.error.as_mut() {
                        error.domain = ErrorDomain::Win32;
                        error.code = "NETWORK_INTERFACE_QUERY_FAILED".into();
                    }
                    items.push(item);
                }
            }
        }

        let interface_requested = request.item_ids.iter().any(|item| {
            item.as_str().starts_with("interface_") && item.as_str() != "interface_ipv6_enabled"
        });
        if interface_requested {
            let (interfaces, interface_error) = match interface_api::collect_interfaces() {
                Ok(rows) => (rows, None),
                Err(error) => (Vec::new(), Some(error)),
            };
            for requested in request.item_ids.iter().filter(|item| {
                item.as_str().starts_with("interface_") && item.as_str() != "interface_ipv6_enabled"
            }) {
                let id = requested.as_str();
                let mut found = false;
                for row in &interfaces {
                    let Some((instance, value)) = interface_api::value(row, id) else {
                        continue;
                    };
                    found = true;
                    items.push(Self::make_item(
                        id,
                        Some(InstanceId::new(instance).unwrap()),
                        Some(value),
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

        let route_requested = request.item_ids.iter().any(|item| {
            item.as_str().starts_with("route_") || item.as_str().starts_with("gateway_")
        });
        if route_requested {
            let requested = |id: &str| request.item_ids.iter().any(|item| item.as_str() == id);
            let (routes, route_error) = match route_api::collect_routes(
                requested("route_destination"),
                requested("route_next_hop") || requested("gateway_address"),
            ) {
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
            // ゲートウェイ情報は非ゼロのネクストホップを持つ経路単位で出力する。
            let gateway_ids: Vec<_> = request
                .item_ids
                .iter()
                .map(ItemId::as_str)
                .filter(|id| id.starts_with("gateway_"))
                .collect();
            let interface_metrics = if requested("gateway_metric") {
                interface_api::collect_interfaces().ok()
            } else {
                None
            };
            let mut gateway_names = std::collections::BTreeMap::new();
            for &id in &gateway_ids {
                if !routes.iter().any(|route| route.has_gateway) {
                    let mut item =
                        Self::make_item(id, None, None, route_error.as_deref(), &provider, &at);
                    if let Some(error) = item.error.as_mut() {
                        error.domain = ErrorDomain::Win32;
                        error.code = "NETWORK_ROUTE_QUERY_FAILED".into();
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
                if route.has_gateway {
                    for &id in &gateway_ids {
                        let value = match id {
                            "gateway_family" => Some(TypedValue::String(route.family.into())),
                            "gateway_address" => route
                                .next_hop
                                .map(|ip| TypedValue::IpAddress(ip.to_string())),
                            "gateway_interface_name" => gateway_names
                                .entry(route.interface_index)
                                .or_insert_with(|| interface_api::alias(route.interface_index))
                                .clone()
                                .map(TypedValue::String),
                            "gateway_interface_index" => {
                                Some(TypedValue::UInt64(u64::from(route.interface_index)))
                            }
                            "gateway_is_default" => Some(TypedValue::Boolean(route.is_default)),
                            "gateway_metric" => interface_metrics.as_ref().and_then(|rows| {
                                rows.iter()
                                    .find(|row| {
                                        row.InterfaceIndex == route.interface_index
                                            && row.Family.0
                                                == if route.family == "ipv4" { 2 } else { 23 }
                                    })
                                    .map(|row| {
                                        TypedValue::UInt64(
                                            u64::from(route.metric) + u64::from(row.Metric),
                                        )
                                    })
                            }),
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
                for requested in request
                    .item_ids
                    .iter()
                    .filter(|item| item.as_str().starts_with("route_"))
                {
                    let id = requested.as_str();
                    let value = match id {
                        "route_family" => Some(TypedValue::String(route.family.into())),
                        "route_destination" => route
                            .destination
                            .map(|ip| TypedValue::IpAddress(ip.to_string())),
                        "route_prefix_length" => {
                            Some(TypedValue::UInt64(u64::from(route.prefix_length)))
                        }
                        "route_next_hop" => route
                            .next_hop
                            .map(|ip| TypedValue::IpAddress(ip.to_string())),
                        "route_interface_index" => {
                            Some(TypedValue::UInt64(u64::from(route.interface_index)))
                        }
                        "route_interface_luid" => {
                            Some(TypedValue::String(format!("{:016X}", route.interface_luid)))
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
                        "route_is_default" => Some(TypedValue::Boolean(route.is_default)),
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
    fn converts_only_contiguous_ipv4_masks() {
        assert_eq!(
            NetworkWmiProvider::ipv4_mask_prefix("255.255.255.0"),
            Some(24)
        );
        assert_eq!(
            NetworkWmiProvider::ipv4_mask_prefix("255.255.0.0"),
            Some(16)
        );
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("0.0.0.0"), Some(0));
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("255.0.255.0"), None);
        assert_eq!(NetworkWmiProvider::ipv4_mask_prefix("not-an-address"), None);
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
    fn connection_status_mapping_is_stable() {
        assert_eq!(NetworkWmiProvider::status_code(2), "connected");
        assert_eq!(NetworkWmiProvider::status_code(7), "media_disconnected");
        assert_eq!(NetworkWmiProvider::status_code(999), "unknown");
    }
}
