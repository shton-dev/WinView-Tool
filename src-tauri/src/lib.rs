use std::{fs::OpenOptions, io::Write, path::PathBuf, sync::Arc};
use tauri_plugin_dialog::DialogExt;
use winview_collectors::{cpu::CpuCollector, network::NetworkCollector, pc::PcCollector};
use winview_core::{
    CategoryId, CollectedItem, CollectionLevel, CollectionSession, Collector, ItemId,
    MetadataRegistry, ProviderContext, ProviderRegistry, Sensitivity, builtin_registry,
};
use winview_export_csv::{InventoryFields, export_with_inventory_fields as build_csv};
use winview_platform_windows::{
    WindowsSystemProvider, cpu::CpuWmiProvider, network::NetworkWmiProvider,
    wmi::WmiHardwareProvider,
};

#[tauri::command]
fn item_labels() -> Result<std::collections::BTreeMap<String, String>, String> {
    let metadata = builtin_registry().map_err(|error| error.to_string())?;
    Ok(metadata
        .items()
        .filter_map(|definition| {
            let id = definition.id.as_str();
            let label = winview_export_csv::item_name(id);
            (label != id).then(|| (id.to_string(), label.to_string()))
        })
        .collect())
}

// 調査とCSV保存で同じ許可リストを使用する。Fullでも自動許可しない。
fn allowed_network_item(id: &str, permissions: &[String]) -> bool {
    let group = match id {
        "ipv4_address" | "ipv6_address" => "addresses",
        "dns_server_address" => "dns",
        "ipv4_gateway" | "ipv6_gateway" | "gateway_address" => "gateways",
        "dhcp_server_ipv4" => "dhcp",
        "route_destination" | "route_next_hop" => "routes",
        "network_adapter_guid" => "adapter_guid",
        "network_adapter_mac" => "adapter_mac",
        "proxy_winhttp_server"
        | "proxy_winhttp_bypass"
        | "proxy_user_server"
        | "proxy_user_bypass"
        | "proxy_pac_url" => "proxy",
        _ => return false,
    };
    permissions.iter().any(|permission| permission == group)
}

fn requested_items_for_category(
    metadata: &MetadataRegistry,
    category_id: &CategoryId,
    level: CollectionLevel,
    network_permissions: &[String],
) -> Result<Vec<ItemId>, String> {
    let mut requested: Vec<ItemId> = metadata
        .items_for_level(level)
        .filter(|definition| definition.category_id == *category_id)
        .map(|definition| definition.id.clone())
        .collect();
    if category_id.as_str() == "network" {
        requested.extend(
            metadata
                .category_items(category_id)
                .filter(|item| {
                    item.sensitivity == Sensitivity::Sensitive
                        && allowed_network_item(item.id.as_str(), network_permissions)
                })
                .map(|item| item.id.clone()),
        );
    }
    Ok(requested)
}

fn collect_category_blocking(
    category: String,
    level: String,
    network_permissions: Vec<String>,
) -> Result<Vec<CollectedItem>, String> {
    let category_id = CategoryId::new(category.clone()).map_err(|error| error.to_string())?;
    let collection_level = match level.as_str() {
        "basic" => CollectionLevel::Basic,
        "standard" => CollectionLevel::Standard,
        "full" => CollectionLevel::Full,
        _ => return Err(format!("未対応の調査レベルです: {level}")),
    };
    let metadata = builtin_registry().map_err(|error| error.to_string())?;
    let requested = requested_items_for_category(
        &metadata,
        &category_id,
        collection_level,
        &network_permissions,
    )?;
    let mut providers = ProviderRegistry::default();
    providers
        .register(Arc::new(WindowsSystemProvider))
        .map_err(|error| error.to_string())?;
    providers
        .register(Arc::new(WmiHardwareProvider))
        .map_err(|error| error.to_string())?;
    providers
        .register(Arc::new(CpuWmiProvider))
        .map_err(|error| error.to_string())?;
    providers
        .register(Arc::new(NetworkWmiProvider))
        .map_err(|error| error.to_string())?;

    let context = ProviderContext::default();
    let items = match category.as_str() {
        "pc" => PcCollector::new()
            .with_requested_items(&requested)
            .collect(&context, &providers),
        "cpu" => CpuCollector::new()
            .with_requested_items(&requested)
            .collect(&context, &providers),
        "network" => NetworkCollector::new()
            .with_requested_items(&requested)
            .collect(&context, &providers),
        _ => return Err(format!("未対応の調査カテゴリです: {category}")),
    }
    .map_err(|error| error.to_string())?;

    let validated = items
        .into_iter()
        .map(|item| {
            let definition = metadata
                .item(&item.item_id)
                .cloned()
                .ok_or_else(|| format!("取得項目のメタデータがありません: {}", item.item_id))?;
            Ok((item, definition))
        })
        .collect::<Result<Vec<_>, String>>()?;

    let mut session = CollectionSession::new();
    session
        .replace_category(&category_id, validated)
        .map_err(|error| error.to_string())?;
    Ok(session.all().cloned().collect())
}

