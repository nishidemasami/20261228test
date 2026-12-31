# CloudFront の管理移行

既存環境の差分ゼロ移管には費用対策導入前の `c95180d` の定義を使用する。移管完了後に現行定義で別途 plan し、gallery・review の静的配信用ポリシー作成と関連付け、api のステージ制限更新を確認する。review にも CachePolicy の作成・取得・更新権限が必要。ギャラリーの既存 SAM スタックは Rate=10、Burst=100 を明示し、旧 Lambda の成果物を保持して変更セットを確認する。

配信サービスは CloudFront のままです。api、gallery、review は独立した Terraform ルートです。AWS_REGION は既存バケットと SSM のリージョンに合わせ、環境・ルートごとに別の state を使います。Rust API とそのドメイン出力は api、バケット本体と DSQL 関連の SSM は既存スタックが管理します。

環境・ルート別の実行権限と検証状況は [Terraform IAM](../docs/Architecture/terraform-iam.md) を参照してください。

## AWS に接続しない検証

Terraform 1.13.5 でリポジトリ直下から実行します。

```sh
set -e
terraform fmt -recursive -check terraform
for root in terraform/api terraform/gallery terraform/review; do
  terraform -chdir="$root" init -backend=false -lockfile=readonly
  terraform -chdir="$root" validate
  terraform -chdir="$root" test
done
```

## S3 backend の初期化

Terraform 1.10 以降の S3 ネイティブロックを使用します。CI の検証版は 1.13.5 です。各サービス・環境に state 専用バケットを1つ用意し、default workspace で `<stage>/<root>/terraform.tfstate` と同じキーの末尾に `.tflock` を付けたロックを使います。配信用バケットとは分けます。

[インフラ規約](../docs/Architecture/00000003_インフラ規約と実装例.md) に従い、独立した [CloudFormation テンプレート](backend/template.yaml) の論理 ID を `StateBucket`、スタック名を `<service>-<stage>-tfstate` とし、物理名は CloudFormation が生成します。バケットはバージョニング、SSE-S3、公開ブロック、所有者強制を有効にし、スタック削除・置換時にも保持します。SSM の String パラメーター `/<stage>/<service>/terraform/StateBucketName` が物理名を保持します。

新規環境では基盤管理者が対象アカウントとリージョンを確認し、リポジトリ直下で次の例を実行します。既存の state バケットを使う場合は実バケットと既存キーを確認し、同じ SSM パスにバケット名を登録します。

```bash
# AWS_REGION は対象リージョンを指定しておく
export TF_VAR_stage=develop TF_VAR_service_name=programi
aws sts get-caller-identity
aws cloudformation deploy --region "$AWS_REGION" \
  --stack-name "${TF_VAR_service_name}-${TF_VAR_stage}-tfstate" \
  --template-file terraform/backend/template.yaml \
  --parameter-overrides Stage="$TF_VAR_stage" ServiceName="$TF_VAR_service_name"
```

