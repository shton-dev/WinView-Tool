//! Windows固有Provider。Windows APIの呼び出しはこのcrateに閉じ込める。

pub mod cpu;
pub mod network;
pub mod wmi;

use std::{
    env,
    time::{SystemTime, UNIX_EPOCH},
};
use winview_core::{
    CategoryId, CollectedItem, CollectionErrorInfo, CollectionStatus, ErrorDomain, InstanceId,
    ItemId, Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderId,
    ProviderRequest, ProviderResponse, TypedValue, VersionValue,
};

pub struct WindowsSystemProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MemorySnapshot {
    total: u64,
    available: u64,
    load_percent: u32,
}

#[cfg(target_os = "windows")]
fn memory_snapshot() -> Option<MemorySnapshot> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    unsafe {
        GlobalMemoryStatusEx(&mut status).ok()?;
    }
    Some(MemorySnapshot {
        total: status.ullTotalPhys,
        available: status.ullAvailPhys,
        load_percent: status.dwMemoryLoad,
    })
}
#[cfg(not(target_os = "windows"))]
fn memory_snapshot() -> Option<MemorySnapshot> {
    None
}

#[cfg(target_os = "windows")]
fn uptime_ms() -> Option<u64> {
    use windows::Win32::System::SystemInformation::GetTickCount64;
    Some(unsafe { GetTickCount64() })
}
#[cfg(not(target_os = "windows"))]
fn uptime_ms() -> Option<u64> {
    None
}

#[derive(Debug, Clone)]
struct DriveSnapshot {
    letter: char,
    drive_type: &'static str,
    label: Option<String>,
    filesystem: Option<String>,
    total: Option<u64>,
    free: Option<u64>,
    ready: Option<bool>,
}

#[cfg(target_os = "windows")]
fn enumerate_drives() -> Vec<DriveSnapshot> {
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW,
    };
    use windows::core::PCWSTR;
    let mask = unsafe { GetLogicalDrives() };
    let mut drives = Vec::new();
    for index in 0..26u32 {
        if mask & (1u32 << index) == 0 {
            continue;
        }
        let letter = char::from(b'A' + index as u8);
        let root: Vec<u16> = format!("{letter}:\\")
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let path = PCWSTR(root.as_ptr());
        let kind = unsafe { GetDriveTypeW(path) };
        let drive_type = match kind {
            2 => "removable",
            3 => "fixed",
            4 => "network",
            5 => "optical",
            6 => "ramdisk",
            1 => "no_root",
            _ => "unknown",
        };
        // リモートドライブへのアクセスや接続確認は行わない。
        if kind == 4 || kind == 0 || kind == 1 {
            drives.push(DriveSnapshot {
                letter,
                drive_type,
                label: None,
                filesystem: None,
                total: None,
                free: None,
                ready: None,
            });
            continue;
        }
        let mut label_buf = [0u16; 261];
        let mut fs_buf = [0u16; 261];
        let volume_ok = unsafe {
            GetVolumeInformationW(
                path,
                Some(&mut label_buf),
                None,
                None,
                None,
                Some(&mut fs_buf),
            )
        }
        .is_ok();
        let label = volume_ok.then(|| {
            String::from_utf16_lossy(&label_buf)
                .trim_end_matches('\0')
                .to_string()
        });
        let filesystem = volume_ok.then(|| {
            String::from_utf16_lossy(&fs_buf)
                .trim_end_matches('\0')
                .to_string()
        });
        let (mut available_to_caller, mut total, mut total_free) = (0u64, 0u64, 0u64);
        let space_ok = unsafe {
            GetDiskFreeSpaceExW(
                path,
                Some(&mut available_to_caller as *mut u64),
                Some(&mut total as *mut u64),
                Some(&mut total_free as *mut u64),
            )
        }
        .is_ok();
        drives.push(DriveSnapshot {
            letter,
            drive_type,
            label,
            filesystem,
            // クォータ適用時のユーザー向け容量とボリューム全体の空き容量を混同しない。
            total: space_ok.then_some(total),
            free: space_ok.then_some(available_to_caller),
            ready: Some(volume_ok || space_ok),
        });
    }
    drives
}
#[cfg(not(target_os = "windows"))]
fn enumerate_drives() -> Vec<DriveSnapshot> {
    Vec::new()
}

