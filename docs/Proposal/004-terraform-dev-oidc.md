---
Status: aprove
---
# 004 開発環境の Terraform CI/CD 用 OIDC ロールと state 基盤を構築・検証する

## 背景と解決したい課題

`main` から `development` ブランチを分岐し、開発環境の Terraform（`terraform/api`、`terraform/gallery`、`terraform/review`）を GitHub Actions から実行するための AWS 側認証基盤と state 基盤を、AWS 管理者（人間）が構築・検証する。

現行の [Terraform 検証ワークフロー](../../.github/workflows/terraform.yaml) は `init -backend=false` で実 AWS に接続せず、`push` トリガーも `main` のみである。また、[Proposal 002](002-terraform-iam.md) と [Terraform 初期構築手順](../Architecture/terraform-bootstrap.md) で整備した `terraform/backend/role-{api,gallery,review}.yaml` は人間用の既存フェデレーション IAM Role を信頼する構成であり、GitHub Actions の OIDC 連携やゼロからの初回構築用権限にはそのまま使えない。

GitHub に長期アクセスキーを保存せず、必要なときだけ短期の AWS 認証情報を取得できる OIDC 連携と環境・ルート分離された state 基盤を開発環境向けに整備し、最小権限と拒否条件を実環境で検証する。

## 選択肢・推奨案・費用とリスク

- **推奨（採用）**：AWS 管理者（人間）が CloudFormation の変更セットレビューを経て、開発環境専用の state 基盤（`Stage=develop`）と GitHub Actions 用 OIDC Provider、およびルート×用途別（6 系統）の CI 専用 IAM ロールを構築し、まず変更を伴わない範囲で認証・backend 初期化・拒否条件を検証する。
  - **ブランチと Stage の対応**：GitHub の開発ブランチ名は `development`、Terraform の `Stage` は現行規約どおり `develop` とする。`development` を採用する場合は CI ワークフロー側のブランチ指定も別途調整する。
  - **state 基盤**：[terraform/backend/template.yaml](../../terraform/backend/template.yaml) を用いて `<service>-develop-tfstate` スタックを作成（既存がある場合は重複作成せず設定を確認）し、バージョニング・暗号化（SSE-S3）・パブリックアクセスブロック・保持設定・終了保護および SSM `/develop/<service>/terraform/StateBucketName` を確認する。配信用 S3 や月次費用保管用 S3 とは共用しない。
  - **GitHub OIDC Provider**：対象アカウントに `token.actions.githubusercontent.com`（Audience: `sts.amazonaws.com`）が既存なら再利用し、未作成なら CloudFormation または承認手順で作成する。月次費用集計用ロール自体は流用しない。
  - **CI 専用ロール・GitHub Environment 分離**：通常運用ロールは人間用ロールと共有せず、以下の 6 系統（ルート×用途）に分離する。下表の全 GitHub Environment で「Deployment branches and tags」を `development` ブランチのみに制限し、タグは許可しない。apply 用にはさらに承認者による保護ルールを設定する。

| Terraform ルート | plan 用 | apply 用 |
|---|---|---|
| api | `development-api-plan` | `development-api-apply` |
| gallery | `development-gallery-plan` | `development-gallery-apply` |
| review | `development-review-plan` | `development-review-apply` |

  - **信頼ポリシーと権限境界**：`aud`・`sub`（ID 付き不変 subject 形式を想定し、実 OIDC claim を確認して一致させる）・`ref`（`refs/heads/development`）を厳密一致させ、ワイルドカードに緩めない。state 本体の削除、IAM 管理、別環境の state アクセス、基盤スタックの変更は通常 CI に許可しない。`iam:PassRole` は必要な場合のみ対象 ARN と Lambda サービスに限定する。
  - **前提となる設計差分**：CI 専用の信頼ポリシー用 CloudFormation テンプレート、ゼロからの初回構築に必要な期限・対象限定の最小権限、および AWS 接続ジョブ（対象ジョブのみ `permissions: id-token: write` を付与）の差分を先にレビュー・承認してからロール作成に進む。
