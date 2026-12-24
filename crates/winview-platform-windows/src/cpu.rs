//! CPU情報のWMI Provider。CPUパッケージ単位の情報を収集し、機微なProcessorIdは問い合わせない。
use std::time::{SystemTime, UNIX_EPOCH};
use winview_core::{
    CategoryId, CollectedItem, CollectionErrorInfo, CollectionStatus, ErrorDomain, InstanceId,
    ItemId, Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderId,
    ProviderRequest, ProviderResponse, TypedValue,
};

const ITEMS: &[&str] = &[
    "cpu_name",
    "cpu_vendor",
    "cpu_vendor_name",
    "cpu_architecture",
    "cpu_socket",
    "cpu_package_count",
    "cpu_physical_cores",
    "cpu_logical_processors",
    "cpu_max_clock",
    "cpu_current_clock",
    "cpu_l2_cache",
    "cpu_l3_cache",
    "cpu_virtualization_supported",
    "cpu_virtualization_enabled",
];

#[cfg(target_os = "windows")]
mod windows_impl {
    use serde::Deserialize;
    use wmi::WMIConnection;

    #[derive(Debug, Deserialize)]
    #[serde(rename_all = "PascalCase")]
    pub struct ProcessorRecord {
        pub name: Option<String>,
        pub manufacturer: Option<String>,
        pub architecture: Option<u16>,
        pub socket_designation: Option<String>,
        pub number_of_cores: Option<u32>,
        pub number_of_logical_processors: Option<u32>,
        pub max_clock_speed: Option<u32>,
        pub current_clock_speed: Option<u32>,
        pub l2_cache_size: Option<u32>,
        pub l3_cache_size: Option<u32>,
        pub virtualization_firmware_enabled: Option<bool>,
        #[serde(rename = "VMMonitorModeExtensions")]
        pub vm_monitor_mode_extensions: Option<bool>,
    }

    pub fn collect(con: &WMIConnection) -> Result<Vec<ProcessorRecord>, String> {
        con.raw_query::<ProcessorRecord>(
            "SELECT Name, Manufacturer, Architecture, SocketDesignation, NumberOfCores, NumberOfLogicalProcessors, MaxClockSpeed, CurrentClockSpeed, L2CacheSize, L3CacheSize, VirtualizationFirmwareEnabled, VMMonitorModeExtensions FROM Win32_Processor"
        ).map_err(|e| e.to_string())
    }
}

pub struct CpuWmiProvider;

impl CpuWmiProvider {
    fn vendor_name(value: &str) -> String {
        match value.trim() {
            "GenuineIntel" => "Intel",
            "AuthenticAMD" => "AMD",
            "HygonGenuine" => "Hygon",
            "ARM" | "ARM Ltd." => "Arm",
            "CentaurHauls" => "VIA",
            "GenuineTMx86" => "Transmeta",
            other if !other.is_empty() => other,
            _ => "Unknown",
        }
        .to_string()
    }

