//! Windows固有Provider。Windows APIの呼び出しはこのcrateに閉じ込める。

use std::{env, time::{SystemTime, UNIX_EPOCH}};
use winview_core::{
    CategoryId, CollectionErrorInfo, CollectionStatus, CollectedItem, ErrorDomain, ItemId,
    Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderId,
    ProviderRequest, ProviderResponse, TypedValue,
};

pub struct WindowsSystemProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MemorySnapshot { total: u64, available: u64, load_percent: u32 }

#[cfg(target_os = "windows")]
fn memory_snapshot() -> Option<MemorySnapshot> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut status = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // GlobalMemoryStatusEx only writes to the caller-provided structure.
    unsafe { GlobalMemoryStatusEx(&mut status).ok()?; }
    Some(MemorySnapshot {
        total: status.ullTotalPhys,
        available: status.ullAvailPhys,
        load_percent: status.dwMemoryLoad,
    })
}

#[cfg(not(target_os = "windows"))]
fn memory_snapshot() -> Option<MemorySnapshot> { None }

#[cfg(target_os = "windows")]
fn uptime_ms() -> Option<u64> {
    use windows::Win32::System::SystemInformation::GetTickCount64;
    Some(unsafe { GetTickCount64() })
}

#[cfg(not(target_os = "windows"))]
fn uptime_ms() -> Option<u64> { None }

impl WindowsSystemProvider {
    fn timestamp_utc() -> String {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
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

    fn make_item(id: &str, value: Option<TypedValue>, provider: &ProviderId, at: &str) -> CollectedItem {
        let (status, error) = if value.is_some() { (CollectionStatus::Success, None) } else {
            (CollectionStatus::Unavailable, Some(CollectionErrorInfo {
                code: "VALUE_UNAVAILABLE".into(), domain: ErrorDomain::Internal,
                message_key: "collection.value_unavailable".into(), detail: None, retryable: false,
            }))
        };
        CollectedItem {
            category_id: CategoryId::new("pc").unwrap(), item_id: ItemId::new(id).unwrap(),
            instance_id: None, value, status, source: provider.clone(),
            collected_at: at.to_string(), duration_ms: None, error,
        }
    }
}

impl Provider for WindowsSystemProvider {
    fn id(&self) -> ProviderId { ProviderId::new("windows_system").expect("static provider id") }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_items: [
                "os_name", "os_architecture", "computer_name", "system_processor_count",
                "os_uptime", "memory_total", "memory_available", "memory_used", "memory_load",
            ].into_iter().map(|id| ItemId::new(id).unwrap()).collect(),
            requires_elevation: false, requires_service: None,
        }
    }

    fn collect(&self, request: &ProviderRequest, _context: &ProviderContext) -> Result<ProviderResponse, ProviderError> {
        let provider = self.id();
        let at = Self::timestamp_utc();
        let computer_name = env::var("COMPUTERNAME").ok().filter(|s| !s.trim().is_empty());
        let memory = memory_snapshot();
        let uptime = uptime_ms();
        let mut items = Vec::with_capacity(request.item_ids.len());
        for item_id in &request.item_ids {
            let value = match item_id.as_str() {
                "os_name" if cfg!(target_os = "windows") => Some(TypedValue::String("Microsoft Windows".into())),
                "os_architecture" => Some(TypedValue::String(env::consts::ARCH.into())),
                "computer_name" => computer_name.clone().map(TypedValue::String),
                "system_processor_count" => std::thread::available_parallelism().ok()
                    .map(|count| TypedValue::UInt64(count.get() as u64)),
                "os_uptime" => uptime.map(TypedValue::DurationMs),
                "memory_total" => memory.map(|m| TypedValue::Bytes(m.total)),
                "memory_available" => memory.map(|m| TypedValue::Bytes(m.available)),
                "memory_used" => memory.map(|m| TypedValue::Bytes(m.total.saturating_sub(m.available))),
                "memory_load" => memory.map(|m| TypedValue::Float64(f64::from(m.load_percent))),
                _ => return Err(ProviderError::Unsupported),
            };
            items.push(Self::make_item(item_id.as_str(), value, &provider, &at));
        }
        Ok(ProviderResponse { items })
    }
}

#[cfg(target_os = "windows")]
pub fn platform_status() -> &'static str { "Windows Platform ready" }
#[cfg(not(target_os = "windows"))]
pub fn platform_status() -> &'static str { "Windows専用機能はこのOSでは利用できません" }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn timestamp_is_rfc3339_utc_shape() {
        let value = WindowsSystemProvider::timestamp_utc();
        assert!(value.ends_with('Z'));
        assert_eq!(value.len(), 20);
    }

    #[test]
    fn provider_returns_only_requested_values() {
        let provider = WindowsSystemProvider;
        let response = provider.collect(&ProviderRequest { item_ids: vec![ItemId::new("os_architecture").unwrap()] }, &ProviderContext::default()).unwrap();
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
