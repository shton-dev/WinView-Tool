use std::{fs::OpenOptions, io::Write, path::PathBuf, sync::Arc};
use tauri_plugin_dialog::DialogExt;
use winview_collectors::{cpu::CpuCollector, network::NetworkCollector, pc::PcCollector};
use winview_core::{
    CategoryId, CollectedItem, CollectionLevel, CollectionSession, Collector, ItemId,
    MetadataRegistry, ProviderContext, ProviderRegistry, builtin_registry,
};
use winview_export_csv::export_csv as build_csv;
use winview_platform_windows::{
    WindowsSystemProvider, cpu::CpuWmiProvider, network::NetworkWmiProvider,
    wmi::WmiHardwareProvider,
};

#[tauri::command]
fn app_status() -> String {
    let core = winview_core::core_status();
    let collectors = winview_collectors::collectors_status();
    let platform = winview_platform_windows::platform_status();
    let export = winview_export_csv::export_status();
    format!("{core} / {collectors} / {platform} / {export}")
}

const SENSITIVE_NETWORK_ADDRESSES: &[&str] = &[
    "ipv4_address",
    "ipv6_address",
    "ipv4_gateway",
    "ipv6_gateway",
    "dns_server_address",
    "gateway_address",
    "ipv4_dhcp_server",
    "dhcp_server_ipv4",
];

fn requested_items_for_category(
    metadata: &MetadataRegistry,
    category_id: &CategoryId,
    level: CollectionLevel,
    include_sensitive_routes: bool,
    include_sensitive_addresses: bool,
) -> Result<Vec<ItemId>, String> {
    let mut requested: Vec<ItemId> = metadata
        .items_for_level(level)
        .filter(|definition| definition.category_id == *category_id)
        .map(|definition| definition.id.clone())
        .collect();
    if category_id.as_str() == "network" && include_sensitive_routes {
        for id in ["route_destination", "route_next_hop"] {
            let item_id = ItemId::new(id).map_err(|error| error.to_string())?;
            if metadata.item(&item_id).is_some() && !requested.contains(&item_id) {
                requested.push(item_id);
            }
        }
    }
    if category_id.as_str() == "network" && include_sensitive_addresses {
        for id in SENSITIVE_NETWORK_ADDRESSES {
            let item_id = ItemId::new(*id).map_err(|error| error.to_string())?;
            if metadata.item(&item_id).is_some() && !requested.contains(&item_id) {
                requested.push(item_id);
            }
        }
    }
    Ok(requested)
}

fn collect_category_blocking(
    category: String,
    level: String,
    include_sensitive_routes: bool,
    include_sensitive_addresses: bool,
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
        include_sensitive_routes,
        include_sensitive_addresses,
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
    include_sensitive_routes: bool,
    include_sensitive_addresses: bool,
) -> Result<Vec<CollectedItem>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        collect_category_blocking(
            category_id,
            collection_level,
            include_sensitive_routes,
            include_sensitive_addresses,
        )
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn export_csv(
    app: tauri::AppHandle,
    items: Vec<CollectedItem>,
) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if items.is_empty() {
            return Err("CSVに保存する調査結果がありません".to_string());
        }
        let metadata = builtin_registry().map_err(|error| error.to_string())?;
        let bytes = build_csv(&items, &metadata)?;

        let selected = app
            .dialog()
            .file()
            .add_filter("CSVファイル", &["csv"])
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app_status,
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
    fn sensitive_route_addresses_require_explicit_consent() {
        let metadata = builtin_registry().unwrap();
        let category = CategoryId::new("network").unwrap();
        let denied =
            requested_items_for_category(&metadata, &category, CollectionLevel::Full, false, false)
                .unwrap();
        assert!(
            !denied
                .iter()
                .any(|id| matches!(id.as_str(), "route_destination" | "route_next_hop"))
        );
        assert!(!denied.iter().any(|id| id.as_str() == "network_adapter_mac"));

        let allowed =
            requested_items_for_category(&metadata, &category, CollectionLevel::Full, true, false)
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
    fn address_consent_is_independent_of_route_consent() {
        let metadata = builtin_registry().unwrap();
        let category = CategoryId::new("network").unwrap();
        for level in [
            CollectionLevel::Basic,
            CollectionLevel::Standard,
            CollectionLevel::Full,
        ] {
            let denied =
                requested_items_for_category(&metadata, &category, level, true, false).unwrap();
            let allowed =
                requested_items_for_category(&metadata, &category, level, false, true).unwrap();
            for id in SENSITIVE_NETWORK_ADDRESSES {
                assert!(!denied.iter().any(|item| item.as_str() == *id));
                assert!(allowed.iter().any(|item| item.as_str() == *id));
            }
            assert!(!allowed.iter().any(|id| id.as_str() == "route_destination"));
            assert!(!allowed.iter().any(|id| id.as_str() == "route_next_hop"));
            assert!(
                !allowed
                    .iter()
                    .any(|id| id.as_str() == "network_adapter_mac")
            );
        }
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
    fn sensitive_route_consent_does_not_affect_other_categories() {
        let metadata = builtin_registry().unwrap();
        let category = CategoryId::new("cpu").unwrap();
        let normal =
            requested_items_for_category(&metadata, &category, CollectionLevel::Full, false, false)
                .unwrap();
        let with_route_consent =
            requested_items_for_category(&metadata, &category, CollectionLevel::Full, true, false)
                .unwrap();
        assert_eq!(normal, with_route_consent);
    }
}
