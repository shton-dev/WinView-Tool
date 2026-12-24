use serde::{Deserialize, Serialize};
use thiserror::Error;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorDomain {
    Win32,
    HResult,
    Wmi,
    Registry,
    Com,
    EventLog,
    Permission,
    Timeout,
    Validation,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CollectionErrorInfo {
    pub code: String,
    pub domain: ErrorDomain,
    pub message_key: String,
    pub detail: Option<String>,
    pub retryable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum ModelError {
    #[error("不正なIDです: {0}")]
    InvalidId(&'static str),
    #[error("値の型が項目定義と一致しません")]
    ValueTypeMismatch,
    #[error("Float64には有限値のみ指定できます")]
    NonFiniteFloat,
    #[error("取得状態と値の有無が一致しません")]
    InvalidStatusValue,
    #[error("Single項目にInstanceIdが指定されています")]
    UnexpectedInstanceId,
    #[error("Multiple項目にInstanceIdがありません")]
    MissingInstanceId,
    #[error("項目定義と取得結果のカテゴリが一致しません")]
    CategoryMismatch,
    #[error("ItemIdとInstanceIdが重複しています")]
    DuplicateItem,
}
