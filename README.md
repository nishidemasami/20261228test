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

## ギャラリーのローカル検証

[設計003](docs/Architecture/003-gallery-rust.md) の Service は gallery/api、Signup は gallery/signup です。旧 service/ の処理は gallery/domain と gallery/dynamodb にも分かれます。問い合わせ用の api/template.local.yaml は別です。

**C/D の実ハンドラ接続と結合試験が済むまで配備禁止です。** PR #31 の予約用 main は失敗終了するため、Makefile は該当関数のビルドを拒否します。過去の成果物も流用しないでください。

リポジトリ直下で SAM CLI と Terraform を使います。配信試験はモックのみです。

```sh
sam validate --lint
terraform -chdir=terraform/gallery init -backend=false -lockfile=readonly
terraform -chdir=terraform/gallery validate
terraform -chdir=terraform/gallery test
```

**リポジトリ直下で `sam build --build-in-source` を実行してください。** 元の `template.yaml` の CodeUri はビルド入口の Makefile だけを置く `gallery/sam/` です。ここに別のファイルを置かないでください。通常の `sam build` はこのディレクトリを一時領域にコピーするため、workspace を参照できません。

元テンプレートの直接 package / deploy は禁止です。ビルド時の検査を通らず、起動できない ZIP が作られます。将来の配備承認後も、ビルドが成功し両関数の出力がそれぞれ実行可能な `bootstrap` 1件だけであることを確認してから、明示的に `--template-file .aws-sam/build/template.yaml` を指定してください。

C/D 接続後、Lambda と glibc を合わせるため x86_64 の Amazon Linux 2023 に Rust、C/C++ コンパイラ、CMake、GNU Make、Python 3.9 以上、binutils（readelf）、awk、file と SAM CLI を用意し、クリーンな作業ツリーで実行します。

```sh
sam build --build-in-source &&
test -x .aws-sam/build/Service/bootstrap &&
test -x .aws-sam/build/Signup/bootstrap &&
file .aws-sam/build/{Service,Signup}/bootstrap
```

Makefile は各バイナリをコピーする前に ELF ヘッダ（Linux x86_64 ELF64）と GLIBC の要求バージョンを検査します。2.34 を超える場合（例として Debian 13 でリンクした GLIBC_2.38）、検査不能の場合はビルドを停止します。別環境の `target` や過去の `bootstrap` を再利用せず、AL2023 の新しい作業ツリーで再ビルドしてください。さらに、信頼できるソースから生成したバイナリをローカルで起動し、ループバック上の模擬 Runtime API に次のイベントを要求することを確認します。10秒以内に 8 KiB 以下の HTTP/1.1 要求（経路・Host・ヘッダ終端を含む）を受け取り、100ミリ秒間は接続を維持して応答を待つことを確認します。イベントは投入せず、その後の稼働継続は保証しません。実行環境での共有ライブラリの解決と応答内容は別途確認してください。

Service は gallery-api、Signup は gallery-signup の release 版です。両方が Linux x86_64 ELF であることを確認し、gallery/events と DB 代替で4経路、登録許可・拒否を検証します。Gateway の認証・制限は別途 STG で確認します。

## STG と既存環境の切替条件

AWS 操作は別途承認後に限ります。新設 STG は別スタック・別 state とし、SAM 出力の `Bucket` と `ApiDomain` を配信（`terraform/gallery`）へ、`PoolId` と `ClientId` を画面ビルド時の環境変数 `NEXT_PUBLIC_POOL_ID`・`NEXT_PUBLIC_CLIENT_ID` へ渡し、`npm --prefix frontend run build` で生成した `frontend/out/` を `Bucket` へ同期します。Stage=stg のみ PreSignUp と呼出権限を設定します。AllowedEmails はカンマ区切りで、空欄は全拒否です。設定・メール・トークン・イベントをログや Git に残さないでください。prod は専用スタックで hook と呼出権限を作りません。

- [配信移行手順](terraform/README.md) に従い、既存配信は取り込み後の差分ゼロを確認します。二重作成、Gallery・Pool・Client・Site・Http の置換や削除、旧成果物や復旧手段の欠落があれば中止します。5資産に DeletionPolicy と UpdateReplacePolicy の Retain を指定しています。既存資産を残しても置換・削除操作や参照先の変更は防げないため、変更セットで置換の可能性が残る場合も実行を中止します。物理 ID、バックアップと復元可否を確認し、既存作品・コメントと既存ユーザーの SRP 再ログインを前後で比較します。障害時はデータと Pool を残して旧関数・画面・設定に戻します。
- API の既定は Rate 10、Burst 100 です。POST は Member 認証を要求します。/api/* は Authorization を転送しますが、キャッシュキーには含めません。GET/HEAD のみを共有するので、公開 GET は認証・Cookie・クエリによらず同じ公開内容を返すことを確認します。
- API の TTL は最小1秒、既定・最大3600秒、静的配信は最小60秒です。エラーも最小 TTL の間残り得ます。旧キャッシュ消失後に直通と配信の Age、Date、X-Gallery-Expires、s-maxage、X-Cache を比較し、読取開始から3540秒の期限と60秒の余裕、障害時の旧表示停止を確認します。

## ベースとの差分

[contactform-api の移植基準](https://github.com/nishidemasami/contactform-api/tree/315960683b958e92dd00b0236d4001dab7bce2d6) から Next.js の静的出力設定、TypeScript と ESLint の設定、SAM による構成管理、raw と wiki の分離、参考規約を引き継ぎました。ギャラリーは Rust Lambda と DynamoDB を使う構成に移行中です。問い合わせ用 Rust・Aurora DSQL とは配備を分けます。
