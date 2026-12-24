use std::sync::Arc;
use winview_core::{
    builtin_registry, CategoryId, CollectionLevel, CollectionSession, CollectedItem, Collector,
    ItemId, ProviderContext, ProviderRegistry,
};
use winview_collectors::{cpu::CpuCollector, pc::PcCollector};
use winview_platform_windows::{
    cpu::CpuWmiProvider, wmi::WmiHardwareProvider, WindowsSystemProvider,
};

#[tauri::command]
fn app_status() -> String {
    let core = winview_core::core_status();
    let collectors = winview_collectors::collectors_status();
    let platform = winview_platform_windows::platform_status();
    let export = winview_export_csv::export_status();
    format!("{core} / {collectors} / {platform} / {export}")
}

fn collect_category_blocking(category: String, level: String) -> Result<Vec<CollectedItem>, String> {
    let category_id = CategoryId::new(category.clone()).map_err(|error| error.to_string())?;
    let collection_level = match level.as_str() {
        "basic" => CollectionLevel::Basic,
        "standard" => CollectionLevel::Standard,
        "full" => CollectionLevel::Full,
        _ => return Err(format!("未対応の調査レベルです: {level}")),
    };
    let metadata = builtin_registry().map_err(|error| error.to_string())?;
    let requested: Vec<ItemId> = metadata.items_for_level(collection_level)
        .filter(|definition| definition.category_id == category_id)
        .map(|definition| definition.id.clone())
        .collect();
    let mut providers = ProviderRegistry::default();
    providers.register(Arc::new(WindowsSystemProvider)).map_err(|error| error.to_string())?;
    providers.register(Arc::new(WmiHardwareProvider)).map_err(|error| error.to_string())?;
    providers.register(Arc::new(CpuWmiProvider)).map_err(|error| error.to_string())?;

    let context = ProviderContext::default();
    let items = match category.as_str() {
        "pc" => PcCollector::new().with_requested_items(&requested).collect(&context, &providers),
        "cpu" => CpuCollector::new().with_requested_items(&requested).collect(&context, &providers),
        _ => return Err(format!("未対応の調査カテゴリです: {category}")),
    }.map_err(|error| error.to_string())?;

    let validated = items.into_iter().map(|item| {
        let definition = metadata.item(&item.item_id).cloned()
            .ok_or_else(|| format!("取得項目のメタデータがありません: {}", item.item_id))?;
        Ok((item, definition))
    }).collect::<Result<Vec<_>, String>>()?;

    let mut session = CollectionSession::new();
    session.replace_category(&category_id, validated).map_err(|error| error.to_string())?;
    Ok(session.all().cloned().collect())
}

#[tauri::command]
async fn collect_category(category_id: String, collection_level: String) -> Result<Vec<CollectedItem>, String> {
    tauri::async_runtime::spawn_blocking(move || collect_category_blocking(category_id, collection_level))
        .await
        .map_err(|error| error.to_string())?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_status, collect_category])
        .run(tauri::generate_context!())
        .expect("WinView Toolの起動に失敗しました");
}