#[tauri::command]
async fn collect_category(
    category_id: String,
    collection_level: String,
    network_permissions: Vec<String>,
) -> Result<Vec<CollectedItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        collect_category_blocking(category_id, collection_level, network_permissions)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn export_csv(
    app: tauri::AppHandle,
    items: Vec<CollectedItem>,
    network_permissions: Vec<String>,
    mode: String,
    inventory_fields: Option<[String; 6]>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if items.is_empty() {
            return Err("CSVに保存する調査結果がありません".to_string());
        }
        let metadata = builtin_registry().map_err(|error| error.to_string())?;
        for item in &items {
            let definition = metadata.item(&item.item_id).ok_or("未登録のCSV項目です")?;
            let allowed = definition.default_export
                || (definition.category_id.as_str() == "network"
                    && definition.sensitivity == Sensitivity::Sensitive
                    && allowed_network_item(item.item_id.as_str(), &network_permissions));
            if !allowed {
                return Err(format!(
                    "CSV出力が許可されていない項目です: {}",
                    item.item_id
                ));
            }
        }
        let [management_number, site, company, user, department, location] =
            inventory_fields.unwrap_or_default();
        let fields = InventoryFields {
            management_number,
            site,
            company,
            user,
            department,
            location,
        };
        let bytes = build_csv(&items, &metadata, &mode, &fields)?;

        let filename = if mode == "inventory" {
            let pc_name = items
                .iter()
                .filter(|item| item.item_id.as_str() == "computer_name")
                .find_map(|item| match &item.value {
                    Some(winview_core::TypedValue::String(name)) => Some(name.as_str()),
                    _ => None,
                })
                .unwrap_or_default();
            inventory_filename(&fields.company, &fields.user, pc_name)
        } else {
            "WinView-Tool.csv".into()
        };
        let selected = app
            .dialog()
            .file()
            .add_filter("CSVファイル", &["csv"])
            .set_file_name(&filename)
            .blocking_save_file();
        let Some(selected) = selected else {
            return Ok(None);
        };
        let mut path: PathBuf = selected.into_path().map_err(|error| error.to_string())?;
        if path.extension().is_none() {
            path.set_extension("csv");
        }
        if !path
            .extension()
            .is_some_and(|extension| extension.to_string_lossy().eq_ignore_ascii_case("csv"))
        {
            return Err("保存先の拡張子は.csvを指定してください".into());
        }

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
            .map_err(|error| {
                format!("ファイルを作成できません。既存ファイルは上書きしません: {error}")
            })?;
        if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(&path);
            return Err(format!("CSVの書き込みに失敗しました: {error}"));
        }
        Ok(Some(path.display().to_string()))
    })
    .await
    .map_err(|error| error.to_string())?
}

