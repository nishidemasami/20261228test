---
Status: draft
---
# Terraform 初期構築手順（AWS 管理者・CloudFormation）

関連: [Terraform IAM 権限と検証状況](terraform-iam.md)、[Proposal 002](../Proposal/002-terraform-iam.md)、[Issue #14](https://github.com/nishidemasami/20261228test/issues/14)、[Proposal 004](../Proposal/004-terraform-dev-oidc.md)、[Issue #29](https://github.com/nishidemasami/20261228test/issues/29)、[PR #20](https://github.com/nishidemasami/20261228test/pull/20)、[全環境の月次費用](monthly-cost.md)、[Issue #23](https://github.com/nishidemasami/20261228test/issues/23)

## 1. 目的と適用範囲

Terraform の実行に先立ち、AWS 基盤管理者が CloudFormation で state 格納基盤と IAM 実行ロール・権限ポリシーを手動構築する。ここでいう手動構築は、承認済みテンプレートを管理者がコンソールから適用することであり、S3 や IAM の各画面で個別にリソースを作ることではない。Terraform 自身や通常の CI には基盤の作成・変更・削除権限を与えない。

本手順は **検証用の手順案**。IAM 権限の候補は承認済み調査資料に基づくが、AWS 実機での認可確認は未完了である。[PR #20](https://github.com/nishidemasami/20261228test/pull/20) で追加された S3 backend、[バケット用テンプレート](../../terraform/backend/template.yaml)、[初期化スクリプト](../../terraform/backend/init.sh) を使用する。本番適用、新規アプリケーション資源の作成、削除・置換は別途承認する。開発環境向けの Terraform 用 GitHub OIDC ロールと state 基盤の構築・検証方針は [Proposal 004](../Proposal/004-terraform-dev-oidc.md) で承認済み（[#29](https://github.com/nishidemasami/20261228test/issues/29) で追跡。CI 専用テンプレートと初回構築権限の差分レビューを経て実施）。月次費用集計用の GitHub OIDC ロールと保管バケットは 4.6 で分離して扱う。

| 構築対象 | 管理単位 | 作成・更新主体 |
|---|---|---|
| state 専用 S3 バケット・バケット名 SSM パラメーター | サービス・環境ごとに1スタック | 基盤管理者 |
| IAM Role・インライン権限ポリシー | サービス・環境・ルート・用途ごとに1スタック | 基盤管理者 |
| 月次費用集計用 IAM Role（GitHub OIDC）・明細保管用 S3 バケット | 請求参照アカウントに1スタック（既存バケット利用時はロールのみ） | 基盤管理者 |
| Lambda、HTTP API、CloudFront 等 | terraform/api、gallery、review | 対象ルートの Terraform 実行者 |

state バケットを配信用バケットや月次費用保管バケットと共用しない。通常の Terraform 実行ロールから基盤スタックの更新、IAM ロール・ポリシーの変更、state 本体の削除、バケットの設定変更を許可しない。クラウド管理者には組織の承認済みフェデレーション認証を使用する。長期アクセスキーは発行しない。

## 2. 事前承認・入力値の棚卸し

まず隔離された検証 AWS アカウントで行う。develop と release は別々の対象として扱い、release は可能ならアカウント自体を分離する。検証環境では develop を使ってもよいが、既存 develop と同一アカウント・対象を誤って選択しない。

| 項目 | 記入事項 |
|---|---|
| AWS アカウント・リージョン | 実アカウント ID、実リージョン（既存バケット・SSM と照合） |
| ServiceName / Stage | 承認されたサービス名（小文字英数字・ハイフン）、develop または release |
| 管理者 | CloudFormation の操作、テンプレート記載の S3 / SSM / IAM 作成・更新を許可された管理者または専用 CloudFormation サービスロール |
| 引き受け元 | ルート・用途ごとに承認された既存フェデレーション IAM Role ARN（STS の assumed-role ARN ではない） |
| api | Lambda 関数 ARN、既存 Lambda 実行ロール ARN、HTTP API・統合・ルート・ステージの管理 ARN、入力・出力 SSM ARN、タグ操作対象 ARN |
| gallery | Distribution、OAC、キャッシュポリシー（public・static）の ARN、配信用 S3 バケット名（物理名・ARN） |
| review | Distribution ARN、キャッシュポリシー（static）の ARN、実際の ssm_paths に対応する3つの SSM ARN |
| backend | 新規か既存か、既存 state の格納先・キー、移行の要否 |
| 月次費用（請求アカウント） | 請求参照アカウント ID、保管リージョン、既存 GitHub OIDC Provider ARN、明細保管用 S3 バケット名（英小文字・数字・ハイフン・公開可能な命名）、Project コスト配分タグ値 |
| 承認・証跡 | 作業者、レビュアー、期限、変更理由、非公開の証跡保管先 |

ARN、物理 ID、対象外比較用リソース、SCP・permissions boundary・バケットポリシーの影響を確認する。入力 SSM の値ではなく名前と ARN を使う。review に別環境の SSM を参照する旧設定が残る場合、原則として環境内へ移行し、例外は ARN・期間・理由を個別承認する。未確定の ARN を * に置き換えて作業を進めない。

CLI を併用する場合は AWS CLI v2 と Terraform 1.13.5（backend 対応は 1.10 以上）を用意する。管理者セッションで `aws sts get-caller-identity` を実行し、アカウントとコンソールのリージョンを照合する。実際のアカウント・ロール名・機密値は公開リポジトリに登録しない。

## 3. state 用バケットの作成

対象コミットから [terraform/backend/template.yaml](../../terraform/backend/template.yaml) を取得する。このテンプレートを使う（別のバケット作成テンプレートを重ねて適用しない）。現時点の定義は以下の構成。

- 論理 ID: StateBucket、物理名は CloudFormation の自動生成
- SSE-S3（AES256）、バージョニング、パブリックアクセスブロック4項目、BucketOwnerEnforced
- DeletionPolicy、UpdateReplacePolicy はいずれも Retain
- SSM String: `/<stage>/<service>/terraform/StateBucketName`、値は StateBucket の物理名
- S3 ネイティブロックを使用し、DynamoDB ロックテーブルは作らない。

既存バケットを使う場合は、管理者が所有者、リージョン、暗号化、バージョニング、公開遮断、既存キー、管理スタックを確認する。新規スタックで同じ用途のバケットや SSM を二重作成しない。既存管理下で SSM 登録を正規の変更セットにより整備する方式、または復旧・移行方式を別承認する。

### 3.1 コンソール操作

1. 対象アカウント・リージョンで CloudFormation を開き、「スタックの作成 → 新しいリソースを使用（標準）」から「テンプレートファイルのアップロード」で上記 YAML を選ぶ。
2. スタック名を `<service>-<stage>-tfstate`、パラメーター ServiceName と Stage を棚卸しした値に設定する。他環境の既存スタックが選ばれていないことを確認する。
3. 管理者が承認した実行権限を選択し、最終確認画面で「変更セットを作成」を選ぶ（実行せずに中止した場合は `REVIEW_IN_PROGRESS` の空スタックが残るため削除する）。変更セットで S3 と SSM の追加だけであり、既存アプリケーション資源の変更・削除・置換がないことをレビューする。
4. 承認後に変更セットを実行し、CREATE_COMPLETE を待つ。終了保護（termination protection）を有効化して確認する。
5. スタックの「リソース」から StateBucket の物理 ID を取得し、SSM の値と一致することを確認する。S3 の「プロパティ」「アクセス許可」で上述の設定、所有者、リージョンを確認する。初めてバージョニングを有効化した場合は AWS の推奨に従って15分待ってから書き込みを開始する。

TLS を強制するバケットポリシー、S3 データイベント監査、追加の組織ポリシーが必要なら管理者が別途レビューし、CloudFormation 管理に反映する。[terraform/backend/template.yaml](../../terraform/backend/template.yaml) のみでそれらが設定済みとはみなさない。SSE-KMS に変更する場合はキーとキーポリシー、backend 設定、権限を別途設計・検証する。

### 3.2 state とロックのキー

1サービス・1環境のバケット内でルートを分離する。default workspace のみ使用する。

| ルート | state キー | ロックキー | workspace 一覧用 prefix |
|---|---|---|---|
| api | `<stage>/api/terraform.tfstate` | `<stage>/api/terraform.tfstate.tflock` | `<stage>/api/workspaces/` |
| gallery | `<stage>/gallery/terraform.tfstate` | `<stage>/gallery/terraform.tfstate.tflock` | `<stage>/gallery/workspaces/` |
| review | `<stage>/review/terraform.tfstate` | `<stage>/review/terraform.tfstate.tflock` | `<stage>/review/workspaces/` |

## 4. Terraform 実行ロールとポリシーの作成

各環境・ルートで plan と apply を分離する。import や refresh-only のために必要な場合だけ、期限付き migrate ロールを追加する。初期移行検証は migrate と apply の用途を区別する（api の ZIP 属性同期は apply 権限が必要）。Lambda 実行ロールは DB スタック管理であり、ここで作らない。

| Mode | アプリケーション資源 | state 本体 | ロック |
|---|---|---|---|
| plan | 読み取りのみ | GetObject | 取得・解除 |
| migrate | 読み取りのみ | GetObject / PutObject | 取得・解除 |
| apply | 読み取り、承認された更新 | GetObject / PutObject | 取得・解除 |

管理者が CloudFormation で作成するのは信頼ポリシーを持つ AWS::IAM::Role と、それに付属するインラインの Backend / Workload 権限ポリシー。1ロールに絞ったインライン方式なので他ロールへの意図しない再利用を防ぎ、ロールと権限の管理主体を同一スタックにする。権限候補は [IAM 権限表](terraform-iam.md) と突合し、採用できない権限や追加の根拠を記録する。

### 4.1 テンプレートの取得

対象コミットから下表の YAML をダウンロードする。ファイルの編集・結合は不要。CloudFormation のパラメーターに実値を指定する。各ファイルは対象ルートを固定しており、Backend と Workload の双方を含む。Mode を変更して流用せず、別スタックとして作る。RoleName は指定せず CloudFormation に自動命名させる。OperatorRoleArn は同一アカウントの実 IAM Role ARN とし、管理者が引き受け元の許可と境界も確認する。

| 対象 | 取得するファイル |
|---|---|
| api | [role-api.yaml](../../terraform/backend/role-api.yaml) |
| gallery | [role-gallery.yaml](../../terraform/backend/role-gallery.yaml) |
| review | [role-review.yaml](../../terraform/backend/role-review.yaml) |

共通パラメーターは ServiceName、Stage、Mode、StateBucketName、OperatorRoleArn。StateBucketName は 3.1 で取得した物理名を指定する。ルート別のパラメーターは 4.2〜4.4 を参照する。商用 AWS パーティションを対象とする。ARN の入力形式はワイルドカードを含まない実 ARN に制限するが、実際の所有者・リージョン・環境・対象 ID の一致までは保証しないため、承認済み棚卸し結果と照合する。

テンプレートの Backend は SSE-S3 と [S3 backend 設定](../../terraform/README.md#s3-backend-の初期化)（[PR #20](https://github.com/nishidemasami/20261228test/pull/20)）を想定し、S3 アクセスは `s3:ResourceAccount` で同一アカウント所有のバケットに限定している。state 本体の DeleteObject、DeleteObjectVersion、別ルートのオブジェクト、SSM の更新は含めない。plan でもロックに書き込みが必要なため、S3 の全面的な読み取り専用ロールではない。また、未作成キーの HEAD が 403 となる可能性を実機で確認する。失敗時は原因と request ID を記録し、無条件の ListBucket や全キー許可へ自動的に拡大しない。別途承認した限定期限の初期化権限等によって検証し、恒常的な権限にする前に [IAM 権限表](terraform-iam.md) をレビューする。

### 4.2 api 用 Workload ポリシー

商用 AWS パーティションの既存 ID の更新を想定する。[role-api.yaml](../../terraform/backend/role-api.yaml) では次のパラメーターを指定する。HTTP API の管理 ARN は execute-api ARN ではなくアカウント欄が空の API Gateway 管理 ARN。ステージ名は $default、タグ管理 ARN は認可規約に従い対象 API / ステージ ARN を URL エンコードして指定する。SSM ARN は parameter/ の後ろに名前の先頭スラッシュを重ねない。

| パラメーター | 対象 |
|---|---|
| LambdaFunctionArn | Lambda 関数 |
| LambdaExecutionRoleArn | DB スタック管理の既存 Lambda 実行ロール |
| HttpApiArn / IntegrationArn / RouteArn / StageArn | 同じ HTTP API の管理 ARN とその統合・ルート・ステージ |
| ApiTagsArn / StageTagsArn | API とステージのタグ管理 ARN |
| DbConnectLambdaRoleParameterArn / DsqlEndpointParameterArn | 入力 SSM |
| ApiGatewayDomainParameterArn | 出力 SSM |
| EnableLambdaAddPermission | 必要な場合のみ true（既定 false）。SourceArn を plan で確認する |
| EnableTagUpdates | タグ操作を承認した場合のみ true（既定 false） |

両フラグは apply ロールだけで有効であり、CloudFormation の Rules で Mode が apply 以外のときの true 指定を拒否する。タグ読み取りは常に含む。

ssm:DescribeParameters はリソース単位に限定できないためリージョンを絞っている。同一リージョン内のメタデータ可視性が残る。apigateway:DELETE はタグ管理 ARN に限り、API 本体や子リソースの削除許可ではない。CORS などの削除に追加 API が必要な場合は例外レビューする。SSM パラメーターに SecureString を採用する場合は別設計が必要。

### 4.3 gallery 用 Workload ポリシー

[role-gallery.yaml](../../terraform/backend/role-gallery.yaml) で次のパラメーターを指定する。

| パラメーター | 対象 |
|---|---|
| DistributionArn | gallery Distribution |
| OriginAccessControlArn | gallery OAC |
| PublicCachePolicyArn / StaticCachePolicyArn | public・static キャッシュポリシー |
| ContentBucketName | 配信用 S3 バケットの物理名（ARN ではない） |

CloudFormation の Rules で ContentBucketName と StateBucketName の同一指定を拒否する。

配信用バケット名（ContentBucketName）は StateBucket の物理名（StateBucketName）と異なることを必ず確認する。PutBucketPolicy の変更内容をレビューし、CloudFront の対象 Distribution のみを許可する OAC 用ポリシーと一致させる。成果物アップロードやキャッシュ無効化は配信ジョブの別ロールで扱う。既存環境へ新規に `static` キャッシュポリシーを作成する場合は、[移行手順](../../terraform/README.md) に沿って一時的な `cloudfront:CreateCachePolicy`（`Resource: '*'`）を別承認し、作成後に実 ARN へ絞る。

### 4.4 review 用 Workload ポリシー

[role-review.yaml](../../terraform/backend/role-review.yaml) で次のパラメーターを指定する。

| パラメーター | 対象 |
|---|---|
| DistributionArn | review Distribution |
| StaticCachePolicyArn | static キャッシュポリシー |
| ReviewWebsiteUrlParameterArn / ReviewBucketNameParameterArn / ApiGatewayDomainParameterArn | 実際に参照する3つの SSM ARN |

ARN には実際に Terraform が参照する SSM パスを指定する。SSM ARN は parameter/ の後ろに名前の先頭スラッシュを重ねない。Referer の値や state 内容は手順書・ポリシー・証跡に記載しない。既存環境へ新規に `static` キャッシュポリシーを作成する場合は、[移行手順](../../terraform/README.md) に沿って一時的な `cloudfront:CreateCachePolicy`（`Resource: '*'`）を別承認し、作成後に実 ARN へ絞る。

### 4.5 コンソール操作（ルート・Mode ごとに実施）

1. 対象ルートの YAML を 4.1 のリンクから取得し、plan / migrate の条件分岐で更新権限が消えること、StateBucketName が SSM と一致すること、全 ARN が承認済み対象と一致することを別担当者と確認する。
2. CloudFormation で「スタックの作成 → 新しいリソースを使用（標準）」を開き、対象ルートの YAML をアップロードし、スタック名を `<service>-<stage>-terraform-<root>-<mode>` とする。
3. ServiceName、Stage、Mode、StateBucketName、OperatorRoleArn とルート別パラメーターを入力する。誤った組み合わせや既存ロールを選択しない。IAM Access Analyzer 等で展開後の権限候補を確認し、既存 SCP や permissions boundary との整合を管理者が確認する。
4. RoleName を明示していないので IAM リソース作成への同意（CAPABILITY_IAM）を確認し、最終確認画面で「変更セットを作成」を選ぶ（実行せず中止した場合は `REVIEW_IN_PROGRESS` の空スタックを削除する）。変更セットには当該 IAM Role の追加のみが含まれることを確認し、承認後に実行する。CREATE_COMPLETE 後に終了保護を有効にする。
5. 「出力」の TerraformRoleArn を記録し、IAM の信頼関係・インラインポリシー Backend / Workload・有効権限を確認する。
6. 引き受け元 IAM Role に対する `sts:AssumeRole` の許可も必要。管理者が引き受け元の既存管理経路で対象 TerraformRoleArn だけを許可する（既存許可を上書きしない）。信頼先・引き受け元双方の認可を検証する。plan 実行者に apply や migrate の引き受け許可を自動的に与えない。
7. api / gallery / review × plan / apply の6組を環境ごとに作成する。migrate は必要なルートに対して期間限定で作る。CloudFormation で作成する IAM Role に管理者権限や CloudFormation 実行権限を追加しない。

Terraform 実行ロールでは GitHub Actions から AWS に接続しない。将来 Terraform 用に OIDC を採用するときは別承認で信頼ポリシーを管理し、対象リポジトリ・保護された GitHub Environment の sub と aud を厳密に絞る。既存の OIDC Provider がある場合は重複作成しない。人間用ロールをそのまま CI と共有しない。

### 4.6 月次費用集計用ロール（GitHub OIDC）と保管バケット

[全環境の月次費用](monthly-cost.md)（[Proposal 001](../Proposal/001-cost.md) / [#23](https://github.com/nishidemasami/20261228test/issues/23)）では、請求参照アカウントで [GitHub Actions](../../.github/workflows/monthly-cost.yaml) が Cost Explorer を集計し、明細を非公開 S3 バケットの `monthly/` 配下へ保存する。Terraform 実行ロールや state バケットとは別スタックで管理し、人間用ロールと共有しない。

以下を管理者の安全な作業ディレクトリに `monthly-cost-role.yaml` として保存する。既存の GitHub OIDC Provider（`token.actions.githubusercontent.com`）がある場合は重複作成せず、その ARN を `GitHubOidcProviderArn` に指定する（未作成の場合のみ管理者が別途作成する）。既存の保管バケットを利用する場合は `CostReportBucket` リソースを除き、既存バケット名を参照する。

```yaml
AWSTemplateFormatVersion: '2010-09-09'
Description: GitHub OIDC role and private S3 bucket for monthly AWS cost reports
Parameters:
  ServiceName:
    Type: String
    AllowedPattern: '[a-z][a-z0-9-]*'
  GitHubOidcProviderArn:
    Type: String
    AllowedPattern: 'arn:aws:iam::[0-9]{12}:oidc-provider/token\.actions\.githubusercontent\.com'
  GitHubRepository:
    Type: String
    Default: nishidemasami/20261228test
    AllowedPattern: '[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+'
  CostBucketName:
    Type: String
    AllowedPattern: '[a-z0-9][a-z0-9-]{1,61}[a-z0-9]'
Resources:
  CostReportBucket:
    Type: AWS::S3::Bucket
    DeletionPolicy: Retain
    UpdateReplacePolicy: Retain
    Properties:
      BucketName: !Ref CostBucketName
      BucketEncryption:
        ServerSideEncryptionConfiguration:
          - ServerSideEncryptionByDefault:
              SSEAlgorithm: AES256
      OwnershipControls:
        Rules:
          - ObjectOwnership: BucketOwnerEnforced
      PublicAccessBlockConfiguration:
        BlockPublicAcls: true
        BlockPublicPolicy: true
        IgnorePublicAcls: true
        RestrictPublicBuckets: true
      VersioningConfiguration:
        Status: Enabled
      Tags:
        - Key: Project
          Value: !Ref ServiceName
        - Key: Purpose
          Value: monthly-cost
  MonthlyCostRole:
    Type: AWS::IAM::Role
    Properties:
      MaxSessionDuration: 3600
      AssumeRolePolicyDocument:
        Version: '2012-10-17'
        Statement:
          - Effect: Allow
            Principal:
              Federated: !Ref GitHubOidcProviderArn
            Action: sts:AssumeRoleWithWebIdentity
            Condition:
              StringEquals:
                token.actions.githubusercontent.com:aud: sts.amazonaws.com
                token.actions.githubusercontent.com:sub: !Sub 'repo:${GitHubRepository}:ref:refs/heads/main'
      Policies:
        - PolicyName: MonthlyCostReport
          PolicyDocument:
            Version: '2012-10-17'
            Statement:
              - Effect: Allow
                Action: ce:GetCostAndUsage
                Resource: '*'
              - Effect: Allow
                Action: s3:PutObject
                Resource: !Sub 'arn:${AWS::Partition}:s3:::${CostReportBucket}/monthly/*'
                Condition:
                  StringEquals:
                    s3:ResourceAccount: !Ref AWS::AccountId
      Tags:
        - Key: Project
          Value: !Ref ServiceName
        - Key: Purpose
          Value: monthly-cost
Outputs:
  CostBucketName:
    Value: !Ref CostReportBucket
  MonthlyCostRoleArn:
    Value: !GetAtt MonthlyCostRole.Arn
```

コンソール操作は 4.5 と同様に「変更セットを作成」でレビューしてから実行し、CREATE_COMPLETE 後に終了保護を有効化する（スタック名例: `<service>-monthly-cost`）。完了後、出力の `MonthlyCostRoleArn` を GitHub Actions secret `COST_ROLE_ARN`、`CostBucketName` を Variable `COST_BUCKET`、保管リージョンを `COST_REGION`、コスト配分タグ `Project` の値を `COST_PROJECT` に登録する。

- `ce:GetCostAndUsage` は AWS 仕様上リソース ARN での絞り込みに対応しないため `Resource: '*'` とし、信頼ポリシーで `refs/heads/main` のみに限定する。
- `MonthlyCostRole` には `monthly/*` への `s3:PutObject` のみを許可し、読み取り・削除・バケット設定変更権限を付けない。SSE-KMS を採用する場合は対象 KMS キーへの `kms:GenerateDataKey` 等を別途追加・レビューする。
- 明細の閲覧者には別の管理者・閲覧ロールで `monthly/*` の `s3:GetObject` とコンソール参照権限を付与し、匿名アクセスが拒否されることを確認する。

## 5. Terraform の初期化・移行

管理者ではなく、承認済み Terraform 実行ロールの一時認証で実行する。CLI のフェデレーションプロファイル等で認証し、AWS CLI と Terraform backend / provider の認証元が同じであることを確認する。対象環境・サービスごとに作業ディレクトリを分離し、古い .terraform の接続情報を使い回さない。環境変数やプロファイルに別アカウントの認証が残っていないことを確認する。

リポジトリ直下で [初期化スクリプト](../../terraform/backend/init.sh) を用いて以下の例を実行する。変数は事前承認値を設定し、AWS_REGION は S3 と SSM の実リージョンに合わせる。

```bash
# api / review の例: AWS_REGION、TF_VAR_stage、TF_VAR_service_name を事前設定
aws sts get-caller-identity
terraform version
terraform/backend/init.sh "$TF_VAR_stage" "$TF_VAR_service_name" api
terraform -chdir=terraform/api workspace show
terraform -chdir=terraform/api state list

# gallery の例: gallery には stage / service_name 変数がないため TF_VAR_stage / TF_VAR_service_name は設定せず、
# 引数で環境・サービス名を渡し、TF_VAR_bucket と TF_VAR_api_domain を別途照合する
terraform/backend/init.sh "$STAGE" "$SERVICE_NAME" gallery
terraform -chdir=terraform/gallery workspace show
terraform -chdir=terraform/gallery state list
```

最初に実行者の account と assumed-role ARN が対象の role と一致すること、取得した SSM バケット名・キー・リージョン・ロック設定が承認値と一致することを確認する。review や gallery もそれぞれの実行ロールに切り替えて実行し、`gallery` では対象環境のバケット名・API ドメイン（`TF_VAR_bucket`・`TF_VAR_api_domain`）も照合する。初期化だけで state 本体が作られるとは限らない。

既存 state を使う場合は変更凍結、暗号化バックアップ、移行先の空き、移行元・移行先のアクセス権を確定し、[Terraform の移行手順](../../terraform/README.md) に進む。既存 AWS リソースを取り込む前に旧スタックの Retain を適用・照合し、差分ゼロなどの切替条件に従う。空の state を見てそのまま apply しない。新規環境の資源作成には生成 ID を限定できない操作があるため、検証環境・期限付きの作成ロールを別承認して、作成後は実 ARN に縮小する。上記既存 ID 用テンプレートで新規アプリケーション資源の一括作成はできない。

## 6. 完了確認と運用

管理者は以下を隔離検証環境で実施し、[Terraform IAM の AWS 実機検証](terraform-iam.md#aws-実機検証) に記録する。拒否試験は IAM ポリシーシミュレーションで予備確認し、実 API は承認済みの破棄可能な対象を使用する。本番で削除・公開化等を試さない。

- [ ] Stack と IAM の実 ARN、SSM、S3 の暗号化・バージョニング・公開遮断・保持・終了保護を確認。
- [ ] 認証元と TerraformRoleArn の一致、未承認の引き受け元や別用途ロールの引き受け拒否を確認。
- [ ] 対象ルートの init（空キーと既存キー）、plan、output、ロックの取得・解除、承認済み apply/import/refresh-only を確認。
- [ ] plan で AWS リソース更新・state 本体の書き込みが拒否され、ロック取得・解除は成功することを確認。
- [ ] 別環境・別ルートの state / .tflock や AWS リソースの読み書き、state 本体の削除、基盤の変更、他用途の PassRole が拒否されることを確認。承認した SSM 参照例外とメタデータ可視性は分けて記録。
- [ ] 意図しないリソース作成・削除・置換がない plan、出力一致、復元可能な state バージョンを確認。
- [ ] 対象コミット、スタック、Terraform / Provider バージョン、操作・結果（request ID / CloudTrail ID）、担当・レビュー判断、期限を安全な保管先に記録。state、plan、Referer、認証情報はログや公開 Issue / PR に添付しない。

権限変更時は同じ管理者経路・CloudFormation の変更セットでレビューする。migrate や一時作成ロールの使用終了後は引き受け許可を撤去し、既存セッションの失効または期限切れを確認してから、承認の上でロールスタックを整理する。state バケットのスタックはアプリケーションの通常削除とは独立させ、Retain を外さない。誤った変更時は運用を停止し、変更セット・CloudFormation イベントと旧設定を確認し、ロール/ポリシーを承認済み状態へ戻す。

state を復元するときは全実行者を停止し、ロックと現行 object version、lineage / serial、AWS 上の実リソースを照合する。管理者の承認を得て保管していたバージョンから復旧し、再 plan で差分と出力を確認してから再開する。ロックを手動削除したり state を上書きすることで安易に障害を回避しない。スタックの終了保護解除・削除や保持されたバケットの削除は廃止計画と復旧可否の別承認が必要。

## 7. 公式資料と未確認事項

- [Terraform S3 backend](https://developer.hashicorp.com/terraform/language/backend/s3)
- [CloudFormation S3 Bucket](https://docs.aws.amazon.com/AWSCloudFormation/latest/TemplateReference/aws-resource-s3-bucket.html)
- [CloudFormation DeletionPolicy](https://docs.aws.amazon.com/AWSCloudFormation/latest/TemplateReference/aws-attribute-deletionpolicy.html)
- [CloudFormation 変更セット](https://docs.aws.amazon.com/AWSCloudFormation/latest/UserGuide/using-cfn-updating-stacks-changesets-create.html)
- [既存の Terraform IAM 権限調査](terraform-iam.md)

本書は作成手順の文書化を目的とする。実環境のアカウント・リージョン・ロール ARN・実リソース・担当者・期限は未確定。テンプレートは適用前に CloudFormation の検証と IAM 権限レビューを行い、AWS 実機検証の承認を得ること。手順書の採用は実環境への適用承認を意味しない。Issue #14 は検証完了まで未完のままとする。
