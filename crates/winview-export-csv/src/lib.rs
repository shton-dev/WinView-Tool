//! CSV Schema・値変換・安全なCSV生成を担当する。
use winview_core::{CollectedItem, MetadataRegistry, TypedValue};

const HEADERS: &[&str] = &[
    "Category",
    "ItemId",
    "ItemName",
    "InstanceId",
    "Value",
    "Unit",
    "Status",
    "Source",
    "CollectedAt",
    "ErrorCode",
    "ErrorMessage",
];

fn safe_text(value: &str) -> String {
    let first = value.trim_start_matches(char::is_whitespace).chars().next();
    if matches!(
        first,
        Some('=' | '+' | '-' | '@' | '＝' | '＋' | '－' | '＠')
    ) || matches!(value.chars().next(), Some('\t' | '\r' | '\n'))
    {
        format!("'{value}")
    } else {
        value.to_string()
    }
}

pub fn item_name(item_id: &str) -> &str {
    match item_id {
        "os_name" => "OS名称",
        "os_edition" => "OSエディション",
        "os_version" => "OSバージョン",
        "os_build" => "OSビルド",
        "os_build_revision" => "OSビルド改訂",
        "os_install_date" => "OSインストール日時",
        "os_last_boot" => "最終起動日時",
        "os_architecture" => "OSアーキテクチャ",
        "computer_name" => "コンピューター名",
        "os_uptime" => "稼働時間",
        "manufacturer" => "システム製造元",
        "model" => "システムモデル",
        "system_type" => "システム種別",
        "bios_manufacturer" => "BIOSメーカー",
        "bios_version" => "BIOSバージョン",
        "bios_release_date" => "BIOSリリース日時",
        "memory_total" => "物理メモリ合計",
        "memory_available" => "利用可能メモリ",
        "memory_used" => "使用中メモリ",
        "memory_load" => "メモリ使用率",
        "drive_letter" => "ドライブ",
        "drive_label" => "ボリュームラベル",
        "drive_type" => "ドライブ種別",
        "drive_filesystem" => "ファイルシステム",
        "drive_total" => "ドライブ容量",
        "drive_free" => "ドライブ空き容量",
        "drive_used" => "ドライブ使用容量",
        "drive_usage" => "ドライブ使用率",
        "drive_ready" => "ドライブ利用可能",
        "display_name" => "モニター名",
        "display_resolution" => "解像度",
        "display_refresh_rate" => "リフレッシュレート",
        "display_adapter" => "ディスプレイアダプター",
        "gpu_name" => "GPU名",
        "gpu_vendor" => "GPUメーカー",
        "gpu_driver_version" => "GPUドライバー",
        "power_source" => "電源状態",
        "battery_present" => "バッテリー搭載",
        "battery_status" => "バッテリー状態",
        "battery_percent" => "バッテリー残量",
        "battery_full_capacity" => "バッテリー満充電容量",
        "battery_design_capacity" => "バッテリー設計容量",
        "system_boot_mode" => "起動方式",
        "system_hypervisor" => "ハイパーバイザー検出",
        "cpu_name" => "CPU名称",
        "cpu_vendor" => "CPUベンダーID",
        "cpu_vendor_name" => "CPUメーカー",
        "cpu_architecture" => "CPUアーキテクチャ",
        "cpu_socket" => "CPUソケット",
        "cpu_package_count" => "CPUパッケージ数",
        "cpu_physical_cores" => "物理コア数",
        "cpu_logical_processors" => "論理プロセッサ数",
        "cpu_max_clock" => "最大クロック",
        "cpu_current_clock" => "現在クロック",
        "cpu_l2_cache" => "L2キャッシュ",
        "cpu_l3_cache" => "L3キャッシュ",
        "cpu_virtualization_supported" => "仮想化支援",
        "cpu_virtualization_enabled" => "Firmware仮想化設定",
        "system_processor_count" => "論理プロセッサ数",
        "network_adapter_name" => "ネットワークアダプター名",
        "network_adapter_description" => "ネットワークアダプター説明",
        "network_adapter_index" => "インターフェースIndex",
        "network_adapter_guid" => "アダプターGUID",
        "network_adapter_mac" => "MACアドレス",
        "network_adapter_luid" => "NIC Interface LUID",
        "network_adapter_type" => "アダプター種別",
        "network_adapter_status" => "接続状態",
        "network_adapter_speed" => "リンク速度",
        "network_adapter_mtu" => "MTU",
        "network_adapter_admin_status" => "管理状態",
        "network_adapter_oper_status" => "動作状態",
        "network_adapter_virtual" => "仮想アダプター",
        "ipv4_address" => "IPv4アドレス",
        "ipv4_apipa" => "IPv4 APIPA判定",
        "ipv4_prefix_length" => "IPv4プレフィックス長",
        "ipv4_subnet_mask" => "IPv4サブネットマスク",
        "ipv4_dhcp_enabled" => "IPv4 DHCP有効",
        "ipv4_gateway" => "IPv4ゲートウェイ",
        "ipv6_address" => "IPv6アドレス",
        "ipv6_prefix_length" => "IPv6プレフィックス長",
        "ipv6_scope_id" => "IPv6 Scope ID",
        "ipv6_address_type" => "IPv6アドレス種別",
        "ipv6_dad_state" => "IPv6 DAD状態",
        "ipv6_preferred_lifetime" => "IPv6 Preferred Lifetime",
        "ipv6_valid_lifetime" => "IPv6 Valid Lifetime",
        "ipv6_gateway" => "IPv6ゲートウェイ",
        "dhcp_enabled" => "DHCP有効",
        "dhcp_server_ipv4" => "DHCPサーバーIPv4",
        "dhcp_lease_obtained" => "リース取得日時",
        "dhcp_lease_expires" => "リース期限",
        "dns_server_address" => "DNSサーバーアドレス",
        "dns_suffix" => "DNSサフィックス",
        "dns_registration_enabled" => "DNS登録有効",
        "dns_domain" => "DNSドメイン",
        "vpn_profile_name" => "VPNプロファイル名",
        "vpn_connection_state" => "VPN接続状態",
        "virtual_adapter_type" => "仮想NICインターフェース種別",
        "dns_search_list" => "DNS検索リスト",
        "dns_suffix_devolution" => "DNSサフィックスデボリューション",
        "route_family" => "経路アドレスファミリー",
        "gateway_metric" => "ゲートウェイメトリック",
        "gateway_is_default" => "ゲートウェイデフォルト経路判定",
        "gateway_interface_index" => "ゲートウェイIF Index",
        "gateway_family" => "ゲートウェイアドレスファミリー",
        "gateway_address" => "ゲートウェイアドレス",
        "gateway_interface_name" => "ゲートウェイIF名",
        "route_destination" => "経路宛先",
        "route_prefix_length" => "宛先プレフィックス長",
        "route_next_hop" => "次ホップ",
        "route_interface_index" => "経路インターフェースIndex",
        "route_interface_luid" => "ルート Interface LUID",
        "route_metric" => "ルートメトリック",
        "route_protocol" => "ルートプロトコル",
        "route_origin" => "ルート由来",
        "route_age" => "経路経過時間",
        "route_valid_lifetime" => "有効Lifetime",
        "route_preferred_lifetime" => "優先Lifetime",
        "route_is_default" => "デフォルトルート",
        "network_bytes_received" => "受信バイト数",
        "network_bytes_sent" => "送信バイト数",
        "network_unicast_received" => "受信ユニキャスト数",
        "network_unicast_sent" => "送信ユニキャスト数",
        "network_packets_received" => "受信パケット数",
        "network_packets_sent" => "送信パケット数",
        "network_in_errors" => "受信エラー数",
        "network_out_errors" => "送信エラー数",
        "network_in_discards" => "受信破棄数",
        "network_out_discards" => "送信破棄数",
        "interface_metric_ipv4" => "IPv4インターフェースメトリック",
        "interface_ipv6_enabled" => "IPv6有効",
        "interface_metric_ipv6" => "IPv6インターフェースメトリック",
        "interface_forwarding" => "IP転送",
        "interface_weak_host_send" => "Weak Host 送信",
        "interface_weak_host_receive" => "Weak Host 受信",
        "interface_router_discovery" => "ルーター探索",
        "proxy_winhttp_enabled" => "WinHTTP 手動プロキシ",
        "proxy_winhttp_server" => "WinHTTP Proxyサーバー",
        "proxy_winhttp_bypass" => "WinHTTP Proxy除外",
        "proxy_user_server" => "ユーザーProxyサーバー",
        "proxy_user_bypass" => "ユーザーProxy除外",
        "proxy_pac_url" => "PAC URL",
        "proxy_user_enabled" => "ユーザー手動プロキシ",
        "proxy_auto_detect" => "プロキシ自動検出",
        _ => item_id,
    }
}