fn inventory_filename(company: &str, user: &str, pc: &str) -> String {
    let parts: Vec<String> = [company, user, pc]
        .into_iter()
        .map(|part| {
            part.chars()
                .map(|ch| {
                    if ch.is_control()
                        || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
                    {
                        '_'
                    } else {
                        ch
                    }
                })
                .take(40)
                .collect::<String>()
                .trim_matches(|ch: char| ch.is_whitespace() || ch == '.')
                .to_owned()
        })
        .filter(|part| !part.is_empty())
        .collect();
    let stem = parts.join("_");
    let stem = if stem.is_empty() {
        "PC管理台帳"
    } else {
        &stem
    };
    let first = stem
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    let reserved = matches!(first.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            first.strip_prefix(prefix).is_some_and(|suffix| {
                matches!(
                    suffix,
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
                )
            })
        });
    if reserved {
        format!("_{stem}.csv")
    } else {
        format!("{stem}.csv")
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            item_labels,
            collect_category,
            export_csv
        ])
        .run(tauri::generate_context!())
        .expect("WinView Toolの起動に失敗しました");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inventory_filename_handles_missing_and_invalid_parts() {
        assert_eq!(
            inventory_filename("会社", "山田", "PC001"),
            "会社_山田_PC001.csv"
        );
        assert_eq!(inventory_filename("会社", "", "PC001"), "会社_PC001.csv");
        assert_eq!(inventory_filename("", "", ""), "PC管理台帳.csv");
        assert_eq!(inventory_filename("", "", "CON"), "_CON.csv");
        assert_eq!(inventory_filename("A/B", "", "PC:1"), "A_B_PC_1.csv");
    }

    #[test]
    fn sensitive_route_addresses_require_explicit_consent() {
        let metadata = builtin_registry().unwrap();
        let category = CategoryId::new("network").unwrap();
        let denied =
            requested_items_for_category(&metadata, &category, CollectionLevel::Full, &[]).unwrap();
        assert!(
            !denied
                .iter()
                .any(|id| matches!(id.as_str(), "route_destination" | "route_next_hop"))
        );
        assert!(!denied.iter().any(|id| id.as_str() == "network_adapter_mac"));

        let allowed = requested_items_for_category(
            &metadata,
            &category,
            CollectionLevel::Full,
            &["routes".into()],
        )
        .unwrap();
        assert!(allowed.iter().any(|id| id.as_str() == "route_destination"));
        assert!(allowed.iter().any(|id| id.as_str() == "route_next_hop"));
        assert!(
            !allowed
                .iter()
                .any(|id| id.as_str() == "network_adapter_mac")
        );
    }

    #[test]
    fn collector_and_provider_capabilities_match_registered_metadata() {
        use winview_core::Provider;
        let metadata = builtin_registry().unwrap();
        let pc = PcCollector::new();
        let cpu = CpuCollector::new();
        let network = NetworkCollector::new();
        let pc_items = pc
            .requested_items()
            .into_iter()
            .cloned()
            .collect::<Vec<_>>();
        let pc_supported = WindowsSystemProvider
            .capabilities()
            .supported_items
            .into_iter()
            .chain(WmiHardwareProvider.capabilities().supported_items)
            .collect::<Vec<_>>();
        for (category, requested, supported) in [
            ("pc", pc_items, pc_supported),
            (
                "cpu",
                cpu.requested_items().to_vec(),
                CpuWmiProvider.capabilities().supported_items,
            ),
            (
                "network",
                network.requested_items().to_vec(),
                NetworkWmiProvider.capabilities().supported_items,
            ),
        ] {
            let requested_set = requested.iter().collect::<std::collections::BTreeSet<_>>();
            let supported_set = supported.iter().collect::<std::collections::BTreeSet<_>>();
            assert_eq!(requested.len(), requested_set.len());
            assert_eq!(supported.len(), supported_set.len());
            assert_eq!(requested_set, supported_set);
            for id in requested {
                assert_eq!(metadata.item(&id).unwrap().category_id.as_str(), category);
            }
        }
    }

    #[test]
    fn dhcp_server_requires_explicit_consent_at_every_level() {
        let metadata = builtin_registry().unwrap();
        let category = CategoryId::new("network").unwrap();
        for level in [
            CollectionLevel::Basic,
            CollectionLevel::Standard,
            CollectionLevel::Full,
        ] {
            let denied = requested_items_for_category(&metadata, &category, level, &[]).unwrap();
            assert!(!denied.iter().any(|id| id.as_str() == "dhcp_server_ipv4"));
            let allowed =
                requested_items_for_category(&metadata, &category, level, &["dhcp".into()])
                    .unwrap();
            assert!(allowed.iter().any(|id| id.as_str() == "dhcp_server_ipv4"));
        }
        assert!(!allowed_network_item("dhcp_server_ipv4", &[]));
        assert!(allowed_network_item("dhcp_server_ipv4", &["dhcp".into()]));
        assert!(!allowed_network_item("ipv4_dhcp_server", &["dhcp".into()]));
    }

    #[test]
    fn sensitive_route_consent_does_not_affect_other_categories() {
        let metadata = builtin_registry().unwrap();
        let category = CategoryId::new("cpu").unwrap();
        let normal =
            requested_items_for_category(&metadata, &category, CollectionLevel::Full, &[]).unwrap();
        let with_route_consent = requested_items_for_category(
            &metadata,
            &category,
            CollectionLevel::Full,
            &["routes".into()],
        )
        .unwrap();
        assert_eq!(normal, with_route_consent);
    }
}