#[cfg(target_os = "windows")]
fn registry_string(subkey: windows::core::PCWSTR, value: windows::core::PCWSTR) -> Option<String> {
    use windows::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW},
    };
    let mut buffer = [0u16; 512];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey,
            value,
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    let units = (bytes as usize / 2).saturating_sub(1).min(buffer.len());
    let text = String::from_utf16_lossy(&buffer[..units])
        .trim()
        .to_string();
    (!text.is_empty()).then_some(text)
}
#[cfg(not(target_os = "windows"))]
fn registry_string(_: (), _: ()) -> Option<String> {
    None
}

#[cfg(target_os = "windows")]
fn registry_dword(subkey: windows::core::PCWSTR, value: windows::core::PCWSTR) -> Option<u32> {
    use windows::Win32::{
        Foundation::ERROR_SUCCESS,
        System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW},
    };
    let mut data = 0u32;
    let mut bytes = std::mem::size_of::<u32>() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            subkey,
            value,
            RRF_RT_REG_DWORD,
            None,
            Some((&mut data as *mut u32).cast()),
            Some(&mut bytes),
        )
    };
    (result == ERROR_SUCCESS && bytes == 4).then_some(data)
}

#[cfg(target_os = "windows")]
struct OsSnapshot {
    product_name: Option<String>,
    edition: Option<String>,
    current_version: Option<String>,
    build: Option<u64>,
    revision: Option<u64>,
    install_date: Option<u64>,
}
#[cfg(target_os = "windows")]
fn os_snapshot() -> OsSnapshot {
    use windows::core::w;
    const KEY: &str = "SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion";
    let _ = KEY;
    let subkey = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");
    OsSnapshot {
        product_name: registry_string(subkey, w!("ProductName")),
        edition: registry_string(subkey, w!("EditionID")),
        current_version: registry_string(subkey, w!("CurrentVersion")),
        build: registry_string(subkey, w!("CurrentBuildNumber"))
            .and_then(|v| v.parse::<u64>().ok()),
        revision: registry_dword(subkey, w!("UBR")).map(u64::from),
        install_date: registry_dword(subkey, w!("InstallDate")).map(u64::from),
    }
}

#[cfg(target_os = "windows")]
#[derive(Debug, Clone)]
struct PowerSnapshot {
    source: Option<String>,
    battery_present: Option<bool>,
}

#[cfg(target_os = "windows")]
fn power_snapshot() -> Option<PowerSnapshot> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut status = SYSTEM_POWER_STATUS::default();
    unsafe {
        GetSystemPowerStatus(&mut status).ok()?;
    }
    let source = match status.ACLineStatus {
        0 => Some("battery".to_string()),
        1 => Some("ac".to_string()),
        _ => None,
    };
    let battery_present = match status.BatteryFlag {
        255 => None,
        flag if flag & 128 != 0 => Some(false),
        _ => Some(true),
    };
    Some(PowerSnapshot {
        source,
        battery_present,
    })
}

#[cfg(target_os = "windows")]
fn boot_mode() -> Option<String> {
    use windows::Win32::System::SystemInformation::{
        FIRMWARE_TYPE, FirmwareTypeBios, FirmwareTypeUefi, GetFirmwareType,
    };
    let mut firmware = FIRMWARE_TYPE::default();
    unsafe { GetFirmwareType(&mut firmware) }.ok()?;
    if firmware == FirmwareTypeBios {
        Some("bios".into())
    } else if firmware == FirmwareTypeUefi {
        Some("uefi".into())
    } else {
        None
    }
}

