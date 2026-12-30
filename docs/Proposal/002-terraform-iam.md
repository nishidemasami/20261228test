---
Status: draft
---
# 002 IaC 実行ロールに必要な IAM 権限を文書化する

## 背景と解決したい課題

PR #12 で Rust 問い合わせ API、ギャラリー配信、レビュー資料配信を Terraform 管理に移した。既存環境の取り込みや日常の配備に必要な AWS 権限は、実行主体と操作の組み合わせごとに整理されていない。現在の CI は AWS に接続しないモックテストを使うため、成功しても実際の IAM 権限が足りるかは分からない。

IaC の実行には Terraform または OpenTofu を選べる。採用する CLI とそのバージョンを決め、その組み合わせで実行ロールの権限を調査し、配備担当者がロールを申請でき、レビュー担当者が各権限の必要性を追跡できる資料を作る。提案の承認後に権限表とポリシー例を作成し、検証用 AWS 環境で確認する。実環境へのロール作成や本番適用は別途判断する。

## 選択肢・推奨案・費用とリスク

- **推奨**。操作別に権限を棚卸しし、ルートと環境に応じて対象を絞る。通常の plan、apply、移行時の import・refresh-only、削除・置換を含む例外操作を区別する。移行でのみ必要な権限が判明したら、付与期間と解除方法も記録する。
- 共通の配備ロールに各ルートの権限を集約すると運用は簡単になるが、誤操作や認証情報流出の影響が広がる。分割後の運用負荷とあわせて、権限の重複や統合の可否をレビューする。

|対象|調べる権限と境界|
|---|---|
|[問い合わせ API](../../terraform/api/main.tf)|Lambda の関数と呼び出し許可、API Gateway HTTP API の統合・ルート・ステージ、SSM の DSQL 接続情報とドメイン出力。Lambda に渡す既存実行ロールへの `iam:PassRole` は対象 ARN と `iam:PassedToService=lambda.amazonaws.com` で絞れるか確認する。DSQL 接続権限は Lambda 実行ロール側に整理する。|
|[ギャラリー配信](../../terraform/gallery/main.tf)|CloudFront 配信・OAC・キャッシュポリシー、既存 S3 バケットの参照とバケットポリシー。サイト成果物のアップロード権限は別に扱う。|
|[レビュー資料配信](../../terraform/review/main.tf)|CloudFront 配信と既存 SSM の参照。資料のアップロードとキャッシュ無効化は配信ジョブの権限として分ける。|
|リモート backend と認証|採用する backend に応じて state の読み書き、ロックの取得・解除、暗号化キーへのアクセスを整理する。ロールの信頼ポリシーと権限ポリシーを分け、CI から AWS に接続する構成を採用する場合は OIDC のリポジトリ・ブランチまたは環境の条件を確認する。|

採用した CLI とそのバージョン、AWS Provider の固定版、対象コミットを記録し、各リソース・データソースの操作を AWS の IAM Action に対応付ける。AWS のサービス認可リファレンスで Resource、Condition、依存アクションを確認する。作成前に ARN を指定できない操作や AWS がリソース単位の制約に対応しない操作は、ワイルドカードの理由と利用できる条件を明記する。

特に `plan` と `import` は、AWS リソースの読み取り権限と backend 側のロック・state 操作を別に確認する。レビュー配信の Referer が state に含まれるため、state と保存済み plan の閲覧主体を限定する。検証には担当者の作業時間と検証用リソースの利用料がかかる。対象は事前に合意した検証環境に限り、資料には機密値を記載しない。

|IaC ツールの比較|Terraform|OpenTofu|
|---|---|---|
|CLI|`terraform`|`tofu`|
|ライセンス|[Business Source License 1.1（現行 CLI）](https://github.com/hashicorp/terraform/blob/main/LICENSE)|[Mozilla Public License 2.0](https://github.com/opentofu/opentofu/blob/main/LICENSE)|
|このリポジトリでの検証|現行 CI は Terraform 1.13.5 で `fmt`、`init -backend=false -lockfile=readonly`、`validate`、`test` を実行する。|採用時に `required_version` を満たすバージョンを選び、同じ検証で AWS Provider、ロックファイル、テスト定義の互換性を確認する。|
|既存環境と IAM|現行の移行手順を起点に、採用した backend の state 操作・ロックと AWS リソース操作に必要な権限を確認する。|[移行ガイド](https://opentofu.org/docs/intro/migration/) を参照し、切替前に state をバックアップして backend・ロック・必要な権限と `plan` の差分を検証環境で確認する。|

## 関連 Issue・Workspace・Architecture

- [PR #12](https://github.com/nishidemasami/20261228test/pull/12) と [Terraform の移行手順](../../terraform/README.md) を調査の起点とする。
- [基本設計](../Architecture/README.md) と [Terraform CI](../../.github/workflows/terraform.yaml) を参照する。
- 2026-12-30 時点で GitHub の `Terraform IAM` 検索に該当する Issue は見つからなかった。共有 Workspace の決定記録は未確認。
- 判断者・実施担当・期限は未定。検証用 AWS 環境、backend の構成、ロールの引き受け元を実施前に確定する。

## 完了条件と証跡

1. `docs/Architecture/terraform-iam.md` に、ルート・環境・操作・実行主体ごとの Action、Resource、Condition、用途、根拠を記録し、基本設計と移行手順から参照できる。
2. 権限表と対応する IAM ポリシー例、信頼ポリシー例を用意する。検証済みの必須権限、構成により必要な権限、対象外の権限を区別する。
3. 検証環境で採用したロールにより plan、apply、既存リソースの import、refresh-only と出力確認を実施する。配備権限で別環境のリソースや state を操作できないこと、分離した読み取り用途のロールで AWS リソースを変更できないことも確認する。削除・置換は専用の承認経路または対象外とする判断を記録する。
4. 検証した CLI とそのバージョン、Provider 版、操作、結果、確認できなかった条件を記録し、担当者のレビューを得る。CloudTrail などの証跡から機密情報を除き、記録先を示す。

## 判断履歴（日付・判断者・理由・Status）

|日付|判断者|理由|Status|
|---|---|---|---|
|2026-12-30|未定|Terraform 移行後の権限を確定し、配備と移行に必要な権限を検証するため起案|draft|
