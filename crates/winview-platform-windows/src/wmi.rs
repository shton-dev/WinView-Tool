//! WMI専用Provider。COM接続・クエリ・型変換を他Providerから分離する。
use std::time::{SystemTime, UNIX_EPOCH};
use winview_core::{
    CategoryId, CollectionErrorInfo, CollectionStatus, CollectedItem, ErrorDomain,
    ItemId, Provider, ProviderCapabilities, ProviderContext, ProviderError, ProviderId,
    ProviderRequest, ProviderResponse, TypedValue,
};
pub struct WmiHardwareProvider;
const ITEMS: &[&str] = &["manufacturer","model","system_type","bios_manufacturer","bios_version","bios_release_date"];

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
    pub fn collect_system(con: &WMIConnection) -> Result<Option<ComputerSystemRecord>, String> {
        con.raw_query::<ComputerSystemRecord>("SELECT Manufacturer, Model, SystemType FROM Win32_ComputerSystem")
            .map(|mut rows| rows.pop()).map_err(|e| e.to_string())
    }
    pub fn collect_bios(con: &WMIConnection) -> Result<Option<BiosRecord>, String> {
        con.raw_query::<BiosRecord>("SELECT Manufacturer, SMBIOSBIOSVersion, ReleaseDate FROM Win32_BIOS")
            .map(|mut rows| rows.pop()).map_err(|e| e.to_string())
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
        format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
            day_seconds / 3600, (day_seconds % 3600) / 60, day_seconds % 60)
    }

    /// DMTF datetime (YYYYMMDDHHMMSS.mmmmmm+/-UUU)をUTCへ変換する。
    fn parse_dmtf_datetime(value: &str) -> Option<String> {
        let b = value.as_bytes();
        if b.len()!=25 || b[14]!=b'.' || !matches!(b[21],b'+'|b'-') { return None; }
        let n = |r: std::ops::Range<usize>| std::str::from_utf8(&b[r]).ok()?.parse::<i64>().ok();
        let (y,mo,d,h,mi,s,off)=(n(0..4)?,n(4..6)?,n(6..8)?,n(8..10)?,n(10..12)?,n(12..14)?,n(22..25)?);
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h>23 || mi>59 || s>59 || off>999 { return None; }
        let y=y-i64::from(mo<=2);
        let era=if y>=0 {y} else {y-399}/400;
        let yoe=y-era*400;
        let adj=mo+if mo>2 {-3} else {9};
        let doy=(153*adj+2)/5+d-1;
        let days=era*146097+yoe*365+yoe/4-yoe/100+doy-719468;
        let local=days*86400+h*3600+mi*60+s;
        let signed=if b[21]==b'+' {off} else {-off};
        let utc=local-signed*60;
        (utc>=0).then(||Self::format_timestamp(utc as u64))
    }

    fn item(id:&str,value:Option<TypedValue>,detail:Option<String>,provider:&ProviderId,at:&str)->CollectedItem {
        let (status,error)=match (&value,detail) {
            (Some(_),_) => (CollectionStatus::Success,None),
            (None,Some(detail)) => (CollectionStatus::Error,Some(CollectionErrorInfo {
                code:"WMI_QUERY_FAILED".into(),domain:ErrorDomain::Wmi,
                message_key:"collection.wmi_query_failed".into(),detail:Some(detail),retryable:true,
            })),
            (None,None) => (CollectionStatus::NotPresent,Some(CollectionErrorInfo {
                code:"WMI_VALUE_NOT_PRESENT".into(),domain:ErrorDomain::Wmi,
                message_key:"collection.wmi_value_not_present".into(),detail:None,retryable:false,
            })),
        };
        CollectedItem {
            category_id:CategoryId::new("pc").unwrap(),item_id:ItemId::new(id).unwrap(),
            instance_id:None,value,status,source:provider.clone(),collected_at:at.into(),
            duration_ms:None,error,
        }
    }
    fn now()->String {
        let sec=SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        Self::format_timestamp(sec)
    }
}
impl Provider for WmiHardwareProvider {
    fn id(&self)->ProviderId { ProviderId::new("wmi_hardware").expect("static provider id") }
    fn capabilities(&self)->ProviderCapabilities {
        ProviderCapabilities { supported_items:ITEMS.iter().map(|s|ItemId::new(*s).unwrap()).collect(),
            requires_elevation:false,requires_service:None }
    }
    fn collect(&self,request:&ProviderRequest,_:&ProviderContext)->Result<ProviderResponse,ProviderError> {
        if request.item_ids.iter().any(|id|!ITEMS.contains(&id.as_str())) { return Err(ProviderError::Unsupported); }
        let need_sys=request.item_ids.iter().any(|i|matches!(i.as_str(),"manufacturer"|"model"|"system_type"));
        let need_bios=request.item_ids.iter().any(|i|matches!(i.as_str(),"bios_manufacturer"|"bios_version"|"bios_release_date"));
        let mut sys_error=None; let mut bios_error=None;
        #[cfg(target_os="windows")]
        let (system,bios)={
            if !need_sys && !need_bios {(None,None)} else {
                match wmi::WMIConnection::new() {
                    Err(e)=>{let msg=e.to_string();sys_error=need_sys.then(||msg.clone());bios_error=need_bios.then_some(msg);(None,None)}
                    Ok(con)=>{
                        let sys=if need_sys {match windows_impl::collect_system(&con){Ok(v)=>v,Err(e)=>{sys_error=Some(e);None}}} else {None};
                        let bios=if need_bios {match windows_impl::collect_bios(&con){Ok(v)=>v,Err(e)=>{bios_error=Some(e);None}}} else {None};
                        (sys,bios)
                    }
                }
            }
        };
        #[cfg(not(target_os="windows"))]
        let (system,bios):(Option<()>,Option<()>)={
            sys_error=need_sys.then(||"WMIはWindowsでのみ利用できます".into());
            bios_error=need_bios.then(||"WMIはWindowsでのみ利用できます".into());
            (None,None)
        };
        let at=Self::now(); let provider=self.id(); let mut items=Vec::new();
        for id in &request.item_ids {
            let key=id.as_str();
            #[cfg(target_os="windows")]
            let (value,detail)=match key {
                "manufacturer"=>(system.as_ref().and_then(|r|r.manufacturer.clone()).map(TypedValue::String),sys_error.clone()),
                "model"=>(system.as_ref().and_then(|r|r.model.clone()).map(TypedValue::String),sys_error.clone()),
                "system_type"=>(system.as_ref().and_then(|r|r.system_type.clone()).map(TypedValue::String),sys_error.clone()),
                "bios_manufacturer"=>(bios.as_ref().and_then(|r|r.manufacturer.clone()).map(TypedValue::String),bios_error.clone()),
                "bios_version"=>(bios.as_ref().and_then(|r|r.smbios_bios_version.clone()).map(TypedValue::String),bios_error.clone()),
                "bios_release_date"=>(bios.as_ref().and_then(|r|r.release_date.as_deref()).and_then(Self::parse_dmtf_datetime).map(TypedValue::DateTime),bios_error.clone()),
                _=>return Err(ProviderError::Unsupported),
            };
            #[cfg(not(target_os="windows"))]
            let (value,detail):(Option<TypedValue>,Option<String>)=(None,if matches!(key,"manufacturer"|"model"|"system_type"){sys_error.clone()}else{bios_error.clone()});
            items.push(Self::item(key,value,detail,&provider,&at));
        }
        Ok(ProviderResponse{items})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_dmtf_datetime_with_utc_offset() {
        assert_eq!(WmiHardwareProvider::parse_dmtf_datetime("20240102123456.000000+000"),Some("2024-01-02T12:34:56Z".into()));
        assert_eq!(WmiHardwareProvider::parse_dmtf_datetime("20240102123456.000000+060"),Some("2024-01-02T11:34:56Z".into()));
    }
    #[test]
    fn rejects_invalid_dmtf_datetime() {
        assert_eq!(WmiHardwareProvider::parse_dmtf_datetime("**************.******+***"),None);
        assert_eq!(WmiHardwareProvider::parse_dmtf_datetime("20240102123456.000000+9999"),None);
    }
}
