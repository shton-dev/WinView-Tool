# CSVエクスポート実装設計

- 文書ID: WVT-CSV-001
- 版数: 1.1
- 更新日: 2026-12-25
- 状態: 初期実装

## 1. 目的

CollectionSessionで検証されたCollectedItemを、WinView Toolの共通CSVスキーマに変換する。CSV生成はWindows APIやTauriに依存させず、winview-export-csv crateに閉じ込める。

## 2. 出力仕様

- 拡張子: .csv
- 文字コード: UTF-8 BOM付き
- 改行: CRLF
- 区切り: カンマ
- ヘッダー: あり
- 1行: 1 ItemId / 1 InstanceId
- 取得値なし: Value列を空欄、Status列に理由を記録
- 日時: ISO 8601 UTC文字列
- 単位: ItemDefinition.unitの定義値

列順:
Category, ItemId, ItemName, InstanceId, Value, Unit, Status, Source, CollectedAt, ErrorCode, ErrorMessage

## 3. 値変換

TypedValueの型情報を維持し、CSVのValue列では文字列へ直列化する。Booleanはtrue/false、Bytesはbyte単位の整数、DurationMsはミリ秒、Versionはdisplay値、Float64は数値文字列とする。日時はCollectorが正規化したISO 8601値を使用する。

ItemNameは初期版で実装済み項目の日本語名辞書を使用し、未登録項目はItemIdを表示名として使用する。将来はメタデータとローカライズ辞書へ統合する。

## 4. CSV数式インジェクション対策

文字列値、InstanceId、Source、エラー詳細などの文字列セルについて、先頭の空白を除いた最初の文字が = + - @ の場合、または先頭がタブ・CR・LFの場合は先頭にアポストロフィを付与する。数値型TypedValueは数値として出力し、負数を文字列セルと誤判定しない。CSV quotingはcsv crateに任せ、独自のカンマ・引用符エスケープを実装しない。

## 5. 検証

エクスポート前にItemIdに対応するItemDefinitionを必須とし、CollectedItem::validateを実行する。型・カテゴリ・InstanceId・Status/Valueの不整合があればCSV全体を出力せずエラーとする。CSV出力関数はファイルI/Oを行わずバイト列を返す。

## 6. テスト

- UTF-8 BOM
- CRLFとヘッダー順
- 日本語ItemName
- 数式インジェクション文字列の無害化
- Multiple項目のInstanceId検証
- TypedValue型の変換
- 不明ItemId・不正データの拒否

## 7. Tauri保存経路

TauriのDialogプラグインでネイティブ保存ダイアログを表示し、選択されたパスへCSVバイト列を書き込む。ファイル作成はcreate_newを使用し、既存ファイルを上書きしない。保存失敗時もフロントエンドのカテゴリ別調査結果を保持し、再取得せずに保存を再試行できる。

フロントエンドはカテゴリ別の結果をメモリ上に保持する。再調査で対象カテゴリを置き換え、コマンドが失敗したカテゴリでは前回の結果を破棄する。Networkの個別許可対象はチェック解除で該当グループを、他のタブへの移動で全グループを破棄する。

保存対象は「全タブの全件」（既定）と「表示中の行のみ」から選択する。後者は表示中のカテゴリで検索・取得状態・Network分類を適用した行を使用する。保存ボタンの横に対象件数を表示し、0件では保存を無効にする。保存中は対象と許可の変更を無効にする。

Tauriの保存コマンドは項目マスターの既定出力設定を照合する。既定対象外のうち明示的に許可できるのはNetworkの5グループだけであり、取得時と同じ許可リストを使う。許可のない行が渡された場合はファイル作成前にエラーを返す。
