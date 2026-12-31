# 未完の作業

|項目|完了条件|依存|
|---|---|---|
|[開発資料の初回公開](../Architecture/github-pages.md)|[Documentation Pages](https://github.com/nishidemasami/20261228test/actions/workflows/pages.yaml) の deploy 成功と公開 URL の6項目を確認|管理者が Pages の Source を GitHub Actions に設定後、main で手動実行|
|公開一覧の鮮度（[#3](https://github.com/nishidemasami/20261228test/issues/3)）|作品・コメントの期限判定、失敗時の非表示と入力保持をレビュー|保存からの上限は旧 service/ 削除により [#6](https://github.com/nishidemasami/20261228test/issues/6) の API・DB 検証待ち|
|投稿画面の認証・入力保護（[#2](https://github.com/nishidemasami/20261228test/issues/2)、[#4](https://github.com/nishidemasami/20261228test/issues/4)、[#5](https://github.com/nishidemasami/20261228test/issues/5)）|セッション終了時の下書き破棄、401 後の再ログイン、応答待ちの二重送信防止と失敗時の入力保持をレビュー|モック画面テストは `bash frontend/tests/browser.sh`。レビュー担当・期限は未定|
|STG の初回構築|登録制限、閲覧、投稿、キャッシュ、スロットリングの運用確認を記録|配備先 AWS と許可対象|
|費用監視の実装・運用確認|[001](../Proposal/001-cost.md) の各環境の TTL・API 制限、費用集計、通知 PR と対応手順を検証し [#23](https://github.com/nishidemasami/20261228test/issues/23) に記録|請求タグ・保管先・OIDC・PR 権限の設定、実環境確認待ち。担当と期限は未定|
|過去作品の閲覧|30件を超える場合の導線を決定|ページング方針|
|Terraform 実行ロールの IAM 権限|[承認済みの調査資料](../Architecture/terraform-iam.md) と [CloudFormation 手順案](../Architecture/terraform-bootstrap.md)・[ルート別 IAM YAML](../../terraform/backend/) のレビュー、検証用環境での基盤構築・許可拒否試験・証跡確認を記録（[#14](https://github.com/nishidemasami/20261228test/issues/14)）|検証用 AWS アカウント・リージョン、state バケットの実名と SSM 登録、引き受け元、担当者、期限、証跡保管先が未確定|
|開発環境の Terraform CI/CD 用 OIDC ロールと state 基盤|[004](../Proposal/004-terraform-dev-oidc.md) に基づき、開発環境用 state バケット・SSM、GitHub OIDC Provider、ルート・用途別の CI 専用 IAM ロールと GitHub Environment を構築し、OIDC 認証・backend 初期化・拒否条件の証跡を記録（[#29](https://github.com/nishidemasami/20261228test/issues/29)）|担当は AWS 管理者（人間、自動着手対象外）。開発用 AWS アカウント・リージョン・サービス名、CI 用 OIDC 信頼ポリシーと初回構築権限テンプレート・CI ワークフロー差分の事前レビュー承認、担当者・期限・非公開証跡保管先が未確定|

担当・期限は未定。

- CloudFront 移行の運用確認は対象環境の有無を確認し、既存配信があれば Retain・import 後の plan と疎通を記録する。[003](../Proposal/003-gallery-rust.md) で Rust 再実装を計画。[設計案](../Architecture/003-gallery-rust.md) の #6・#8 をレビューし、#7・#9 の選択と提案・設計の順次承認後に製造する。既存資産保持と新設 STG は別に検証する。
