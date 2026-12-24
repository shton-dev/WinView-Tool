# PC情報Collector・ドライブ調査設計

- 文書ID: WVT-COL-003
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的

PCカテゴリにローカルPCの論理ドライブ調査を追加する。ドライブごとにInstanceIdを割り当て、複数ドライブの情報を混同せず保持する。

## 2. 取得項目

| ItemId | 内容 | 取得方式 |
|---|---|---|
| drive_letter | ドライブレター | GetLogicalDrives |
| drive_label | ボリュームラベル | GetVolumeInformationW |
| drive_type | fixed/removable/network/optical/ramdisk等 | GetDriveTypeW |
| drive_filesystem | NTFS/ReFS/FAT等 | GetVolumeInformationW |
| drive_total | ボリューム総容量 | GetDiskFreeSpaceExW |
| drive_free | ボリューム空き容量 | GetDiskFreeSpaceExW |
| drive_used | 総容量 - 空き容量 | 取得値から算出 |
| drive_usage | 使用率（%） | 取得値から算出 |
| drive_ready | ボリューム情報または容量取得が可能か | API結果 |

## 3. 複数ドライブとInstanceId

各ドライブに小文字のドライブレターをInstanceIdとして割り当てる。例: c、d。CSVではItemIdとInstanceIdの組み合わせで値を一意に識別する。

## 4. 取得状態

- GetLogicalDrivesで現在の論理ドライブ文字を列挙する。
- GetDriveTypeWでドライブ種別を分類する。
- ボリューム情報取得と容量取得は独立して実行する。
- メディア未挿入、ネットワーク切断、権限不足等で個別APIが失敗しても、列挙済みドライブのレコードは保持する。
- 取得できない値はUnavailableとし、0を代入しない。
- drive_readyはボリューム情報または容量情報を取得できた場合にtrueとする。完全なデバイス健全性を示す値ではない。

## 5. APIの安全性と互換性

すべて読み取り専用APIを使用する。フォーマット、マウント変更、書き込み、ファイル走査は行わない。使用APIはWindows 10/11および指定Server世代で利用可能な従来のWin32 APIに限定する。

## 6. 制約

GetLogicalDrivesはドライブ文字が割り当てられた論理ドライブを対象とする。ドライブ文字のないマウントポイントや全ボリュームGUIDを列挙する機能はこの段階では対象外。次段階でFindFirstVolume/FindNextVolumeとマウントポイントAPIによる全ボリューム調査を検討する。

## 7. テスト方針

Windows API呼び出しと値変換を分離し、変換ロジックは固定入力でテストする。CIのWindows環境ではコンパイルと単体テストを実施し、実機依存のドライブ構成を固定値で仮定しない。
