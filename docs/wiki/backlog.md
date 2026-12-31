# 未完の作業

|項目|完了条件|依存|
|---|---|---|
|STG の初回構築|登録制限、閲覧、投稿、キャッシュ、スロットリングの運用確認を記録|配備先 AWS と許可対象|
|費用監視の採否判断|[Proposal 001](../Proposal/001-cost.md#判断履歴) に判断日・判断者・理由・Status を記録し、採用時は後続 Issue を紐づける|月額予算・通知先・対象環境は未定。承認者は NISHIDE,Masami|
|費用監視の実装・運用確認|採用後に実装し、環境別の閾値・通知到達の結果・担当者の対応手順の[証跡](../Proposal/001-cost.md#実装運用確認の完了条件と証跡)を確認する|Proposal 001 の採用待ち。後続 Issue・担当・期限・証跡保管先は未定。見送り時は Proposal に理由を記録して対象外とする|
|過去作品の閲覧|30件を超える場合の導線を決定|ページング方針|
|Terraform 実行ロールの IAM 権限|[承認済みの調査資料](../Architecture/terraform-iam.md) と [CloudFormation 手順案](../Architecture/terraform-bootstrap.md) のレビュー、検証用環境での基盤構築・許可拒否試験・証跡確認を記録（[#14](https://github.com/nishidemasami/20261228test/issues/14)）|検証用 AWS アカウント・リージョン、state バケットの実名と SSM 登録、引き受け元、担当者、期限、証跡保管先が未確定|

担当・期限は未定。

- CloudFront 移行の運用確認は対象環境の有無を確認し、既存配信があれば Retain・import 後の plan と疎通を記録する。旧ギャラリー用 SAM の新規構築には削除済み Lambda の扱いの決定が必要。