管理者は [初期構築手順](../docs/Architecture/terraform-bootstrap.md#4-terraform-実行ロールとポリシーの作成) に従い、[api](backend/role-api.yaml)、[gallery](backend/role-gallery.yaml)、[review](backend/role-review.yaml) の実行ロール用 CloudFormation YAML を取得し、環境・ルート・用途ごとに別スタックで作成します。AWS 実機の認可確認は未完了です。

次に、対象ルートの実行ロールで [初期化スクリプト](backend/init.sh) を実行します。引数は環境（develop または release）、サービス名、ルート（api、gallery または review）です。環境ごとに別の作業ディレクトリを使い、tfvars の環境・サービス名、gallery のバケットと API ドメインも照合してください。

```bash
terraform/backend/init.sh "$TF_VAR_stage" "$TF_VAR_service_name" api
terraform -chdir=terraform/api state list
```

既存のローカル state や別 backend から移行する場合は、変更を凍結し、暗号化したバックアップと移行先の空きを確認します。上記スクリプトは移行を自動承認しません。元の作業ディレクトリでスクリプト末尾の4つの backend 設定を同じ値で指定し、`terraform init -migrate-state` で移行します。移行前後のリソース一覧と plan を照合し、意図せず空の state が表示されたら apply を中止してください。

## 既存環境の移行

**新しい SAM テンプレートの直接適用や旧スタックの削除は配信を失う危険があります。** AWS の変更は以下の順で環境ごとに実施します。

1. 配備を凍結し、対象アカウント、現行テンプレート、出力、物理 ID、配信設定、バケットポリシーを保存します。Terraform に暗号化・ロック・アクセス制御付きのリモート backend を設定して init します。review の Referer は sensitive でも state と plan に残ります。ログや Git に保存しないでください。
2. デプロイ済みのテンプレートを基に、gallery の Access、PublicCache、ReadPolicy、Distribution または review の ReviewCloudFrontDistribution に DeletionPolicy と UpdateReplacePolicy をそれぞれ Retain として追加します。変更セットでリソース置換や削除がないことを確認し、保持設定のみを先に適用して反映を確認します。review は develop でも必須です。
3. gallery には TF_VAR_bucket と TF_VAR_api_domain を既存の Site バケット名と API Gateway ホスト名で設定します。review には TF_VAR_service_name、TF_VAR_stage と、既存 S3 ポリシーと一致する TF_VAR_secret_referer を安全に注入します。既存の CloudFront 配信に共通タグや `["TLSv1.2"]` 以外の `OriginSSLProtocols`（例: CloudFormation 省略時の旧既定値）が設定されている場合は、移管完了まで `tags` と `origin_ssl_protocols` を現行値に合わせて差分ゼロで取り込み、移管後に別途 `["TLSv1.2"]` へ引き上げます。review の旧スタックで指定した **SSM パラメーター名** を確認し、値ではなくパスを以下のように環境別の terraform.tfvars に設定します。旧既定値は release でも develop を参照していました。下記の例は実際のパスに置き換え、各参照先を旧配信と照合してください。省略した項目だけが /<stage>/<service_name>/ 配下を使います。

```hcl
ssm_paths = {
  ReviewWebsiteURL = "/develop/example/retained/ReviewWebsiteURL"
  ReviewBucketName = "/develop/example/retained/ReviewBucketName"
  ApiGatewayDomain = "/develop/example/api/ApiGatewayDomain"
}
```

4. 変更を凍結したまま、該当ルートで既存 ID を import します。この段階では apply しません。

```sh
# terraform/gallery
terraform import aws_cloudfront_origin_access_control.site "$OAC_ID"
terraform import aws_cloudfront_cache_policy.public "$CACHE_POLICY_ID"
terraform import aws_cloudfront_distribution.site "$GALLERY_ID"
terraform import aws_s3_bucket_policy.read "$TF_VAR_bucket"

# terraform/review
terraform import aws_cloudfront_distribution.review "$REVIEW_ID"
```

5. gallery・review では管理対象のリソース差分ゼロを必須とします。各ルートで通常の plan を確認し、出力の追加以外に作成・変更・置換・削除があれば中断します。既存の権限や独自ドメイン等はコードに反映して再確認します。通常の apply は実行しません。次に refresh-only の計画を確認し、その保存済み計画だけを適用して state に出力を保存します。

```sh
terraform plan
# リソース差分ゼロを確認後
terraform plan -refresh-only -out=outputs.tfplan
terraform show outputs.tfplan
# 意図しないドリフトがない場合だけ実行。保存済み計画には refresh-only が含まれる
terraform apply outputs.tfplan
terraform output
terraform plan -detailed-exitcode
```

   最後の終了コードが 0 で、gallery の Domain・DistributionId、review の ReviewBucketName・CloudFrontDomainName・ReviewCloudFrontDistributionId が旧環境と一致した場合のみ切り替えます。plan ファイルは機密扱いとし確認後に破棄します。中止時は旧スタックの管理を維持し、今回取り込んだアドレスだけを terraform state rm で外します。

6. 保持を確認済みの gallery は、稼働中の Lambda 成果物を維持したまま配信4リソースと旧 Domain 出力のみをスタックから外し、ApiDomain 出力を追加します。現行リポジトリには旧 Lambda ソースがありません。review は配信だけのスタックであることと保持設定を再確認してから旧スタックを廃止します。出力参照先は Terraform の同名出力へ切り替えます。
7. 再度 plan で差分を確認し、配信 ID・ドメインの継続、HTTPS でのトップページ取得、/api/* の転送、S3 への直接アクセス拒否を確認して配備を再開します。

## Rust 問い合わせ API

API は terraform/api → terraform/review の順で扱います。ギャラリーの API は別サービスです。api/template.local.yaml は SAM ローカル結合テスト専用です。

リポジトリ直下で cargo-lambda と Zig を用意し、既定の arm64 では次のようにビルドします。

```sh
cargo lambda build --release --arm64 --bin bootstrap --output-format zip
export TF_VAR_lambda_zip="$PWD/target/lambda/bootstrap/bootstrap.zip"
unzip -l "$TF_VAR_lambda_zip"
```

ZIP 直下に実行可能な bootstrap が必要です。x86_64 は --arm64 を外して対象 CPU を合わせます。環境別の変数で service_name、stage、function_name、api_name、cors_origin を指定します。db_role_parameter と dsql_endpoint_parameter には db スタックが出力する DbConnectLambdaRole と DSQLEndpoint の SSM 名を指定します。既存環境では物理名・CORS・アーキテクチャを現行値に合わせます。

既存 API の移管は上記と同じ凍結・保持・取り込み・管理解除の順です。SAM 展開後のテンプレートで Lambda、権限、HTTP API、ステージ、SSM パラメーターの保持を確認します。OpenAPI 内のルートと統合は API ごと保持し、API Gateway からそれぞれの ID を取得します。

SAM で作成された既存リソースには `lambda:createdBy = "SAM"`（Lambda）や `httpapi:createdBy = "SAM"`（HTTP API・ステージ）とスタック共通タグが付与されるため、移行時は `preserve_sam_tags = true` および既存の `tags` を設定します。また、稼働中の Lambda ZIP を `aws lambda get-function --function-name "$TF_VAR_function_name" --query 'Code.Location' --output text` から取得して `TF_VAR_lambda_zip` に指定し、`openssl dgst -sha256 -binary "$TF_VAR_lambda_zip" | openssl base64` が現行 Lambda の `CodeSha256` と一致することを確認します。

```sh
# terraform/api
terraform import aws_lambda_function.api "$TF_VAR_function_name"
terraform import aws_apigatewayv2_api.http "$API_ID"
terraform import aws_apigatewayv2_stage.default "$API_ID/"'$default'
terraform import aws_apigatewayv2_integration.lambda "$API_ID/$INTEGRATION_ID"
terraform import aws_apigatewayv2_route.proxy "$API_ID/$ROUTE_ID"
terraform import aws_lambda_permission.gateway "$TF_VAR_function_name/$STATEMENT_ID"
terraform import aws_ssm_parameter.domain "/$TF_VAR_stage/$TF_VAR_service_name/api/ApiGatewayDomain"
```

`aws_lambda_function` の `filename` と `source_code_hash` は AWS API から import 時に復元されないため、import 直後の `terraform plan` では `aws_lambda_function.api` にこれら2属性のインプレース更新差分のみが表示されます。他リソースおよび他属性に作成・変更・置換・削除がないこと、かつ `TF_VAR_lambda_zip` の SHA-256 が現行 Lambda の `CodeSha256` と一致することを確認した上で、保存済み計画を適用して state にコード参照と出力を記録し、再実行した `terraform plan -detailed-exitcode` の終了コードが `0` かつ `ApiGatewayDomain` が旧環境と一致した場合のみ旧スタックから管理を外します。

```sh
terraform plan -out=import-sync.tfplan
terraform show import-sync.tfplan
# aws_lambda_function.api の filename / source_code_hash 更新と出力追加のみであることを確認後に実行
terraform apply import-sync.tfplan
rm -f import-sync.tfplan
terraform output
terraform plan -detailed-exitcode
```

移行後は SSM ドメインの一致と CORS プリフライト、テスト環境での問い合わせ処理を確認します。モックテストは AWS 接続、ビルド済みバイナリの実行、実環境の差分を検証しません。