- **非推奨案**：長期アクセスキーの GitHub 登録、月次費用集計用ロールや人間用ロールの流用、単一ロールへの全ルート・plan/apply 権限集約は、認証情報流出や誤操作時の影響範囲が広がるため採らない。
- **費用とリスク**：
  - 開発環境用 state バケット（S3）と SSM パラメーターの維持費は軽微だが、検証作業の管理者工数がかかる。
  - 既存アカウント・既存スタックとの誤認、OIDC claim 条件の緩和による意図しないブランチ／Environment からの引き受け、および実アカウント ID・実ロール ARN・state 内容・トークン等の公開 Issue／リポジトリへの漏洩がリスクとなる。これらは変更セットの事前レビュー、拒否試験、および非公開管理資料への証跡保管で抑制する。
- **対象外**：本番環境（`release` / `prod`）の構築やデプロイ、既存スタックの削除・置換、および初回アプリケーション資源の作成・更新・削除（承認済み Terraform plan の確認後に別途実施）。

## 関連 Issue・Workspace・Architecture

- 実施タスク：[#29 【人間作業・AWS管理者】開発環境のTerraform CI/CD用OIDCロールとstate基盤を構築・検証する](https://github.com/nishidemasami/20261228test/issues/29)（担当：AWS 管理者（人間）、担当者・期限は未定。AWS コンソール・IAM・CloudFormation 操作と実環境検証を伴うため自動着手対象外）
- 関連 Proposal・Issue：[Proposal 002](002-terraform-iam.md)、[#14 Terraform IAM 権限調査・検証](https://github.com/nishidemasami/20261228test/issues/14)
- 関連 Architecture：[基本設計](../Architecture/README.md#配信の構成管理)、[Terraform 初期構築手順](../Architecture/terraform-bootstrap.md)、[Terraform IAM 権限表](../Architecture/terraform-iam.md)、[Terraform 移行・backend 手順](../../terraform/README.md)
- 共有 Workspace の決定記録は 2026-12-31 時点で未確認。

## 完了条件と証跡

[#29](https://github.com/nishidemasami/20261228test/issues/29) の以下すべてを確認し、証跡を記録してから `done` にする。

1. 開発環境用 state バケットと SSM パラメーター（`/develop/<service>/terraform/StateBucketName`）の準備・設定確認が完了している。
2. GitHub OIDC Provider と必要な CI 専用 Terraform ロール／権限ポリシーを管理者が作成し、CloudFormation 管理下にある。
3. 各ロールが対象リポジトリ・開発ブランチ（`development`）・対象 Environment および必要最小限の権限に限定されている。
4. 長期アクセスキーを使わずに OIDC 認証（`aws sts get-caller-identity`）と [terraform/backend/init.sh](../../terraform/backend/init.sh) を用いた backend 初期化／ロック確認が成功した。
5. GitHub 側で他ブランチ・タグからの実行と承認前の apply ジョブの開始が阻止されることを確認した。AWS 側では、信頼条件に合わないブランチ／Environment からのロール引き受け、別環境／別ルートへのアクセス、plan ロールによるリソースや state 本体の変更が拒否されることを個別に確認した。
6. 次工程の初回 Terraform plan / apply に必要な残件、証跡の保管先、担当者を記録し、未確認事項を明記した。

証跡には作業日、対象コミット、CloudFormation の結果、GitHub Actions の実行 URL、検証結果と未確認事項を含める。実 AWS アカウント ID、実ロール ARN、state 内容、トークン、認証情報等は公開リポジトリや公開 Issue に転記せず、安全な非公開の管理資料に保管する。

## 判断履歴（日付・判断者・理由・Status）

|日付|判断者|理由|Status|
|---|---|---|---|
|2026-12-31|NISHIDE,Masami|[#29](https://github.com/nishidemasami/20261228test/issues/29) の開発環境 Terraform CI/CD 用 OIDC ロールと state 基盤の構築・検証方針を承認。Proposal 004 として格納し、実施と検証は [#29](https://github.com/nishidemasami/20261228test/issues/29) で追跡する|aprove|
