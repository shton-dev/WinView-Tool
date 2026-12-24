//! Windows固有APIの実装を集約する。
//! Windows APIの呼び出しはこのcrateのProvider内に閉じ込める。

#[cfg(target_os = "windows")]
pub fn platform_status() -> &'static str {
    "Windows Platform ready"
}

#[cfg(not(target_os = "windows"))]
pub fn platform_status() -> &'static str {
    "Windows専用機能はこのOSでは利用できません"
}
