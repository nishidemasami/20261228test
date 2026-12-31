# Terraform 実行ロールの IAM 権限

[Issue #14](https://github.com/nishidemasami/20261228test/issues/14) / [Proposal 002](../Proposal/002-terraform-iam.md)
調査資料として承認済み。以下の権限は固定版 Provider のソースと認可資料から得た候補で、AWS での要否と境界は検証待ち。

[PR #17](https://github.com/nishidemasami/20261228test/pull/17) のマージ後の承認は、3ルートの権限表、ポリシー例、検証手順を実機検証の基礎資料として採用する判断を指す。検証用 AWS 環境と引き受け元の確定、実機結果のレビュー、本番ロールの作成・適用は、それぞれ別途判断する。

## 環境と実行主体

|環境|対象アカウント・リージョン|backend と引き受け元|
|---|---|---|
|検証|既存環境から分離した AWS アカウントを候補とする。アカウント・リージョン・破棄可能な既存リソースは未確定|SSE-S3・バージョニング付き S3 とネイティブロック。バケットの実名、引き受け元 ARN、担当・期限は未定|
|develop|既存環境のアカウント・実 ARN を棚卸ししてから導入を判断|ルート別 state とロール。検証用の認証経路と分離|
|release|環境固有の ID・ARN・SSM パスを使う。専用アカウントを推奨|環境専用 state とロール。ロールの作成・適用は別途判断|

- 各環境で api、gallery、review ごとに AWS リソースの読み取りロールと配備ロールを分離する。新規作成用権限は検証アカウントで期限付きとし、生成 ID の取得後に実 ARN に切り替える。通常の配備は既存 ID に限定する。
- 現行 CI は AWS に接続しない。各ルートの [S3 backend](../../terraform/README.md#s3-backend-の初期化) は環境・サービス別のバケット内にルート別のキーを持つ。実行前に対象アカウントと引き受け元、リージョン、バケットとキー、ロック方式、鍵、対象外の比較用リソースを AWS 管理担当と合意する。
- review の `ssm_paths` に旧環境のパスが残る場合、その参照は環境分離の例外になる。厳格な環境分離には環境内への参照先の移行が必要。互換性のために例外を承認する場合は対象 ARN・有効期限・理由を記録し、拒否試験で使う別環境のパラメーターと区別する。

|操作|AWS リソースの権限|S3 backend の権限|
|---|---|---|
|通常の `plan` と `plan -refresh-only`|実行ルートの読み取り|state 読み取りとロック|
|CLI `import`|実行ルートの読み取り。取り込み対象、既存 state 内リソース、データソースを参照|state 読み書きとロック。移行ロールの書き込みは期間限定|
|保存済み refresh-only 計画の `apply`|実行ルートの読み取り|state 読み書きとロック。CLI import と同じ移行ロールを利用可|
|通常の `apply`|読み取りと計画に必要な作成・更新。削除・置換は別承認|state 読み書きとロック|
|`terraform output`|なし|state 読み取り|

ここでの読み取りは AWS 管理対象に対する区分。ロックオブジェクトの作成・削除を含む。CLI import と、import ブロックを含む通常の apply は別経路として扱う。

## api

ARN 中の `<account>`、`<region>`、`<api-id>` などは環境ごとの実値に置き換える。以下は商用 AWS パーティション。HTTP API 管理 ARN のアカウント欄は空で、実行 ARN `execute-api` とは形式が異なる。表の「—」は追加の Condition を示していない箇所。

|操作・用途|IAM Action|Resource|Condition・根拠|
|---|---|---|---|
|読み取り。Lambda 本体・最新バージョン・設定・タグ・呼び出し許可| `lambda:GetFunction`, `lambda:ListVersionsByFunction`, `lambda:ListTags`, `lambda:GetPolicy`, `lambda:GetFunctionCodeSigningConfig` | `arn:aws:lambda:<region>:<account>:function:<name>` | —。ZIP の署名設定取得は Provider が対応リージョンで実施。関数の取得にはコード取得用 URL が含まれる|
|作成・更新。ZIP 配備と設定変更・待機| `lambda:CreateFunction`, `lambda:UpdateFunctionCode`, `lambda:UpdateFunctionConfiguration` | 同じ関数 ARN | —。既存環境の通常ロールから `CreateFunction` は外す。コードの保管先はローカル ZIP|
|タグの設定・削除| `lambda:TagResource`, `lambda:UntagResource` | 同じ関数 ARN | タグ変更時のみ。作成時タグには TagResource も候補|
|API Gateway のサービスプリンシパルを許可| `lambda:AddPermission` | 同じ関数 ARN | `StringEquals` の `lambda:Principal = apigateway.amazonaws.com`。呼び出し元 API は Lambda リソースポリシーの SourceArn で制限する|
|既存実行ロールの受け渡し| `iam:PassRole` | `arn:aws:iam::<account>:role/<path-and-lambda-role>` | `iam:PassedToService = lambda.amazonaws.com`。DB スタックの SSM 値と正確に照合|
|HTTP API・統合・ルート・ステージの取得と更新| `apigateway:GET`, `apigateway:PATCH` | `arn:aws:apigateway:<region>::/apis/<api-id>` とその `/integrations/<integration-id>`, `/routes/<route-id>`, `/stages/$default` | —。GET は読み取り。ステージ参照時も Provider が親 API を取得|
|HTTP API の新規作成| `apigateway:POST` | `arn:aws:apigateway:<region>::/apis` | `apigateway:Request/ApiName` を環境固有の名前に限定する候補。作成時のみ|
|統合・ルート・ステージの新規作成| `apigateway:POST` | 作成後の親 API ARN に `/integrations`, `/routes`, `/stages` を付加したコレクション ARN | —。子 ID が発行されるまで GET/PATCH は該当する子パスのみに ID ワイルドカードが必要になる場合がある。親 API ID の確定後に付与|
|取得・更新時のタグ操作| `apigateway:GET`, `apigateway:POST`, `apigateway:DELETE` | `arn:aws:apigateway:<region>::/tags/<URLエンコード済みのAPIまたはステージARN>` | 実際のタグ呼び出しを検証して絞る。DELETE はタグ解除に限る。REST API 管理パスは対象外|
|DB の実行ロール・エンドポイントの入力| `ssm:GetParameter` | `arn:aws:ssm:<region>:<account>:parameter/<入力パス>` を2件 | —。SSM 名の先頭のスラッシュは ARN の `parameter/` と重複させない|
|ドメイン出力の取得とタグ取得| `ssm:GetParameter`, `ssm:ListTagsForResource` | 同じ形式で `<stage>/<service>/api/ApiGatewayDomain` の1件 | —。管理対象の値・タグを読む|
|ドメイン出力のメタデータ| `ssm:DescribeParameters` | `*` | `aws:RequestedRegion = <region>`。ARN 絞り込み非対応。Provider の名前フィルターは IAM の境界にならず、同一リージョンの他パラメーターのメタデータを列挙できる|
|ドメイン出力の作成・更新とタグ変更| `ssm:PutParameter`, `ssm:AddTagsToResource`, `ssm:RemoveTagsFromResource` | ドメイン出力の ARN 1件 | —。タグ付き作成・タグ変更に応じて付与|

関数名だけで既存 Lambda を読み取ると、Provider は [最新バージョンの取得](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/lambda/function.go#L2205) で [ListVersionsByFunction](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/lambda/function.go#L1350) を呼ぶ。読み取りロールでも対象関数への許可を確認する。通常の更新待機は GetFunction を使う。将来 `publish = true` を設定する場合は、[バージョン発行と待機](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/lambda/function.go#L1130) の `lambda:PublishVersion` と `lambda:GetFunctionConfiguration` を再評価する。

根拠は [api の定義](../../terraform/api/main.tf)、Provider の [Lambda function](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/lambda/function.go)・[permission](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/lambda/permission.go)・[API Gateway v2](https://github.com/hashicorp/terraform-provider-aws/tree/v6.75.0/internal/service/apigatewayv2)・[SSM parameter](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/ssm/parameter.go)。認可は [Lambda](https://docs.aws.amazon.com/service-authorization/latest/reference/list_awslambda.html)、[API Gateway Management](https://docs.aws.amazon.com/service-authorization/latest/reference/list_amazonapigatewaymanagement.html)、[Systems Manager](https://docs.aws.amazon.com/service-authorization/latest/reference/list_awssystemsmanager.html)、[PassRole](https://docs.aws.amazon.com/IAM/latest/UserGuide/id_roles_use_passrole.html) を参照。

## gallery と review

|ルート・操作・用途|IAM Action|Resource|Condition・根拠|
|---|---|---|---|
|両方。配信の読み取りとデプロイ完了待機| `cloudfront:GetDistribution`, `cloudfront:ListTagsForResource` | `arn:aws:cloudfront::<account>:distribution/<id>` | —。各ルートは自身が管理する配信 ID のみ|
|両方。配信の既存設定とタグの更新| `cloudfront:UpdateDistribution`, `cloudfront:TagResource`, `cloudfront:UntagResource` | 同じ配信 ARN | —。タグ操作はタグ変更時|
|両方。配信の新規作成| `cloudfront:CreateDistribution` とタグ付き作成に必要な `cloudfront:TagResource` | 作成は `*`。タグは作成時だけ `arn:aws:cloudfront::<account>:distribution/*` を候補とする | Provider の API 呼び出し名は `CreateDistributionWithTags`。IAM では CreateDistribution と TagResource の組を検証。生成 ID が作成時に未知。新規作成は専用アカウントで期間限定とし、環境タグ条件と作成時タグ認可を検証する|
|両方。キャッシュポリシー取得・更新| `cloudfront:GetCachePolicy`, `cloudfront:UpdateCachePolicy` | `arn:aws:cloudfront::<account>:cache-policy/<id>`（gallery は public・static の2件、review は static の1件） | —。Get は読み取り|
|両方。キャッシュポリシーの新規作成| `cloudfront:CreateCachePolicy` | `*` | 生成 ID と ARN による作成時の絞り込みができない。検証アカウント・期間で制限|
|gallery。OAC 取得・更新| `cloudfront:GetOriginAccessControl`, `cloudfront:UpdateOriginAccessControl` | `arn:aws:cloudfront::<account>:origin-access-control/<id>` | —。Get は読み取り|
|gallery。OAC の新規作成| `cloudfront:CreateOriginAccessControl` | `*` | 生成 ID と ARN による作成時の絞り込みができない。検証アカウント・期間で制限|
|gallery。既存バケットとポリシー取得| `s3:ListBucket`, `s3:GetBucketWebsite`, `s3:GetBucketPolicy` | `arn:aws:s3:::<gallery-bucket>` | `s3:ResourceAccount = <account>` を候補とする。HeadBucket は ListBucket で認可。SDK のリージョン取得も HeadBucket。GetBucketWebsite は Provider が試行し失敗時は警告|
|gallery。配信用バケットポリシー変更| `s3:PutBucketPolicy` | 同じバケット ARN | `s3:ResourceAccount = <account>` を候補とする。ポリシー中の CloudFront Principal と SourceArn は plan で確認|
|review。3つの既存オリジン情報を参照| `ssm:GetParameter` | `ReviewWebsiteURL`、`ReviewBucketName`、`ApiGatewayDomain` の実パスに対応する SSM ARN 各1件 | —。各環境の `ssm_paths` を反映。既定入力は String を想定|

根拠は [gallery](../../terraform/gallery/main.tf)、[review](../../terraform/review/main.tf)、Provider の [CloudFront](https://github.com/hashicorp/terraform-provider-aws/tree/v6.75.0/internal/service/cloudfront)・[S3 bucket data source](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/s3/bucket_data_source.go)・[bucket policy](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/s3/bucket_policy.go)・[SSM data source](https://github.com/hashicorp/terraform-provider-aws/blob/v6.75.0/internal/service/ssm/parameter_data_source.go)。認可は [CloudFront](https://docs.aws.amazon.com/service-authorization/latest/reference/list_amazoncloudfront.html) と [S3](https://docs.aws.amazon.com/service-authorization/latest/reference/list_amazons3.html) を参照。

## State と配信・実行時の権限

|主体・用途|Action|Resource|Condition・根拠|
|---|---|---|---|
|初期化スクリプト。バケット名の取得| `ssm:GetParameter` | `arn:aws:ssm:<region>:<account>:parameter/<stage>/<service>/terraform/StateBucketName` | 当該環境の String 1件。基盤管理者が別途 CloudFormation で作成する。CloudFormation の操作権限は Terraform 実行ロールの対象外|
|backend 利用者。キーの一覧| `s3:ListBucket` | state バケット ARN | `s3:prefix` を state キーに限定する候補。default workspace 専用の例。init 時の workspace 探索に使う専用 prefix も許可候補|
|backend 利用者。state 読み取り| `s3:GetObject` | 環境・ルート専用の state オブジェクト ARN | —。plan でも全 state を読めるため参照者を限定|
|移行・配備ロール。state 更新| `s3:PutObject` | 同じ state オブジェクト ARN | —。state 本体の DeleteObject は通常経路から外す|
|backend 利用者。ネイティブロック| `s3:GetObject`, `s3:PutObject`, `s3:DeleteObject` | 同じキーに `.tflock` を付けたオブジェクト ARN | `use_lockfile = true`。plan ロールも取得・解除を行う|
|backend 利用者。SSE-KMS を選んだ場合| `kms:Decrypt`, `kms:GenerateDataKey`、backend 設定に応じて `kms:Encrypt` | 環境固有の KMS キー ARN | キーポリシーも必要。`kms:ViaService = s3.<region>.amazonaws.com` と暗号化コンテキストの絞り込みは Bucket Key の有無を踏まえて検証。ロックも暗号化対象|
|Lambda 実行ロール| `dsql:DbConnect` と `logs:CreateLogGroup`, `logs:CreateLogStream`, `logs:PutLogEvents` | DSQL クラスターの ARN。ログは現行の AWS 管理ポリシーが `*` | 信頼先は `lambda.amazonaws.com`。[DB スタック](../../db/template.yaml) 管理。DSQL の SQL 権限は DB 側|
|API Gateway の実行時呼び出し| `lambda:InvokeFunction` | 対象関数 ARN | 関数のリソースポリシーで API Gateway のサービスプリンシパルと対象 API の `execute-api` SourceArn を指定|
|gallery 配信の S3 オリジン読み取り| `s3:GetObject` | gallery バケット内の配信オブジェクト | バケットポリシーで CloudFront と対象 Distribution の `AWS:SourceArn` を指定|
|gallery・review の成果物配信ジョブ| `s3:ListBucket`、対象オブジェクトへの `s3:PutObject`。sync の比較・削除設定に応じて `s3:GetObject`、`s3:DeleteObject` | ルート別の配信バケットと配備先キーまたは prefix | 一覧の `s3:prefix` を使う場合は sync 時の指定に合わせる。削除は採用時のみ。review へは必要な出力だけを渡し、state は共有しない|
|配信ジョブ。キャッシュ無効化| `cloudfront:CreateInvalidation`、待機時のみ `cloudfront:GetInvalidation` | 配信対象の Distribution ARN | —。ジョブで無効化する場合のみ|

S3 backend は [Terraform S3 backend の権限](https://developer.hashicorp.com/terraform/language/backend/s3#permissions-required) を参照。実行主体は backend と Provider の両方で接続先を照合する。別ロールを引き受ける構成では両方の引き受け元と権限を個別に検証する。SSE-S3 を採用する場合は KMS 権限が不要。DynamoDB ロックはこの構成案の対象外。api と review は SSM の `insecure_value` を参照する。Provider 6.75.0 は SecureString の場合にこの属性を空にするため、既存パラメーターの型が String であることを確認する。SecureString に切り替える場合は参照属性、機密値の伝播、対象キーの `kms:Decrypt` を再評価する。

## ポリシー例

JSON は検証用の置換例。各表の読み取り、操作差分、backend の各 Statement を組み合わせる。本番適用前に権限境界、SCP、バケット・キーのポリシーを含めてレビューする。

api 配備ロールへ追加する PassRole と呼び出し許可の例。

```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": "iam:PassRole",
      "Resource": "arn:aws:iam::111122223333:role/example-validation-lambda",
      "Condition": {"StringEquals": {"iam:PassedToService": "lambda.amazonaws.com"}}
    },
    {
      "Effect": "Allow",
      "Action": "lambda:AddPermission",
      "Resource": "arn:aws:lambda:ap-northeast-1:111122223333:function:example-validation-api",
      "Condition": {"StringEquals": {"lambda:Principal": "apigateway.amazonaws.com"}}
    }
  ]
}
```

review の AWS リソース読み取り部分の例。配備時は表の Distribution 更新権限と `cloudfront:UpdateCachePolicy` を加える。

```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": ["cloudfront:GetDistribution", "cloudfront:ListTagsForResource"],
      "Resource": "arn:aws:cloudfront::111122223333:distribution/EXAMPLE"
    },
    {
      "Effect": "Allow",
      "Action": "cloudfront:GetCachePolicy",
      "Resource": "arn:aws:cloudfront::111122223333:cache-policy/EXAMPLE-STATIC"
    },
    {
      "Effect": "Allow",
      "Action": "ssm:GetParameter",
      "Resource": [
        "arn:aws:ssm:ap-northeast-1:111122223333:parameter/develop/example/retained/ReviewWebsiteURL",
        "arn:aws:ssm:ap-northeast-1:111122223333:parameter/develop/example/retained/ReviewBucketName",
        "arn:aws:ssm:ap-northeast-1:111122223333:parameter/develop/example/api/ApiGatewayDomain"
      ]
    }
  ]
}
```

review の plan ロールに付ける S3 backend 側の例。`example-validation-tfstate` は SSM に登録された実名に置き換える。移行・配備ロールでは state 本体への PutObject を別 Statement で追加する。gallery と api には別のキーを指定する。この例の backend 設定は `key = "develop/review/terraform.tfstate"`、`workspace_key_prefix = "develop/review/workspaces"`、`use_lockfile = true` を想定。init 時の ListBucket の Prefix を実機で照合する。

```json
{
  "Version": "2012-10-17",
  "Statement": [
    {
      "Effect": "Allow",
      "Action": "ssm:GetParameter",
      "Resource": "arn:aws:ssm:ap-northeast-1:111122223333:parameter/develop/example/terraform/StateBucketName"
    },
    {
      "Effect": "Allow",
      "Action": "s3:ListBucket",
      "Resource": "arn:aws:s3:::example-validation-tfstate",
      "Condition": {"StringEquals": {"s3:prefix": [
        "develop/review/terraform.tfstate", "develop/review/workspaces/"
      ]}}
    },
    {
      "Effect": "Allow",
      "Action": "s3:GetObject",
      "Resource": "arn:aws:s3:::example-validation-tfstate/develop/review/terraform.tfstate"
    },
    {
      "Effect": "Allow",
      "Action": ["s3:GetObject", "s3:PutObject", "s3:DeleteObject"],
      "Resource": "arn:aws:s3:::example-validation-tfstate/develop/review/terraform.tfstate.tflock"
    }
  ]
}
```

Terraform 実行ロールの信頼ポリシー例。実際の担当者用フェデレーションロールを指定し、引き受け元でも対象ロールへの `sts:AssumeRole` を許可する。

```json
{
  "Version": "2012-10-17",
  "Statement": [{
    "Effect": "Allow",
    "Principal": {"AWS": "arn:aws:iam::111122223333:role/example-validation-operator"},
    "Action": "sts:AssumeRole"
  }]
}
```

将来 GitHub Actions から AWS に接続する場合の信頼ポリシー例。`terraform-validation` 環境で承認とブランチ制限を設定した上で、対象の配備ジョブにだけ `id-token: write` を付与する。[GitHub OIDC の AWS 設定](https://docs.github.com/actions/how-tos/secure-your-work/security-harden-deployments/oidc-in-aws) を参照。

```json
{
  "Version": "2012-10-17",
  "Statement": [{
    "Effect": "Allow",
    "Principal": {"Federated": "arn:aws:iam::111122223333:oidc-provider/token.actions.githubusercontent.com"},
    "Action": "sts:AssumeRoleWithWebIdentity",
    "Condition": {
      "StringEquals": {
        "token.actions.githubusercontent.com:aud": "sts.amazonaws.com",
        "token.actions.githubusercontent.com:sub": "repo:nishidemasami/20261228test:environment:terraform-validation"
      }
    }
  }]
}
```

## 検証と証跡

2026-12-30 に実装調査対象 `b9ebfb9be4b62b3a8328b3f6665123254245ae3902244c47ba1f398658291a54` を確認。3ルートとも lockfile は AWS Provider 6.75.0。Terraform 1.13.5 の fmt、backend 無効の init、validate、モックテストで api 3件、gallery 2件、review 2件が成功した。[検証コマンド](../../terraform/README.md#aws-に接続しない検証)

固定版の公開 Provider ソースを取得して確認した。AWS 公式認可リファレンスの直接取得は HTTP 403 のため、リソース型・条件の静的照合には [Policy Sentry の公開認可データ](https://github.com/salesforce/policy_sentry/blob/master/policy_sentry/shared/data/iam-definition.json) を使用した。実機の AWS 権限確認、担当レビュー、証跡保管先の確定は未実施。

### S3 backend のローカル確認

Terraform 1.13.5 で上記の review 用キーと default workspace を使用し、ローカルの S3 モックに対する HTTP リクエストを記録した。検証用の最小構成は固定値の output だけを持ち、初回 apply で state を作成した。全操作で [workspace 一覧の取得](https://github.com/hashicorp/terraform/blob/v1.13.5/internal/backend/remote-state/s3/backend_state.go#L44) に使われた Prefix は `develop/review/workspaces/` だった。末尾のスラッシュもポリシー例と一致する。

|操作|state 本体|ロックファイル|
|---|---|---|
|空の backend で init|HEAD|操作なし|
|初回 apply|HEAD、PUT|PUT、GET、DELETE|
|既存 state で plan と plan -refresh-only|HEAD、GET|PUT、GET、DELETE|
|output|HEAD、GET|操作なし|

モックは未作成キーに 404 を返す設定。実機では ListBucket の制限によって未作成キーの HEAD が 403 になる可能性がある。初期化時と既存 state の参照時を個別に試験し、IAM の許可・拒否と暗号化の動作を記録する。

2026-12-30 に [初期化スクリプト](../../terraform/backend/init.sh) と各ルートの versions.tf を使い、SSM の応答と S3 をローカルで模擬した。Terraform 1.13.5 で develop・release × api・gallery・review の6通りの init が成功し、バケット、キー、workspace の prefix、暗号化、ロック設定を照合した。環境・サービス指定の不一致、未対応の環境・ルート・workspace は初期化前に拒否した。CloudFormation のデプロイと AWS の IAM 評価は未実施。

### AWS 実機検証

|確認項目|検証方法と合格条件|結果|
|---|---|---|
|対象と認証|担当者が検証アカウント、リージョン、ロール ARN、承認済みリソース一覧と backend を確定。各ロールで `sts get-caller-identity`、対象キーと出力先を照合|未実施。Cloud 実行環境で AWS 接続設定と対象を確認できていない|
|plan と apply|各ルートで plan ロールにより既存 state を plan。検証アカウントで承認済みの作成・更新計画を専用配備ロールで適用し、再 plan と出力を確認。作成時タグ、生成 ID の絞り込み、SSM・CloudFront・API Gateway の補助 API も記録|未実施|
|import と refresh-only|検証用の既存リソースを隔離 state へ [移行手順](../../terraform/README.md) に沿って CLI import。差分と保存済み refresh-only 計画を確認して適用。api の `ApiGatewayDomain`、gallery の `Domain` と `DistributionId`、review の `ReviewBucketName`、`CloudFrontDomainName`、`ReviewCloudFrontDistributionId` を既存情報と照合。api の ZIP 属性同期は専用配備ロールで別に確認|未実施|
|拒否。読み取りロール|破棄可能な対象内リソースに対してルートごとに代表的な AWS 更新 API が AccessDenied になること、state 本体の書き込みが拒否されることを確認。ロック取得・解除は成功を確認する|未実施|
|拒否。配備・移行ロール|比較用の別ルート・別環境の Lambda、API、SSM パラメーター、Distribution、S3 バケット、state とロックキーについて、該当する読み取り・変更が拒否されることを確認。別 Lambda ロールの PassRole を試験する場合は、該当ロールを渡す関数作成などの API で確認する。SSM メタデータと承認済み参照例外は別記|未実施|
|削除・置換|通常計画に delete や replacement があれば中断。Lambda、HTTP API、両 Distribution に `prevent_destroy` がある。OAC、キャッシュポリシー等の削除と Lambda permission の置換は別承認で、対象 ARN と操作を限定した一時権限を使用。配信削除の無効化と待機、OAC 依存解消、state バックアップと復旧手順もレビュー。CORS・ルート設定を消す変更は API Gateway の該当サブパスに限り別途審査|方針案。実環境での削除・置換は未実施|

削除の一時権限候補は対象に応じて `lambda:DeleteFunction`・`lambda:RemovePermission`、`apigateway:DELETE`、`ssm:DeleteParameter`、`cloudfront:DeleteDistribution`・`cloudfront:DeleteCachePolicy`・`cloudfront:DeleteOriginAccessControl`、`s3:DeleteBucketPolicy`。バケット本体、DB、旧スタックの削除は担当スタック側の承認に従う。移行・新規作成・削除用の付与には終了時刻を設定し、検証または切り替え終了後に引き受け権限を外し、既存セッションも期限切れまたは失効を確認する。

証跡の保管先は検証環境のアクセス制御付き記録先を担当者が確定する。操作ごとに UTC 時刻、対象コミット、Terraform/Provider 版、ルート、環境、実行主体、想定と実際の結果、AWS エラーコードと request ID、秘匿済み出力照合、レビュアーと判断を記録する。CloudTrail のイベント ID を参照し、state S3 のオブジェクト操作はデータイベントの記録設定を事前に確認する。PassRole は対象 API に付随するため独立した CloudTrail イベントを期待しない。Referer、state、保存済み計画、署名付き URL、認証情報は公開 Issue・PR に添付しない。レビューは証跡へのアクセスと最終ポリシーの照合後に完了とする。
