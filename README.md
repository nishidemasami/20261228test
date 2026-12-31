# プログラ魅

美しい OSS コードを、投稿者の選んだ色と解説で鑑賞するギャラリーです。閲覧は公開し、作品とコメントの投稿にはログインを必要とします。

[基本設計](docs/Architecture/README.md) · [提案一覧](docs/Proposal/README.md) · [資料目次](docs/SUMMARY.md) · [dot](AGENTS.md) · [AI PMO](.agents/skills/ai-pmo/SKILL.md)

## 開発資料

[GitHub Pages](https://nishidemasami.github.io/20261228test/) に HonKit、Rustdoc、Storybook、Terraform、DB 定義書、Allure をまとめます。[初回設定・ローカル生成・障害対応](docs/Architecture/github-pages.md) と [CI の実行履歴](https://github.com/nishidemasami/20261228test/actions/workflows/pages.yaml) を参照してください。

## 手元で見る

Node.js 22 と npm を使います。

```sh
npm --prefix frontend ci
npm --prefix frontend run dev
```

http://localhost:3000 で常設作品を閲覧できます。ローカル単体では /api がないため投稿取得の案内が表示されます。登録・投稿を含む操作は以下の環境で行います。

## STG の構築

配信は [Terraform の移行手順](terraform/README.md) を参照してください。既存スタックは必ず Retain 設定を先に適用してください。以下は旧ギャラリーの参考手順です。service/ の Lambda ソースが削除されているため、このままでは SAM の新規構築はできません。

```sh
sam build
sam deploy --guided --stack-name programi-stg
```

Stage は stg、AllowedEmails は許可するメールアドレスをカンマで区切って入力します。空欄では登録できません。許可リストを含む設定ファイルはコミットしないでください。GET は公開ルートです。スタックの出力を同じリージョンから取得し、画面を配信します。

```sh
stack_output() {
  aws cloudformation describe-stacks --stack-name programi-stg --query "Stacks[0].Outputs[?OutputKey=='$1'].OutputValue | [0]" --output text
}
export NEXT_PUBLIC_POOL_ID="$(stack_output PoolId)"
export NEXT_PUBLIC_CLIENT_ID="$(stack_output ClientId)"
npm --prefix frontend ci
npm --prefix frontend run build
aws s3 sync frontend/out/ "s3://$(stack_output Bucket)/"
terraform -chdir=terraform/gallery output -raw Domain
```

出力されたドメインを HTTPS で開きます。prod は別スタックで Stage を prod にし、画面もそのスタックの出力で再ビルドします。DynamoDB はスタック削除後も保持されます。

## ベースとの差分

[contactform-api の移植基準](https://github.com/nishidemasami/contactform-api/tree/315960683b958e92dd00b0236d4001dab7bce2d6) から Next.js の静的出力設定、TypeScript と ESLint の設定、SAM による構成管理、raw と wiki の分離、参考規約を引き継ぎました。今回の API は Node.js Lambda と DynamoDB で新規実装し、問い合わせ専用の Rust・Aurora DSQL 実装や旧環境への配備ワークフローは移植していません。