fn value_to_string(value: &TypedValue) -> String {
    match value {
        TypedValue::String(value)
        | TypedValue::DateTime(value)
        | TypedValue::IpAddress(value)
        | TypedValue::MacAddress(value) => safe_text(value),
        TypedValue::Boolean(value) => value.to_string(),
        TypedValue::Int64(value) => value.to_string(),
        TypedValue::UInt64(value) | TypedValue::Bytes(value) | TypedValue::DurationMs(value) => {
            value.to_string()
        }
        TypedValue::Float64(value) => value.to_string(),
        TypedValue::Version(value) => safe_text(&value.display),
    }
}

fn status_to_string(status: winview_core::CollectionStatus) -> &'static str {
    match status {
        winview_core::CollectionStatus::Success => "Success",
        winview_core::CollectionStatus::Partial => "Partial",
        winview_core::CollectionStatus::Unavailable => "Unavailable",
        winview_core::CollectionStatus::AccessDenied => "AccessDenied",
        winview_core::CollectionStatus::Unsupported => "Unsupported",
        winview_core::CollectionStatus::NotPresent => "NotPresent",
        winview_core::CollectionStatus::NotApplicable => "NotApplicable",
        winview_core::CollectionStatus::TimedOut => "TimedOut",
        winview_core::CollectionStatus::Cancelled => "Cancelled",
        winview_core::CollectionStatus::Error => "Error",
    }
}

