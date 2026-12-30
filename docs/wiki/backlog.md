# 未完の作業

|項目|完了条件|依存|
|---|---|---|
|Terraform 初期構築手順|[CloudFormation 手順案](../Architecture/terraform-bootstrap.md) のレビュー、検証用環境での基盤構築・許可拒否試験・証跡確認（[#14](https://github.com/nishidemasami/20261228test/issues/14) に統合）|[PR #20](https://github.com/nishidemasami/20261228test/pull/20) の採用・マージ、対象環境・IAM 引き受け元・担当・期限の確定|
|STG の初回構築|登録制限、閲覧、投稿、キャッシュ、スロットリングの運用確認を記録|配備先 AWS と許可対象|
|費用監視|[001](../Proposal/001-cost.md) の判断を記録|予算・通知先|
|過去作品の閲覧|30件を超える場合の導線を決定|ページング方針|
|Terraform 実行ロールの IAM 権限|[承認済みの調査資料](../Architecture/terraform-iam.md) に沿って実機検証し、証跡とレビュー結果を記録（[#14](https://github.com/nishidemasami/20261228test/issues/14)）|検証用 AWS アカウント・リージョン、backend、引き受け元、担当者、証跡保管先が未確定|

担当・期限は未定。

- CloudFront 移行の運用確認は対象環境の有無を確認し、既存配信があれば Retain・import 後の plan と疎通を記録する。旧ギャラリー用 SAM の新規構築には削除済み Lambda の扱いの決定が必要。
