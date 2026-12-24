//! CSV Schema・列変換・CSV書き出しを担当する。
//! BOM・CRLF・数式インジェクション対策はCSV仕様実装時に追加する。

pub fn export_status() -> &'static str {
    "WinView CSV Export ready"
}