/// 検証済み取得結果をUTF-8 BOM付き・CRLFのCSVへ変換する。
pub fn export_csv(items: &[CollectedItem], metadata: &MetadataRegistry) -> Result<Vec<u8>, String> {
    let mut writer = csv::WriterBuilder::new()
        .has_headers(false)
        .terminator(csv::Terminator::CRLF)
        .quote_style(csv::QuoteStyle::Necessary)
        .from_writer(Vec::new());

    writer
        .write_record(HEADERS)
        .map_err(|error| error.to_string())?;

    for item in items {
        let definition = metadata
            .item(&item.item_id)
            .ok_or_else(|| format!("CSV出力対象のメタデータがありません: {}", item.item_id))?;
        item.validate(definition).map_err(|error| {
            format!(
                "CSV出力前のデータ検証に失敗しました: {}: {error}",
                item.item_id
            )
        })?;

        let error_code = item
            .error
            .as_ref()
            .map(|error| safe_text(&error.code))
            .unwrap_or_default();
        let error_message = item
            .error
            .as_ref()
            .map(|error| safe_text(error.detail.as_deref().unwrap_or(&error.message_key)))
            .unwrap_or_default();
        let value = item.value.as_ref().map(value_to_string).unwrap_or_default();
        let record = [
            safe_text(item.category_id.as_str()),
            safe_text(item.item_id.as_str()),
            safe_text(item_name(item.item_id.as_str())),
            item.instance_id
                .as_ref()
                .map(|id| safe_text(id.as_str()))
                .unwrap_or_default(),
            value,
            definition
                .unit
                .as_deref()
                .map(safe_text)
                .unwrap_or_default(),
            status_to_string(item.status).to_string(),
            safe_text(item.source.as_str()),
            safe_text(&item.collected_at),
            error_code,
            error_message,
        ];
        writer
            .write_record(record)
            .map_err(|error| error.to_string())?;
    }

    let csv_bytes = writer
        .into_inner()
        .map_err(|error| error.into_error().to_string())?;
    let mut output = Vec::with_capacity(csv_bytes.len() + 3);
    output.extend_from_slice(&[0xEF, 0xBB, 0xBF]);
    output.extend_from_slice(&csv_bytes);
    Ok(output)
}

