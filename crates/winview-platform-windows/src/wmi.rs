//! WMI専用Provider。COM接続・クエリ・型変換を他Providerから分離する。
use std::time::{SystemTime, UNIX_EPOCH};
use winview_core::{
    CategoryId, CollectedItem, CollectionErrorInfo, CollectionStatus, ErrorDomain, InstanceId,
    ItemId, Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderId,
    ProviderRequest, ProviderResponse, TypedValue,
};

pub struct WmiHardwareProvider;
const ITEMS: &[&str] = &[
    "manufacturer",
    "model",
    "system_type",
    "bios_manufacturer",
    "bios_version",
    "bios_release_date",
    "display_name",
    "display_resolution",
    "display_refresh_rate",
    "display_adapter",
    "gpu_name",
    "gpu_vendor",
    "gpu_driver_version",
    "battery_status",
    "battery_percent",
    "battery_full_capacity",
    "battery_design_capacity",
    "system_hypervisor",
];

#[cfg(target_os = "windows")]
mod windows_impl {
    use serde::Deserialize;
    use wmi::WMIConnection;

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct ComputerSystemRecord {
        pub manufacturer: Option<String>,
        pub model: Option<String>,
        pub system_type: Option<String>,
        pub hypervisor_present: Option<bool>,
    }
    #[derive(Debug, Deserialize)]
    pub struct BiosRecord {
        #[serde(rename = "Manufacturer")]
        pub manufacturer: Option<String>,
        #[serde(rename = "SMBIOSBIOSVersion")]
        pub smbios_bios_version: Option<String>,
        #[serde(rename = "ReleaseDate")]
        pub release_date: Option<String>,
    }
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct VideoControllerRecord {
        pub name: Option<String>,
        pub adapter_compatibility: Option<String>,
        pub driver_version: Option<String>,
    }
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct DesktopMonitorRecord {
        pub name: Option<String>,
    }
    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct BatteryRecord {
        pub battery_status: Option<u16>,
        pub estimated_charge_remaining: Option<u16>,
        pub design_capacity: Option<u32>,
        pub full_charge_capacity: Option<u32>,
    }

    pub fn collect_system(con: &WMIConnection) -> Result<Option<ComputerSystemRecord>, String> {
        con.raw_query::<ComputerSystemRecord>(
            "SELECT Manufacturer, Model, SystemType, HypervisorPresent FROM Win32_ComputerSystem",
        )
        .map(|mut rows| rows.pop())
        .map_err(|e| e.to_string())
    }
    pub fn collect_bios(con: &WMIConnection) -> Result<Option<BiosRecord>, String> {
        con.raw_query::<BiosRecord>(
            "SELECT Manufacturer, SMBIOSBIOSVersion, ReleaseDate FROM Win32_BIOS",
        )
        .map(|mut rows| rows.pop())
        .map_err(|e| e.to_string())
    }
    pub fn collect_video(con: &WMIConnection) -> Result<Vec<VideoControllerRecord>, String> {
        con.raw_query::<VideoControllerRecord>(
            "SELECT Name, AdapterCompatibility, DriverVersion FROM Win32_VideoController"
        ).map_err(|e| e.to_string())
    }
    pub fn collect_monitors(con: &WMIConnection) -> Result<Vec<DesktopMonitorRecord>, String> {
        con.raw_query::<DesktopMonitorRecord>(
            "SELECT Name FROM Win32_DesktopMonitor",
        )
        .map_err(|e| e.to_string())
    }
    pub struct DisplayMode {
        pub index: u32,
        pub mode: Option<(u32, u32, u32)>,
    }

    pub fn collect_display_modes() -> Vec<DisplayMode> {
        use windows::Win32::Graphics::Gdi::{
            DEVMODEW, DISPLAY_DEVICEW, ENUM_CURRENT_SETTINGS, EnumDisplayDevicesW,
            EnumDisplaySettingsW,
        };
        use windows::core::PCWSTR;

        let mut modes = Vec::new();
        for index in 0..u32::MAX {
            let mut device = DISPLAY_DEVICEW {
                cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32,
                ..Default::default()
            };
            if !unsafe { EnumDisplayDevicesW(PCWSTR::null(), index, &mut device, 0) }.as_bool() {
                break;
            }
            // DISPLAY_DEVICE_ATTACHED_TO_DESKTOP
            if device.StateFlags & 1 == 0 {
                continue;
            }
            let mut mode = DEVMODEW {
                dmSize: std::mem::size_of::<DEVMODEW>() as u16,
                ..Default::default()
            };
            let ok = unsafe {
                EnumDisplaySettingsW(
                    PCWSTR(device.DeviceName.as_ptr()),
                    ENUM_CURRENT_SETTINGS,
                    &mut mode,
                )
            }
            .as_bool();
            modes.push(DisplayMode {
                index,
                mode: ok.then_some((mode.dmPelsWidth, mode.dmPelsHeight, mode.dmDisplayFrequency)),
            });
        }
        modes
    }