    fn architecture(value: u16) -> &'static str {
        match value {
            0 => "x86",
            1 => "MIPS",
            2 => "Alpha",
            3 => "PowerPC",
            5 => "ARM",
            6 => "Itanium",
            9 => "x64",
            12 => "ARM64",
            _ => "unknown",
        }
    }

    fn now() -> String {
        let seconds = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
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

    fn make_item(
        id: &str,
        instance: Option<InstanceId>,
        value: Option<TypedValue>,
        error_detail: Option<&str>,
        provider: &ProviderId,
        at: &str,
    ) -> CollectedItem {
        let (status, error) = match (&value, error_detail) {
            (Some(_), _) => (CollectionStatus::Success, None),
            (None, Some(detail)) => (
                CollectionStatus::Error,
                Some(CollectionErrorInfo {
                    code: "WMI_QUERY_FAILED".into(),
                    domain: ErrorDomain::Wmi,
                    message_key: "collection.wmi_query_failed".into(),
                    detail: Some(detail.to_string()),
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
            category_id: CategoryId::new("cpu").unwrap(),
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

impl Provider for CpuWmiProvider {
    fn id(&self) -> ProviderId {
        ProviderId::new("cpu_wmi").expect("static provider id")
    }

    fn capabilities(&self) -> ProviderCapabilities {
        ProviderCapabilities {
            supported_items: ITEMS.iter().map(|id| ItemId::new(*id).unwrap()).collect(),
            requires_elevation: false,
            requires_service: None,
        }
    }

    fn collect(
        &self,
        request: &ProviderRequest,
        _context: &ProviderContext,
    ) -> Result<ProviderResponse, ProviderError> {
        if request
            .item_ids
            .iter()
            .any(|id| !ITEMS.contains(&id.as_str()))
        {
            return Err(ProviderError::Unsupported);
        }
        if request.item_ids.is_empty() {
            return Ok(ProviderResponse::default());
        }

        #[cfg(target_os = "windows")]
        let (records, query_error) = match wmi::WMIConnection::new() {
            Ok(connection) => match windows_impl::collect(&connection) {
                Ok(rows) => (rows, None),
                Err(error) => (Vec::new(), Some(error)),
            },
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        #[cfg(not(target_os = "windows"))]
        let (records, query_error): (Vec<()>, Option<String>) = (
            Vec::new(),
            Some("CPU情報のWMI取得はWindowsでのみ利用できます".into()),
        );

        let at = Self::now();
        let provider = self.id();
        let mut items = Vec::new();

        for requested in &request.item_ids {
            let id = requested.as_str();
            match id {
                "cpu_package_count" | "cpu_physical_cores" | "cpu_logical_processors" => {
                    #[cfg(target_os = "windows")]
                    let value = if records.is_empty() {
                        None
                    } else {
                        let total = match id {
                            "cpu_package_count" => Some(records.len() as u64),
                            "cpu_physical_cores" => records.iter().try_fold(0u64, |sum, row| {
                                Some(sum + u64::from(row.number_of_cores?))
                            }),
                            "cpu_logical_processors" => {
                                records.iter().try_fold(0u64, |sum, row| {
                                    Some(sum + u64::from(row.number_of_logical_processors?))
                                })
                            }
                            _ => None,
                        };
                        total.map(TypedValue::UInt64)
                    };
                    #[cfg(not(target_os = "windows"))]
                    let value: Option<TypedValue> = None;
                    items.push(Self::make_item(
                        id,
                        None,
                        value,
                        query_error.as_deref(),
                        &provider,
                        &at,
                    ));
                }
                "cpu_name"
                | "cpu_vendor"
                | "cpu_vendor_name"
                | "cpu_architecture"
                | "cpu_socket"
                | "cpu_max_clock"
                | "cpu_current_clock"
                | "cpu_l2_cache"
                | "cpu_l3_cache"
                | "cpu_virtualization_supported"
                | "cpu_virtualization_enabled" => {
                    #[cfg(target_os = "windows")]
                    if records.is_empty() {
                        items.push(Self::make_item(
                            id,
                            None,
                            None,
                            query_error.as_deref(),
                            &provider,
                            &at,
                        ));
                    } else {
                        for (index, row) in records.iter().enumerate() {
                            let value = match id {
                                "cpu_name" => row.name.clone().map(TypedValue::String),
                                "cpu_vendor" => row.manufacturer.clone().map(TypedValue::String),
                                "cpu_vendor_name" => row
                                    .manufacturer
                                    .as_deref()
                                    .map(Self::vendor_name)
                                    .map(TypedValue::String),
                                "cpu_architecture" => row
                                    .architecture
                                    .map(|v| TypedValue::String(Self::architecture(v).into())),
                                "cpu_socket" => {
                                    row.socket_designation.clone().map(TypedValue::String)
                                }
                                "cpu_max_clock" => row
                                    .max_clock_speed
                                    .map(|v| TypedValue::UInt64(u64::from(v))),
                                "cpu_current_clock" => row
                                    .current_clock_speed
                                    .map(|v| TypedValue::UInt64(u64::from(v))),
                                "cpu_l2_cache" => row
                                    .l2_cache_size
                                    .map(|v| TypedValue::Bytes(u64::from(v) * 1024)),
                                "cpu_l3_cache" => row
                                    .l3_cache_size
                                    .map(|v| TypedValue::Bytes(u64::from(v) * 1024)),
                                "cpu_virtualization_supported" => {
                                    row.vm_monitor_mode_extensions.map(TypedValue::Boolean)
                                }
                                "cpu_virtualization_enabled" => {
                                    row.virtualization_firmware_enabled.map(TypedValue::Boolean)
                                }
                                _ => None,
                            };
                            items.push(Self::make_item(
                                id,
                                Some(InstanceId::new(format!("cpu_{index}")).unwrap()),
                                value,
                                query_error.as_deref(),
                                &provider,
                                &at,
                            ));
                        }
                    }
                    #[cfg(not(target_os = "windows"))]
                    items.push(Self::make_item(
                        id,
                        None,
                        None,
                        query_error.as_deref(),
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
    fn maps_known_vendor_identifiers() {
        assert_eq!(CpuWmiProvider::vendor_name("GenuineIntel"), "Intel");
        assert_eq!(CpuWmiProvider::vendor_name("AuthenticAMD"), "AMD");
        assert_eq!(CpuWmiProvider::vendor_name("OtherVendor"), "OtherVendor");
    }

    #[test]
    fn maps_wmi_architecture_codes() {
        assert_eq!(CpuWmiProvider::architecture(9), "x64");
        assert_eq!(CpuWmiProvider::architecture(12), "ARM64");
        assert_eq!(CpuWmiProvider::architecture(999), "unknown");
    }

    #[test]
    fn rejects_unknown_item_ids() {
        let result = CpuWmiProvider.collect(
            &ProviderRequest {
                item_ids: vec![ItemId::new("cpu_processor_id").unwrap()],
            },
            &ProviderContext::default(),
        );
        assert!(matches!(result, Err(ProviderError::Unsupported)));
    }
}
