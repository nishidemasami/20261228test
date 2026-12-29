# CloudFront の管理移行

配信サービスは CloudFront のままです。gallery と review は独立した Terraform ルートです。AWS_REGION は既存バケットと SSM のリージョンに合わせ、環境・ルートごとに別の state を使います。API、バケット本体、SSM は既存スタックが管理します。

## AWS に接続しない検証

Terraform 1.13.5 でリポジトリ直下から実行します。

```sh
set -e
terraform fmt -recursive -check terraform
for root in terraform/gallery terraform/review; do
  terraform -chdir="$root" init -backend=false -lockfile=readonly
  terraform -chdir="$root" validate
  terraform -chdir="$root" test
done
```

## 既存環境の移行

**新しい SAM テンプレートの直接適用や旧スタックの削除は配信を失う危険があります。** AWS の変更は以下の順で環境ごとに実施します。

1. 配備を凍結し、対象アカウント、現行テンプレート、出力、物理 ID、配信設定、バケットポリシーを保存します。Terraform に暗号化・ロック・アクセス制御付きのリモート backend を設定して init します。review の Referer は sensitive でも state と plan に残ります。ログや Git に保存しないでください。
2. デプロイ済みのテンプレートを基に、gallery の Access、PublicCache、ReadPolicy、Distribution または review の ReviewCloudFrontDistribution に DeletionPolicy と UpdateReplacePolicy をそれぞれ Retain として追加します。変更セットでリソース置換や削除がないことを確認し、保持設定のみを先に適用して反映を確認します。review は develop でも必須です。
3. gallery には TF_VAR_bucket と TF_VAR_api_domain を既存の Site バケット名と API Gateway ホスト名で設定します。review には TF_VAR_service_name、TF_VAR_stage と、既存 S3 ポリシーと一致する TF_VAR_secret_referer を安全に注入します。SSM パスは /ステージ/サービス名/ 以下です。旧スタックで別パスを指定していた場合は一致を確認してから進めます。レビュー用 S3 website への通信は従来どおり HTTP であり Referer も平文です。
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

5. terraform plan で作成・削除・置換や予期しない更新がないことを確認します。追加のバケット権限や独自ドメインなどの差分は先にコードへ反映します。移行中止時は旧スタックの管理を維持し、import したアドレスだけを terraform state rm で外します。
6. 保持を確認済みの gallery は、稼働中の Lambda 成果物を維持したまま配信4リソースと旧 Domain 出力のみをスタックから外し、ApiDomain 出力を追加します。現行リポジトリには旧 Lambda ソースがありません。review は配信だけのスタックであることと保持設定を再確認してから旧スタックを廃止します。出力参照先は Terraform の同名出力へ切り替えます。
7. 再度 plan で差分を確認し、配信 ID・ドメインの継続、HTTPS でのトップページ取得、/api/* の転送、S3 への直接アクセス拒否を確認して配備を再開します。
