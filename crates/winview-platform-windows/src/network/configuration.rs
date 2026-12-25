//! Win32_NetworkAdapterConfiguration。機微な列は許可された要求にのみ含める。
use super::NetworkWmiProvider;
use crate::wmi::WmiHardwareProvider;
use std::net::IpAddr;
use winview_core::{CollectedItem, InstanceId, ProviderId, TypedValue};
use wmi::{Variant, WMIConnection};

// WQLに渡す列名は固定し、UIの入力を直接連結しない。
pub(super) fn column(id: &str) -> Option<&'static str> {
    Some(match id {
        "network_adapter_mtu" => "MTU",
        "dhcp_enabled" | "ipv4_dhcp_enabled" => "DHCPEnabled",
        "dhcp_server_ipv4" => "DHCPServer",
        "dhcp_lease_obtained" => "DHCPLeaseObtained",
        "dhcp_lease_expires" => "DHCPLeaseExpires",
        "ipv4_address" | "ipv6_address" | "ipv4_apipa" => "IPAddress",
        "ipv4_subnet_mask" | "ipv4_prefix_length" | "ipv6_prefix_length" => "IPSubnet",
        "ipv4_gateway" | "ipv6_gateway" => "DefaultIPGateway",
        "dns_suffix" => "DNSDomain",
        "dns_registration_enabled" => "FullDNSRegistrationEnabled",
        "dns_server_address" => "DNSServerSearchOrder",
        _ => return None,
    })
}

pub(super) fn collect(
    items: &mut Vec<CollectedItem>,
    ids: &[&str],
    connection: Result<WMIConnection, String>,
    provider: &ProviderId,
    at: &str,
) {
    let mut fields = vec!["Index"];
    for name in ids.iter().filter_map(|id| column(id)) {
        if !fields.contains(&name) {
            fields.push(name);
        }
    }
    let query = format!(
        "SELECT {} FROM Win32_NetworkAdapterConfiguration",
        fields.join(", ")
    );
    // 構造体への自動変換は未選択の列まで参照するので、選択した列だけ読み取る。
    let result = connection.and_then(|con| {
        let rows = con
            .exec_query(query)
            .map_err(|_| "ネットワーク設定を取得できません".to_string())?;
        let mut configs = Vec::new();
        for row in rows {
            let row = row.map_err(|_| "ネットワーク設定を列挙できません".to_string())?;
            let index = row
                .get_property("Index")
                .and_then(u32::try_from)
                .map_err(|_| "アダプターのIndexを取得できません".to_string())?;
            let properties = fields
                .iter()
                .skip(1)
                .map(|&name| (name, row.get_property(name)))
                .collect::<std::collections::BTreeMap<_, _>>();
            configs.push((index, properties));
        }
        Ok(configs)
    });

    for &id in ids {
        let start = items.len();
        let field = column(id).expect("requested configuration column");
        for (index, properties) in result.as_deref().unwrap_or_default() {
            let mut emit = |suffix: &str, value: Option<TypedValue>, error: Option<&str>| {
                let instance = InstanceId::new(format!("adapter_{index}{suffix}")).unwrap();
                items.push(NetworkWmiProvider::make_item(
                    id,
                    Some(instance),
                    value,
                    error,
                    provider,
                    at,
                ));
            };
            match &properties[field] {
                Ok(Variant::Null | Variant::Empty) => {}
                Ok(value) => {
                    if values(id, value, |suffix, v| emit(suffix, Some(v), None)).is_err() {
                        emit("", None, Some("ネットワーク設定の形式が不正です"));
                    }
                }
                Err(_) => emit("", None, Some("ネットワーク設定の列を取得できません")),
            }
        }
        if items.len() == start {
            items.push(NetworkWmiProvider::make_item(
                id,
                None,
                None,
                result.as_ref().err().map(String::as_str),
                provider,
                at,
            ));
        }
    }
}

fn parse_address(raw: &str) -> Option<(IpAddr, String)> {
    let raw = raw.trim();
    // リンクローカルアドレスの数値スコープを失わない。
    if let Some((ip, zone)) = raw.split_once('%') {
        let ip = ip.parse::<std::net::Ipv6Addr>().ok()?;
        let zone = zone.parse::<u32>().ok()?;
        return Some((IpAddr::V6(ip), format!("{ip}%{zone}")));
    }
    let ip = raw.parse::<IpAddr>().ok()?;
    Some((ip, ip.to_string()))
}

