#[tauri::command]
fn app_status() -> String {
    let core = winview_core::core_status();
    let collectors = winview_collectors::collectors_status();
    let platform = winview_platform_windows::platform_status();
    let export = winview_export_csv::export_status();

    format!("{core} / {collectors} / {platform} / {export}")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![app_status])
        .run(tauri::generate_context!())
        .expect("WinView Toolの起動に失敗しました");
}
