---
Status: aprove
---
# 001 全環境の月次費用通知

CloudFront のヒットにも配信料金がかかる。API の制限だけでは転送量や Cognito の費用増を検知できない。

全環境に月額予算上限を設けず、静的ファイルの最小 TTL を原則60秒、HTTP API v2 の各ルートを毎秒10件・バースト100件とする。CI/CD が毎月、前月の AWS 実績額を環境別に集計する。公開リポジトリのため明細は非公開 S3 に保管し、参照先を記載した費用ドキュメントの PR 作成を通知とする。

## 関連 Issue・Architecture

- [基本設計の「負荷と費用」](../Architecture/README.md#負荷と費用)
- 進捗管理の資料整備は [#10](https://github.com/nishidemasami/20261228test/issues/10) で追跡する。
- 実装・運用確認と証跡は [#23](https://github.com/nishidemasami/20261228test/issues/23) で追跡する。担当・期限は未定。

## 判断履歴

|判断日|判断者|理由|Status|
|---|---|---|---|
|未定|未定|当初は AWS Budgets と CloudWatch の併用を検討|前案 `draft`|
|2026-12-31|NISHIDE,Masami|配信と API の負荷を抑えつつ、全環境の費用を月次 PR で確認するため採用|`aprove`|

## 実装・運用確認の完了条件と証跡

各環境で TTL と API 制限を検証し、月次集計と請求の照合、通知 PR の作成・閲覧、担当者の対応手順の確認結果を記録してから `done` にする。

|確認項目|実施証跡の参照先|
|---|---|
|構成と実環境の確認|[#23](https://github.com/nishidemasami/20261228test/issues/23)（未検証）|
|月次 PR と到達確認|[#23](https://github.com/nishidemasami/20261228test/issues/23)（初回実行待ち）|
|担当者の対応手順|[月次確認と障害対応](../Architecture/monthly-cost.md)（運用確認待ち）|
