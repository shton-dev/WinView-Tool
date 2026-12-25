//! プロキシの設定状態のみを読み取る。接続先、除外先、PAC URLは文字列化しない。
use super::NetworkWmiProvider;
use windows::{
    Win32::{
        Foundation::{GlobalFree, HGLOBAL},
        Networking::WinHttp::{
            WINHTTP_ACCESS_TYPE_NAMED_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY,
            WINHTTP_CURRENT_USER_IE_PROXY_CONFIG, WINHTTP_PROXY_INFO,
            WinHttpGetDefaultProxyConfiguration, WinHttpGetIEProxyConfigForCurrentUser,
        },
    },
    core::PWSTR,
};
use winview_core::{CollectedItem, ErrorDomain, ProviderId, ProviderRequest, TypedValue};

fn release(strings: &[PWSTR]) {
    for string in strings {
        if !string.is_null() {
            // 成功したWinHTTP設定APIが割り当てたバッファを一度だけ解放する。
            unsafe {
                let _ = GlobalFree(Some(HGLOBAL(string.0.cast())));
            }
        }
    }
}

fn system_proxy() -> Result<bool, String> {
    let mut config = WINHTTP_PROXY_INFO::default();
    unsafe { WinHttpGetDefaultProxyConfiguration(&mut config) }
        .map_err(|e| format!("WinHttpGetDefaultProxyConfiguration: {}", e.code()))?;
    release(&[config.lpszProxy, config.lpszProxyBypass]);
    match config.dwAccessType {
        WINHTTP_ACCESS_TYPE_NO_PROXY => Ok(false),
        WINHTTP_ACCESS_TYPE_NAMED_PROXY => Ok(true),
        other => Err(format!("未対応のWinHTTPアクセス種別: {}", other.0)),
    }
}

fn user_proxy() -> Result<(bool, bool), String> {
    let mut config = WINHTTP_CURRENT_USER_IE_PROXY_CONFIG::default();
    unsafe { WinHttpGetIEProxyConfigForCurrentUser(&mut config) }
        .map_err(|e| format!("WinHttpGetIEProxyConfigForCurrentUser: {}", e.code()))?;
    let enabled = !config.lpszProxy.is_null() && unsafe { *config.lpszProxy.0 != 0 };
    release(&[
        config.lpszProxy,
        config.lpszProxyBypass,
        config.lpszAutoConfigUrl,
    ]);
    Ok((enabled, config.fAutoDetect.as_bool()))
}

pub(super) fn collect(
    items: &mut Vec<CollectedItem>,
    request: &ProviderRequest,
    provider: &ProviderId,
    at: &str,
) {
    let mut user = None;
    for id in request.item_ids.iter().map(|item| item.as_str()) {
        let result = match id {
            "proxy_winhttp_enabled" => system_proxy(),
            "proxy_user_enabled" | "proxy_auto_detect" => user
                .get_or_insert_with(user_proxy)
                .clone()
                .map(|(enabled, auto)| {
                    if id == "proxy_user_enabled" {
                        enabled
                    } else {
                        auto
                    }
                }),
            _ => continue,
        };
        let mut item = NetworkWmiProvider::make_item(
            id,
            None,
            result.as_ref().ok().copied().map(TypedValue::Boolean),
            result.as_ref().err().map(String::as_str),
            provider,
            at,
        );
        if let Some(error) = item.error.as_mut() {
            error.code = "NETWORK_PROXY_QUERY_FAILED".into();
            error.domain = ErrorDomain::Win32;
            error.message_key = "collection.proxy_query_failed".into();
        }
        items.push(item);
    }
}
