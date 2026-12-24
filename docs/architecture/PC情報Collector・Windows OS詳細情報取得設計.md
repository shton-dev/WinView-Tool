# PC情報Collector・Windows OS詳細情報取得設計

- 文書ID: WVT-COL-004
- 版数: 1.0
- 更新日: 2026-12-24
- 状態: 初期実装

## 1. 目的

Windowsの製品名、エディション、バージョン、ビルド、リビジョン、インストール日時、最終起動日時を読み取り専用で取得する。Windows固有処理はwinview-platform-windowsに隔離する。

## 2. 取得項目とソース

| ItemId | レジストリ/API | 型 |
|---|---|---|
| os_name | HKLM\\SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion\\ProductName | String |
| os_edition | 同キーのEditionID | String |
| os_version | CurrentVersionとCurrentBuildNumberを構成 | Version |
| os_build | CurrentBuildNumber | UInt64 |
| os_build_revision | UBR | UInt64 |
| os_install_date | InstallDate（Unix epoch秒） | DateTime |
| os_last_boot | GetTickCount64と現在UTCから算出 | DateTime |
| os_uptime | GetTickCount64 | Duration |

## 3. 取得方式

- RegGetValueWでHKLMの値を読み取り専用取得する。
- 文字列・DWORDの型をRRF_RT_REG_SZ / RRF_RT_REG_DWORDで制限する。
- UBRは存在しない環境や取得失敗を許容し、値を推測しない。
- InstallDateはレジストリに保存されたUnix epoch秒としてUTCに変換する。OS更新や展開方式により意味が変わり得るため、厳密な初回物理導入日時とは断定しない。
- 最終起動日時は現在UTCからGetTickCount64の経過時間を引いて算出する。時刻補正の影響を受ける近似値であることを明示する。

## 4. Windowsバージョン表記

CurrentVersionのmajor/minorとCurrentBuildNumberを連結し、VersionValueのdisplayとpartsに格納する。Windows 10/11は内部バージョン番号が共通の10.0であるため、製品名・エディション・ビルドと併せて判定する。DisplayVersion（例: 24H2）は将来の独立項目として追加可能。

## 5. 安全性・権限

HKLMの読み取りのみ。レジストリの作成・変更・削除、ライセンスキーやプロダクトキーの取得は行わない。管理者権限を要求しない。

## 6. 既知の制約

ProductNameは互換性維持等によりWindows 11環境でもWindows 10相当の文字列を返す場合がある。製品判定をProductNameだけに依存させず、ビルド番号と組み合わせる。EditionIDは内部エディション識別子であり、表示用名称への変換はUI層のローカライズ責務とする。

## 7. 今回の実装修正

ドライブ調査の前回実装で、ドライブ列挙関数とCollectorの要求項目がProviderの実取得分岐へ接続されていなかった点を修正する。GetVolumeInformationW/GetDiskFreeSpaceExWの引数をwindows crateの安全なスライス・ポインター形式に合わせる。

## 8. テスト

- Unix epoch 0のUTC変換
- RFC3339 UTC形式
- Collectorの要求項目数と主要項目の存在
- Windows CIでwindows crateの型・API呼び出しをコンパイル検証