    pub fn collect_batteries(con: &WMIConnection) -> Result<Vec<BatteryRecord>, String> {
        con.raw_query::<BatteryRecord>(
            "SELECT BatteryStatus, EstimatedChargeRemaining, DesignCapacity, FullChargeCapacity FROM Win32_Battery"
        ).map_err(|e| e.to_string())
    }
}

impl WmiHardwareProvider {
    fn format_timestamp(seconds: u64) -> String {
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
        year += if month <= 2 { 1 } else { 0 };
        format!(
            "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            day_seconds / 3600,
            (day_seconds % 3600) / 60,
            day_seconds % 60
        )
    }
    pub(crate) fn parse_dmtf_datetime(value: &str) -> Option<String> {
        let bytes = value.as_bytes();
        if bytes.len() != 25
            || bytes[14] != b'.'
            || !matches!(bytes[21], b'+' | b'-')
            || !bytes[0..14].iter().all(u8::is_ascii_digit)
            || !bytes[15..21].iter().all(u8::is_ascii_digit)
            || !bytes[22..25].iter().all(u8::is_ascii_digit)
        {
            return None;
        }

        let number = |range: std::ops::Range<usize>| {
            std::str::from_utf8(&bytes[range]).ok()?.parse::<i64>().ok()
        };
        let (year, month, day, hour, minute, second, offset) = (
            number(0..4)?,
            number(4..6)?,
            number(6..8)?,
            number(8..10)?,
            number(10..12)?,
            number(12..14)?,
            number(22..25)?,
        );

        if year == 0
            || !(1..=12).contains(&month)
            || hour > 23
            || minute > 59
            || second > 59
            || offset > 999
        {
            return None;
        }

        let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days_in_month = match month {
            2 if leap_year => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        if !(1..=days_in_month).contains(&day) {
            return None;
        }

        let adjusted_year = year - i64::from(month <= 2);
        let era = if adjusted_year >= 0 {
            adjusted_year
        } else {
            adjusted_year - 399
        } / 400;
        let year_of_era = adjusted_year - era * 400;
        let adjusted_month = month + if month > 2 { -3 } else { 9 };
        let day_of_year = (153 * adjusted_month + 2) / 5 + day - 1;
        let days = era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100
            + day_of_year
            - 719_468;
        let local_seconds = days * 86_400 + hour * 3_600 + minute * 60 + second;
        let signed_offset = if bytes[21] == b'+' { offset } else { -offset };
        let utc_seconds = local_seconds - signed_offset * 60;
        if utc_seconds < 0 {
            return None;
        }

        let timestamp = Self::format_timestamp(utc_seconds as u64);
        let fraction = &value[15..21];
        if fraction == "000000" {
            Some(timestamp)
        } else {
            Some(format!("{}.{fraction}Z", &timestamp[..19]))
        }
    }

    fn item(
        id: &str,
        instance: Option<InstanceId>,
        value: Option<TypedValue>,
        detail: Option<String>,
        provider: &ProviderId,
        at: &str,
    ) -> CollectedItem {
        let (status, error) = match (&value, detail) {
            (Some(_), _) => (CollectionStatus::Success, None),
            (None, Some(detail)) => (
                CollectionStatus::Error,
                Some(CollectionErrorInfo {
                    code: "WMI_QUERY_FAILED".into(),
                    domain: ErrorDomain::Wmi,
                    message_key: "collection.wmi_query_failed".into(),
                    detail: Some(detail),
                    retryable: true,
                }),
            ),
            (None, None) => (
                CollectionStatus::NotPresent,
                Some(CollectionErrorInfo {
                    code: "WMI_VALUE_NOT_PRESENT".into(),
                    domain: ErrorDomain::Wmi,
                    message_key: "collection.wmi_value_not_present".into(),
                    detail: None,
                    retryable: false,
                }),
            ),
        };
        CollectedItem {
            category_id: CategoryId::new("pc").unwrap(),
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
    fn battery_status(code: u16) -> &'static str {
        match code {
            1 => "other",
            2 => "unknown",
            3 => "fully_charged",
            4 => "low",
            5 => "critical",
            6 => "charging",
            7 => "charging_high",
            8 => "charging_low",
            9 => "charging_critical",
            10 => "undefined",
            11 => "partially_charged",
            _ => "unknown",
        }
    }
    fn now() -> String {
        let sec = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Self::format_timestamp(sec)
    }
}
impl Provider for WmiHardwareProvider {
    fn id(&self) -> ProviderId {
        ProviderId::new("wmi_hardware").expect("static provider id")
    }
    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_items: ITEMS.iter().map(|s| ItemId::new(*s).unwrap()).collect(),
            requires_elevation: false,
            requires_service: None,
        }
    }
    fn collect(
        &self,
        request: &ProviderRequest,
        _: &ProviderContext,
    ) -> Result<ProviderResponse, ProviderError> {
        if request
            .item_ids
            .iter()
            .any(|id| !ITEMS.contains(&id.as_str()))
        {
            return Err(ProviderError::Unsupported);
        }
        let wants = |keys: &[&str]| {
            request
                .item_ids
                .iter()
                .any(|id| keys.contains(&id.as_str()))
        };
        let need_sys = wants(&["manufacturer", "model", "system_type", "system_hypervisor"]);
        let need_bios = wants(&["bios_manufacturer", "bios_version", "bios_release_date"]);
        let need_video = wants(&[
            "display_adapter",
            "gpu_name",
            "gpu_vendor",
            "gpu_driver_version",
        ]);
        let need_monitors = wants(&["display_name"]);
        let need_battery = wants(&[
            "battery_status",
            "battery_percent",
            "battery_full_capacity",
            "battery_design_capacity",
        ]);
        let mut errors = std::collections::BTreeMap::<&str, String>::new();
        #[cfg(target_os = "windows")]
        let (system, bios, videos, monitors, batteries) = {
            if !need_sys && !need_bios && !need_video && !need_monitors && !need_battery {
                (None, None, Vec::new(), Vec::new(), Vec::new())
            } else {
                match wmi::WMIConnection::new() {
                    Err(e) => {
                        let msg = e.to_string();
                        for (needed, key) in [
                            (need_sys, "system"),
                            (need_bios, "bios"),
                            (need_video, "video"),
                            (need_monitors, "monitor"),
                            (need_battery, "battery"),
                        ] {
                            if needed {
                                errors.insert(key, msg.clone());
                            }
                        }
                        (None, None, Vec::new(), Vec::new(), Vec::new())
                    }
                    Ok(con) => {
                        let system = if need_sys {
                            match windows_impl::collect_system(&con) {
                                Ok(v) => v,
                                Err(e) => {
                                    errors.insert("system", e);
                                    None
                                }
                            }
                        } else {
                            None
                        };
                        let bios = if need_bios {
                            match windows_impl::collect_bios(&con) {
                                Ok(v) => v,
                                Err(e) => {
                                    errors.insert("bios", e);
                                    None
                                }
                            }
                        } else {
                            None
                        };
                        let videos = if need_video {
                            match windows_impl::collect_video(&con) {
                                Ok(v) => v,
                                Err(e) => {
                                    errors.insert("video", e);
                                    Vec::new()
                                }
                            }
                        } else {
                            Vec::new()
                        };
                        let monitors = if need_monitors {
                            match windows_impl::collect_monitors(&con) {
                                Ok(v) => v,
                                Err(e) => {
                                    errors.insert("monitor", e);
                                    Vec::new()
                                }
                            }
                        } else {
                            Vec::new()
                        };
                        let batteries = if need_battery {
                            match windows_impl::collect_batteries(&con) {
                                Ok(v) => v,
                                Err(e) => {
                                    errors.insert("battery", e);
                                    Vec::new()
                                }
                            }
                        } else {
                            Vec::new()
                        };
                        (system, bios, videos, monitors, batteries)
                    }
                }
            }
        };
        #[cfg(not(target_os = "windows"))]
        let (system, bios, videos, monitors, batteries): (
            Option<()>,
            Option<()>,
            Vec<()>,
            Vec<()>,
            Vec<()>,
        ) = {
            for (needed, key) in [
                (need_sys, "system"),
                (need_bios, "bios"),
                (need_video, "video"),
                (need_monitors, "monitor"),
                (need_battery, "battery"),
            ] {
                if needed {
                    errors.insert(key, "WMIはWindowsでのみ利用できます".into());
                }
            }
            (None, None, Vec::new(), Vec::new(), Vec::new())
        };
        #[cfg(target_os = "windows")]
        let display_modes = if wants(&["display_resolution", "display_refresh_rate"]) {
            windows_impl::collect_display_modes()
        } else {
            Vec::new()
        };
        let at = Self::now();
        let provider = self.id();
        let mut items = Vec::new();
        for id in &request.item_ids {
            let key = id.as_str();
            match key {
                "manufacturer" | "model" | "system_type" | "system_hypervisor" => {
                    #[cfg(target_os = "windows")]
                    let value = system.as_ref().and_then(|r| match key {
                        "manufacturer" => r.manufacturer.clone().map(TypedValue::String),
                        "model" => r.model.clone().map(TypedValue::String),
                        "system_type" => r.system_type.clone().map(TypedValue::String),
                        "system_hypervisor" => r.hypervisor_present.map(TypedValue::Boolean),
                        _ => None,
                    });
                    #[cfg(not(target_os = "windows"))]
                    let value: Option<TypedValue> = None;
                    items.push(Self::item(
                        key,
                        None,
                        value,
                        errors.get("system").cloned(),
                        &provider,
                        &at,
                    ));
                }
                "bios_manufacturer" | "bios_version" | "bios_release_date" => {
                    #[cfg(target_os = "windows")]
                    let value = bios.as_ref().and_then(|r| match key {
                        "bios_manufacturer" => r.manufacturer.clone().map(TypedValue::String),
                        "bios_version" => r.smbios_bios_version.clone().map(TypedValue::String),
                        "bios_release_date" => r
                            .release_date
                            .as_deref()
                            .and_then(Self::parse_dmtf_datetime)
                            .map(TypedValue::DateTime),
                        _ => None,
                    });
                    #[cfg(not(target_os = "windows"))]
                    let value: Option<TypedValue> = None;
                    items.push(Self::item(
                        key,
                        None,
                        value,
                        errors.get("bios").cloned(),
                        &provider,
                        &at,
                    ));
                }
                "display_name" => {
                    #[cfg(target_os = "windows")]
                    if monitors.is_empty() {
                        items.push(Self::item(
                            key,
                            None,
                            None,
                            errors.get("monitor").cloned(),
                            &provider,
                            &at,
                        ));
                    } else {
                        for (index, row) in monitors.iter().enumerate() {
                            items.push(Self::item(
                                key,
                                Some(InstanceId::new(format!("monitor_{index}")).unwrap()),
                                row.name.clone().map(TypedValue::String),
                                errors.get("monitor").cloned(),
                                &provider,
                                &at,
                            ));
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    items.push(Self::item(
                        key,
                        None,
                        None,
                        errors.get("monitor").cloned(),
                        &provider,
                        &at,
                    ));
                }
                "display_resolution" | "display_refresh_rate" => {
                    #[cfg(target_os = "windows")]
                    if display_modes.is_empty() {
                        items.push(Self::item(key, None, None, None, &provider, &at));
                    } else {
                        for row in &display_modes {
                            let value = row.mode.and_then(|(width, height, hz)| {
                                if key == "display_resolution" && width > 0 && height > 0 {
                                    Some(TypedValue::String(format!("{width}x{height}")))
                                } else if key == "display_refresh_rate" && hz > 1 {
                                    Some(TypedValue::Float64(f64::from(hz)))
                                } else {
                                    None
                                }
                            });
                            let detail = value.is_none().then(|| {
                                "現在のディスプレイ設定を取得できませんでした".into()
                            });
                            let mut item = Self::item(
                                key,
                                Some(InstanceId::new(format!("display_{}", row.index)).unwrap()),
                                value,
                                detail,
                                &provider,
                                &at,
                            );
                            if let Some(error) = item.error.as_mut() {
                                error.domain = ErrorDomain::Win32;
                                error.code = "DISPLAY_MODE_UNAVAILABLE".into();
                                error.message_key = "collection.display_mode_unavailable".into();
                            }
                            items.push(item);
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    items.push(Self::item(
                        key,
                        None,
                        None,
                        Some("Windowsでのみ利用できます".into()),
                        &provider,
                        &at,
                    ));
                }
                "display_adapter"
                | "gpu_name"
                | "gpu_vendor"
                | "gpu_driver_version" => {
                    #[cfg(target_os = "windows")]
                    if videos.is_empty() {
                        items.push(Self::item(
                            key,
                            None,
                            None,
                            errors.get("video").cloned(),
                            &provider,
                            &at,
                        ));
                    } else {
                        for (index, row) in videos.iter().enumerate() {
                            let value = match key {
                                "display_adapter" | "gpu_name" => {
                                    row.name.clone().map(TypedValue::String)
                                }
                                "gpu_vendor" => {
                                    row.adapter_compatibility.clone().map(TypedValue::String)
                                }
                                "gpu_driver_version" => {
                                    row.driver_version.clone().map(TypedValue::String)
                                }
                                _ => None,
                            };
                            items.push(Self::item(
                                key,
                                Some(InstanceId::new(format!("gpu_{index}")).unwrap()),
                                value,
                                errors.get("video").cloned(),
                                &provider,
                                &at,
                            ));
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    items.push(Self::item(
                        key,
                        None,
                        None,
                        errors.get("video").cloned(),
                        &provider,
                        &at,
                    ));
                }
                "battery_status"
                | "battery_percent"
                | "battery_full_capacity"
                | "battery_design_capacity" => {
                    #[cfg(target_os = "windows")]
                    if batteries.is_empty() {
                        items.push(Self::item(
                            key,
                            None,
                            None,
                            errors.get("battery").cloned(),
                            &provider,
                            &at,
                        ));
                    } else {
                        for (index, row) in batteries.iter().enumerate() {
                            let value = match key {
                                "battery_status" => row
                                    .battery_status
                                    .map(|v| TypedValue::String(Self::battery_status(v).into())),
                                "battery_percent" => row
                                    .estimated_charge_remaining
                                    .filter(|v| *v <= 100)
                                    .map(|v| TypedValue::Float64(f64::from(v))),
                                "battery_full_capacity" => row
                                    .full_charge_capacity
                                    .map(|v| TypedValue::UInt64(u64::from(v))),
                                "battery_design_capacity" => row
                                    .design_capacity
                                    .map(|v| TypedValue::UInt64(u64::from(v))),
                                _ => None,
                            };
                            items.push(Self::item(
                                key,
                                Some(InstanceId::new(format!("battery_{index}")).unwrap()),
                                value,
                                errors.get("battery").cloned(),
                                &provider,
                                &at,
                            ));
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    items.push(Self::item(
                        key,
                        None,
                        None,
                        errors.get("battery").cloned(),
                        &provider,
                        &at,
                    ));
                }
                _ => return Err(ProviderError::Unsupported),
            }
        }
        Ok(ProviderResponse { items })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_dmtf_datetime_with_utc_offset() {
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20240102123456.000000+000"),
            Some("2024-01-02T12:34:56Z".into())
        );
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20240102123456.000000+060"),
            Some("2024-01-02T11:34:56Z".into())
        );
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20240102123456.123456+000"),
            Some("2024-01-02T12:34:56.123456Z".into())
        );
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20240229000000.000000+000"),
            Some("2024-02-29T00:00:00Z".into())
        );
    }
    #[test]
    fn rejects_invalid_dmtf_datetime() {
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("**************.******+***"),
            None
        );
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20240102123456.000000+9999"),
            None
        );
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20240230000000.000000+000"),
            None
        );
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20240102123456.00x000+000"),
            None
        );
        assert_eq!(
            WmiHardwareProvider::parse_dmtf_datetime("20230229000000.000000+000"),
            None
        );
    }
    #[test]
    fn battery_status_codes_have_stable_labels() {
        assert_eq!(WmiHardwareProvider::battery_status(3), "fully_charged");
        assert_eq!(WmiHardwareProvider::battery_status(6), "charging");
    }
}
