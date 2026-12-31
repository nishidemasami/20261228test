# GitHub Pages での資料公開

[開発資料の入口](https://nishidemasami.github.io/20261228test/) から、同じコミットを基に生成した6種類の資料を開ける。入口の右上には対象の Git コミットを表示する。ギャラリー本体の配信、AWS へのデプロイ、既存の CI Validation は独立している。

## 初回設定と更新

1. 管理者が [Settings → Pages](https://github.com/nishidemasami/20261228test/settings/pages) の **Build and deployment → Source** で **GitHub Actions** を選ぶ。初回の有効化には管理者権限が必要。リポジトリの Actions で GitHub 公式 Action を許可し、環境 `github-pages` のデプロイ対象を `main` に制限する。
2. [Documentation Pages](https://github.com/nishidemasami/20261228test/actions/workflows/pages.yaml) で **Run workflow** から `main` を選んで実行する。以後は `main` への push で更新される。push 時点で Pages が無効の場合はアーティファクト作成まで進み、実行サマリーに初回設定を案内する。有効化後は新しく手動実行する。同一リポジトリから `main` 宛ての PR ではビルドとテストだけを行う。ほかのブランチからの手動実行も公開しない。
3. [ワークフロー](../../.github/workflows/pages.yaml) の `build` と `deploy` の成功を確認し、環境の URL から6項目を開く。Storybook の配色切り替え、HonKit の章移動、Rustdoc の検索、Terraform の3ルート、DB の主キー、Allure の件数を確認する。

`build` は読み取り権限で [生成スクリプト](../../scripts/pages/build.sh) を実行する。テストと検査に成功したら、公式の `actions/upload-pages-artifact` が `_site/` だけを1つのアーティファクトにする。`deploy` は `pages: write` と `id-token: write` を持ち、`actions/configure-pages` で設定を確認して `actions/deploy-pages` でそのまま配信する。`gh-pages` ブランチや PAT は不要。生成物のコミット、Jekyll による再処理、AWS 認証は行わない。

## 公開する内容

|相対パス|生成元と対象|
|---|---|
|`docs/`|HonKit で docs/SUMMARY.md にある現行資料を HTML 化する。要件・設計・Proposal・wiki を含む。移植元の番号付き参考資料と docs 外のファイルは GitHub で参照する。|
|`rust/`|`cargo doc --workspace --locked --no-deps` で生成したライブラリとバイナリの Rustdoc。ソースへのリンクも公開される。|
|`storybook/`|フロントエンドの Painting 部品を実際の CSS と組み合わせ、夜空・和紙・深緑を表示する。認証や API 接続は不要。|
|`terraform/`|terraform-docs が api・gallery・review の定義から要件、プロバイダー、リソース、入出力を抽出する。既定値の列を省き、state や tfvars を読まずに Markdown を HTML に変換する。|
|`database/`|使い捨ての PostgreSQL 16 に [changelog](../../db/liquibase/changelog.xml) を local コンテキストで適用し、[カタログ照会](../../scripts/pages/schema.sql) で public のテーブル・列・型・NULL 可否・既定値・コメント・制約・索引を出力する。Liquibase の管理表と行データを除く。|
|`allure/`|cargo-nextest で Rust ワークスペースの全機能を有効化し、通常は無視される DB 結合テストも実行する。JUnit XML を Allure で HTML 化し、元の件数と突き合わせる。ブラウザテスト・形式検証・ドキュメントテストはこの集計の対象外。|

公開ページは誰でも閲覧できる。資料、ソース、Story、Terraform の説明、SQL コメント、既定値、テスト名に秘密や個人情報を含めない。DB 定義書の対象は問い合わせ機能のローカルスキーマ。ギャラリーの DynamoDB や実環境の状態は取得しない。定義書はテストのデータ投入前に生成する。テストの標準出力・標準エラーの保存は無効にし、JUnit XML は公開ディレクトリ外に置く。

## 手元で再現する

Linux x86_64、Node.js 24、npm、Rust 1.97.1、Java 21、Docker、curl、tar、sha256sum を用意し、TCP 5432 を空ける。リポジトリ直下で実行する。ツールの取得には GitHub Releases への接続が必要になる。

```sh
npm --prefix frontend ci
npm --prefix scripts/pages ci
bash scripts/pages/install-tools.sh
RUSTUP_TOOLCHAIN=1.97.1 bash scripts/pages/build.sh
python3 -m http.server 3000 --bind 127.0.0.1 --directory _site
```

[ローカルの入口](http://127.0.0.1:3000/) を HTTP で開く。ビルド時に `_site/`、HonKit 用の一時原稿と Cargo の生成済みドキュメントを作り直す。DB コンテナはテスト終了時に停止・削除する。Storybook 単体の開発には `npm --prefix frontend run storybook` を使う。

## 失敗時の確認

- `build` が失敗したら、失敗した工程のログを確認する。DB はポートの競合とマイグレーション、Allure は nextest の結果と件数を確認する。失敗したビルドは公開されず、前回成功した内容が残る。
- `configure-pages` が 404 になる場合は Pages の Source を確認する。デプロイの待機・拒否は環境の承認ルール、ブランチ制限と権限を確認する。設定を直したら最新の `main` で再実行する。
- 表示が崩れた場合はリポジトリ名を含むパスの下で CSS・JS が読み込めるか確認する。公開済みの変更を戻すには該当変更を取り消したコミットを `main` に反映し、再ビルドする。