pub fn export_status() -> &'static str {
    "WinView CSV Export ready"
}

#[cfg(test)]
mod tests {
    use super::*;
    use winview_core::{
        CategoryId, CollectionStatus, InstanceId, ItemId, ProviderId, builtin_registry,
    };

    fn sample_item(value: TypedValue) -> CollectedItem {
        CollectedItem {
            category_id: CategoryId::new("pc").unwrap(),
            item_id: ItemId::new("os_name").unwrap(),
            instance_id: None,
            value: Some(value),
            status: CollectionStatus::Success,
            source: ProviderId::new("windows_system").unwrap(),
            collected_at: "2026-12-24T12:00:00Z".into(),
            duration_ms: None,
            error: None,
        }
    }

    #[test]
    fn writes_utf8_bom_and_crlf_header() {
        let metadata = builtin_registry().unwrap();
        let bytes = export_csv(&[], &metadata).unwrap();
        assert!(bytes.starts_with(&[0xEF, 0xBB, 0xBF]));
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        assert!(text.starts_with("Category,ItemId,ItemName"));
        assert!(text.contains("\r\n"));
    }

    #[test]
    fn protects_formula_like_string_values() {
        let metadata = builtin_registry().unwrap();
        let bytes =
            export_csv(&[sample_item(TypedValue::String("=1+1".into()))], &metadata).unwrap();
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        assert!(text.contains("'=1+1"));
    }

    #[test]
    fn protects_control_prefixes_and_fullwidth_formula_markers() {
        for value in ["\ttext", "\rtext", "\ntext", "  =1+1", "＝1+1"] {
            assert_eq!(safe_text(value), format!("'{value}"));
        }
        assert_eq!(safe_text("Windows 11"), "Windows 11");
    }

    #[test]
    fn preserves_typed_numeric_values_and_japanese_names() {
        let metadata = builtin_registry().unwrap();
        let bytes = export_csv(
            &[sample_item(TypedValue::String("Windows 11".into()))],
            &metadata,
        )
        .unwrap();
        let text = String::from_utf8(bytes[3..].to_vec()).unwrap();
        assert!(text.contains("OS名称"));
        assert!(text.contains("Windows 11"));
    }

    #[test]
    fn validates_multiple_instance_ids_before_export() {
        let metadata = builtin_registry().unwrap();
        let item = CollectedItem {
            category_id: CategoryId::new("pc").unwrap(),
            item_id: ItemId::new("gpu_name").unwrap(),
            instance_id: Some(InstanceId::new("gpu_0").unwrap()),
            value: Some(TypedValue::String("GPU".into())),
            status: CollectionStatus::Success,
            source: ProviderId::new("wmi_hardware").unwrap(),
            collected_at: "2026-12-24T12:00:00Z".into(),
            duration_ms: None,
            error: None,
        };
        assert!(export_csv(&[item], &metadata).is_ok());
    }
}