impl WindowsSystemProvider {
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
        let hour = day_seconds / 3_600;
        let minute = (day_seconds % 3_600) / 60;
        let second = day_seconds % 60;
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
    }

    fn make_item(
        id: &str,
        value: Option<TypedValue>,
        instance: Option<InstanceId>,
        provider: &ProviderId,
        at: &str,
    ) -> CollectedItem {
        let (status, error) = if value.is_some() {
            (CollectionStatus::Success, None)
        } else {
            (
                CollectionStatus::Unavailable,
                Some(CollectionErrorInfo {
                    code: "VALUE_UNAVAILABLE".into(),
                    domain: ErrorDomain::Internal,
                    message_key: "collection.value_unavailable".into(),
                    detail: None,
                    retryable: false,
                }),
            )
        };
        CollectedItem {
            category_id: CategoryId::new("pc").unwrap(),
            item_id: ItemId::new(id).unwrap(),
            instance_id: instance,
            value,
            status,
            source: provider.clone(),
            collected_at: at.to_string(),
            duration_ms: None,
            error,
        }
    }
}

impl Provider for WindowsSystemProvider {
    fn id(&self) -> ProviderId {
        ProviderId::new("windows_system").expect("static provider id")
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_items: [
                "os_name",
                "os_edition",
                "os_version",
                "os_build",
                "os_build_revision",
                "os_install_date",
                "os_last_boot",
                "os_architecture",
                "computer_name",
                "power_source",
                "battery_present",
                "system_boot_mode",
                "system_processor_count",
                "os_uptime",
                "memory_total",
                "memory_available",
                "memory_used",
                "memory_load",
                "drive_letter",
                "drive_label",
                "drive_type",
                "drive_filesystem",
                "drive_total",
                "drive_free",
                "drive_used",
                "drive_usage",
                "drive_ready",
            ]
            .into_iter()
            .map(|id| ItemId::new(id).unwrap())
            .collect(),
            requires_elevation: false,
            requires_service: None,
        }
    }

    fn collect(
        &self,
        request: &ProviderRequest,
        _context: &ProviderContext,
    ) -> Result<ProviderResponse, ProviderError> {
        let provider = self.id();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let at = Self::format_timestamp(now);
        let computer_name = env::var("COMPUTERNAME")
            .ok()
            .filter(|s| !s.trim().is_empty());
        let memory = memory_snapshot();
        let uptime = uptime_ms();
        #[cfg(target_os = "windows")]
        let power = power_snapshot();
        #[cfg(target_os = "windows")]
        let boot_mode = boot_mode();

        #[cfg(target_os = "windows")]
        let os = os_snapshot();
        let need_drives = request
            .item_ids
            .iter()
            .any(|id| id.as_str().starts_with("drive_"));
        let drives = if need_drives {
            enumerate_drives()
        } else {
            Vec::new()
        };
        let mut items = Vec::with_capacity(request.item_ids.len() + drives.len());

        for item_id in &request.item_ids {
            let id = item_id.as_str();
            if id.starts_with("drive_") {
                if drives.is_empty() {
                    items.push(Self::make_item(id, None, None, &provider, &at));
                }
                for drive in &drives {
                    let instance =
                        InstanceId::new(drive.letter.to_ascii_lowercase().to_string()).unwrap();
                    let value = match id {
                        "drive_letter" => Some(TypedValue::String(format!("{}:", drive.letter))),
                        "drive_label" => drive.label.clone().map(TypedValue::String),
                        "drive_type" => Some(TypedValue::String(drive.drive_type.into())),
                        "drive_filesystem" => drive.filesystem.clone().map(TypedValue::String),
                        "drive_total" => drive.total.map(TypedValue::Bytes),
                        "drive_free" => drive.free.map(TypedValue::Bytes),
                        "drive_used" => drive
                            .total
                            .zip(drive.free)
                            .and_then(|(t, f)| t.checked_sub(f))
                            .map(TypedValue::Bytes),
                        "drive_usage" => drive
                            .total
                            .zip(drive.free)
                            .filter(|(t, f)| *t > 0 && f <= t)
                            .map(|(t, f)| TypedValue::Float64((t - f) as f64 / t as f64 * 100.0)),
                        "drive_ready" => drive.ready.map(TypedValue::Boolean),
                        _ => return Err(ProviderError::Unsupported),
                    };
                    items.push(Self::make_item(id, value, Some(instance), &provider, &at));
                }
                continue;
            }

            let value = match id {
                "os_name" => {
                    #[cfg(target_os = "windows")]
                    {
                        os.product_name.clone().map(TypedValue::String)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "os_edition" => {
                    #[cfg(target_os = "windows")]
                    {
                        os.edition.clone().map(TypedValue::String)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "os_version" => {
                    #[cfg(target_os = "windows")]
                    {
                        os.current_version
                            .as_ref()
                            .zip(os.build)
                            .and_then(|(v, b)| {
                                let mut parts: Vec<u64> =
                                    v.split('.').filter_map(|p| p.parse().ok()).collect();
                                parts.push(b);
                                (!parts.is_empty()).then(|| {
                                    TypedValue::Version(VersionValue {
                                        display: parts
                                            .iter()
                                            .map(u64::to_string)
                                            .collect::<Vec<_>>()
                                            .join("."),
                                        parts,
                                    })
                                })
                            })
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "os_build" => {
                    #[cfg(target_os = "windows")]
                    {
                        os.build.map(TypedValue::UInt64)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "os_build_revision" => {
                    #[cfg(target_os = "windows")]
                    {
                        os.revision.map(TypedValue::UInt64)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "os_install_date" => {
                    #[cfg(target_os = "windows")]
                    {
                        os.install_date
                            .map(|seconds| TypedValue::DateTime(Self::format_timestamp(seconds)))
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "os_last_boot" => uptime.map(|ms| {
                    TypedValue::DateTime(Self::format_timestamp(now.saturating_sub(ms / 1000)))
                }),
                "os_architecture" => Some(TypedValue::String(env::consts::ARCH.into())),
                "power_source" => {
                    #[cfg(target_os = "windows")]
                    {
                        power
                            .as_ref()
                            .and_then(|p| p.source.clone())
                            .map(TypedValue::String)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "battery_present" => {
                    #[cfg(target_os = "windows")]
                    {
                        power
                            .as_ref()
                            .and_then(|p| p.battery_present)
                            .map(TypedValue::Boolean)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }
                "system_boot_mode" => {
                    #[cfg(target_os = "windows")]
                    {
                        boot_mode.clone().map(TypedValue::String)
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        None
                    }
                }

                "computer_name" => computer_name.clone().map(TypedValue::String),
                "system_processor_count" => std::thread::available_parallelism()
                    .ok()
                    .map(|count| TypedValue::UInt64(count.get() as u64)),
                "os_uptime" => uptime.map(TypedValue::DurationMs),
                "memory_total" => memory.map(|m| TypedValue::Bytes(m.total)),
                "memory_available" => memory.map(|m| TypedValue::Bytes(m.available)),
                "memory_used" => {
                    memory.map(|m| TypedValue::Bytes(m.total.saturating_sub(m.available)))
                }
                "memory_load" => memory.map(|m| TypedValue::Float64(f64::from(m.load_percent))),
                _ => return Err(ProviderError::Unsupported),
            };
            items.push(Self::make_item(id, value, None, &provider, &at));
        }
        Ok(ProviderResponse { items })
    }
}

#[cfg(target_os = "windows")]
pub fn platform_status() -> &'static str {
    "Windows Platform ready"
}
#[cfg(not(target_os = "windows"))]
pub fn platform_status() -> &'static str {
    "Windows専用機能はこのOSでは利用できません"
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unix_timestamp_conversion_is_stable() {
        assert_eq!(
            WindowsSystemProvider::format_timestamp(0),
            "1970-01-01T00:00:00Z"
        );
    }

    #[test]
    fn provider_returns_only_requested_values() {
        let provider = WindowsSystemProvider;
        let response = provider
            .collect(
                &ProviderRequest {
                    item_ids: vec![ItemId::new("os_architecture").unwrap()],
                },
                &ProviderContext::default(),
            )
            .unwrap();
        assert_eq!(response.items.len(), 1);
        assert_eq!(response.items[0].item_id.as_str(), "os_architecture");
    }

    #[test]
    fn memory_snapshot_values_are_internally_consistent_when_available() {
        if let Some(memory) = memory_snapshot() {
            assert!(memory.total > 0);
            assert!(memory.available <= memory.total);
            assert!(memory.load_percent <= 100);
        }
    }
}