fn values(id: &str, raw: &Variant, mut emit: impl FnMut(&str, TypedValue)) -> Result<(), ()> {
    let value = match (id, raw) {
        ("network_adapter_mtu", Variant::UI4(mtu)) => TypedValue::UInt64(u64::from(*mtu)),
        (
            "ipv4_dhcp_enabled" | "dhcp_enabled" | "dns_registration_enabled",
            Variant::Bool(enabled),
        ) => TypedValue::Boolean(*enabled),
        ("dns_suffix", Variant::String(s)) => {
            if s.trim().is_empty() {
                return Ok(());
            }
            TypedValue::String(s.clone())
        }
        ("dhcp_server_ipv4", Variant::String(server)) => {
            let ip = server
                .trim()
                .parse::<std::net::Ipv4Addr>()
                .map_err(|_| ())?;
            if ip.is_unspecified() || ip.is_broadcast() {
                return Ok(());
            }
            TypedValue::IpAddress(ip.to_string())
        }
        ("dhcp_lease_obtained" | "dhcp_lease_expires", Variant::String(date)) => {
            TypedValue::DateTime(WmiHardwareProvider::parse_dmtf_datetime(date).ok_or(())?)
        }
        (_, Variant::Array(list)) => {
            let mut invalid = false;
            for (n, entry) in list.iter().enumerate() {
                let Variant::String(text) = entry else {
                    invalid = true;
                    continue;
                };
                match array_value(id, text.trim()) {
                    Ok(Some((kind, value))) => emit(&format!("_{kind}_{}", n + 1), value),
                    Ok(None) => {}
                    Err(()) => invalid = true,
                }
            }
            return if invalid { Err(()) } else { Ok(()) };
        }
        _ => return Err(()),
    };
    emit("", value);
    Ok(())
}

// 同じ配列位置のIPAddressとIPSubnetを関連付け、他ファミリーの値は読み飛ばす。
fn array_value(id: &str, text: &str) -> Result<Option<(&'static str, TypedValue)>, ()> {
    let (kind, value) = match id {
        "ipv4_apipa" => {
            let (ip, _) = parse_address(text).ok_or(())?;
            match ip {
                IpAddr::V4(address) => ("ip", TypedValue::Boolean(address.is_link_local())),
                IpAddr::V6(_) => return Ok(None),
            }
        }
        "ipv4_address" | "ipv6_address" | "dns_server_address" | "ipv4_gateway"
        | "ipv6_gateway" => {
            let (ip, address) = parse_address(text).ok_or(())?;
            if id != "dns_server_address" && ip.is_ipv4() != id.starts_with("ipv4_") {
                return Ok(None);
            }
            let kind = match id {
                "dns_server_address" => "dns",
                "ipv4_gateway" | "ipv6_gateway" => "gateway",
                _ => "ip",
            };
            (kind, TypedValue::IpAddress(address))
        }
        "ipv4_prefix_length" | "ipv4_subnet_mask" | "ipv6_prefix_length" => {
            if let Some(bits) = NetworkWmiProvider::ipv4_mask_prefix(text) {
                match id {
                    "ipv4_subnet_mask" => ("ip", TypedValue::IpAddress(text.into())),
                    "ipv4_prefix_length" => ("ip", TypedValue::UInt64(bits)),
                    _ => return Ok(None),
                }
            } else {
                let bits = text
                    .parse::<u8>()
                    .ok()
                    .filter(|bits| *bits <= 128)
                    .ok_or(())?;
                if id != "ipv6_prefix_length" {
                    return Ok(None);
                }
                ("ip", TypedValue::UInt64(u64::from(bits)))
            }
        }
        _ => return Err(()),
    };
    Ok(Some((kind, value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dns_registration_preserves_boolean_values() {
        for enabled in [true, false] {
            let mut result = Vec::new();
            values(
                "dns_registration_enabled",
                &Variant::Bool(enabled),
                |_, value| {
                    result.push(value);
                },
            )
            .unwrap();
            assert_eq!(result, vec![TypedValue::Boolean(enabled)]);
        }
        assert!(values("dns_registration_enabled", &Variant::UI4(1), |_, _| {}).is_err());
    }

    #[test]
    fn preserves_numeric_ipv6_scope() {
        assert_eq!(
            parse_address("fe80::1%12").map(|(_, text)| text),
            Some("fe80::1%12".into())
        );
        assert!(parse_address("fe80::1%invalid").is_none());
        assert!(parse_address("192.0.2.1%12").is_none());
    }

    #[test]
    fn ipv6_address_and_prefix_keep_original_array_position() {
        let addresses = Variant::Array(vec![
            Variant::String("192.0.2.1".into()),
            Variant::String("2001:db8::1".into()),
        ]);
        let prefixes = Variant::Array(vec![
            Variant::String("255.255.255.0".into()),
            Variant::String("64".into()),
        ]);
        let mut address_ids = Vec::new();
        let mut prefix_ids = Vec::new();
        values("ipv6_address", &addresses, |id, _| {
            address_ids.push(id.to_owned());
        })
        .unwrap();
        values("ipv6_prefix_length", &prefixes, |id, _| {
            prefix_ids.push(id.to_owned());
        })
        .unwrap();
        assert_eq!(address_ids, vec!["_ip_2".to_string()]);
        assert_eq!(address_ids, prefix_ids);
    }

    #[test]
    fn apipa_classifies_ipv4_link_local_only() {
        assert_eq!(
            array_value("ipv4_apipa", "169.254.10.20").unwrap(),
            Some(("ip", TypedValue::Boolean(true)))
        );
        assert_eq!(
            array_value("ipv4_apipa", "192.0.2.1").unwrap(),
            Some(("ip", TypedValue::Boolean(false)))
        );
        assert_eq!(array_value("ipv4_apipa", "fe80::1").unwrap(), None);
        assert!(array_value("ipv4_apipa", "invalid").is_err());
    }

    #[test]
    fn rejects_out_of_range_ipv6_prefix() {
        assert!(array_value("ipv6_prefix_length", "129").is_err());
        assert!(array_value("ipv6_prefix_length", "128").is_ok());
    }
}
