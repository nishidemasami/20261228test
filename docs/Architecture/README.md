# プログラ魅 基本設計

[要件](../Requirements/プログラ魅.md) ｜ [Terraform（配信・問い合わせ API）](../../terraform/README.md) ｜ [ギャラリー残存スタック](../../template.yaml) ｜ [DB](../../db/template.yaml) ｜ [バケット](../../retained/template.yaml) ｜ [運用候補](../Proposal/001-cost.md)

[GitHub Pages での資料公開](github-pages.md) は、開発資料の生成・検査・公開を担当する。アプリケーションの AWS 配信とは独立している。

## 構成

```mermaid
flowchart LR
  B[ブラウザ] --> CF[CloudFront]
  CF -->|静的ファイル・OAC| S[S3]
  CF -->|/api/*| G[API Gateway HTTP API]
  G --> L[Lambda] --> D[(DynamoDB)]
  B -->|登録・確認・SRP 認証| C[Cognito]
  C -->|STG のみ| P[PreSignUp Lambda]
  G -. JWT 検証 .-> C
```

画面は Next.js で静的生成する。公開一覧と展開時のコメントはブラウザが取得する。常設のサンプルは静的表示専用。作品のコードは highlight.js がエスケープして言語を自動判定し、投稿者の選んだ配色で表示する。コードを評価せず、出典は HTTPS リンクとして開く。本文やコメントに HTML を許可しない。

## 操作とデータ

|経路|公開 GET|ログイン必須 POST|
|---|---|---|
|/api/works|新着作品|title、source、credit、note、code、theme を保存|
|/api/works/{id}/comments|対象作品のコメント|作品の存在を確認して text を保存|

GET は新しい順に最大30件。POST は成功時 201 と id、入力不備は 400、存在しない作品への投稿は 404。認証失敗は 401、スロットリング時は 429。テーマは ink、paper、forest。作品コードは6000文字、コメントは800文字まで。API 側でも制限する。

Lambda は入力規則とデータアクセスを別モジュールに分離する。DynamoDB は pk が作品一覧なら works、コメントなら作品 ID。ソートキー id はミリ秒時刻と UUID の連結。公開項目は payload に格納し、内部の author は検証済み sub から決定する。読み出しは id と payload に限定する。初期版は一覧中心のため単一テーブルを採用した。過去作品のページングは未実装。

## 認証境界

環境ごとにスタックとユーザープールを分ける。登録後にメールで確認し、SRP でログインする。STG はメールを小文字化し、前後の空白を除いた完全一致で許可する。空リストなら全拒否。許可リスト変更は既存利用者の失効操作とは別。prod に登録トリガーを設定しない。

ブラウザは POST に Bearer アクセストークンを付ける。API Gateway が署名・発行元・クライアント・期限を検証し、Lambda でも token_use と sub を確認する。期限切れは再ログインする。

## 負荷と費用

月額上限は設けず、[全環境の月次費用](monthly-cost.md)を PR で通知する。
- CloudFront の静的ファイルは原則最小60秒、ギャラリーの公開 GET は最小1秒。既定・最大は3600秒。Cookie・クエリ・認証情報によって結果を変えない。書き込みはキャッシュ対象外。投稿後は反映待ちを表示する。表示中の更新は下記の期限に従う。
- 全環境のアプリケーション API は API Gateway v2（HTTP）を通し、各ルートに毎秒10件、バースト100件を適用する。直接アクセスにも適用される。実測した通常時の負荷と 429 を見て Rate、Burst を調整する。
- スロットリングはベストエフォート。異なるパスへの大量アクセス、CloudFront の転送、Cognito への直接通信には残余費用がある。費用の上限は保証されない。異常時は CloudFront の Requests・BytesDownloaded、API の Count・4xx、Lambda の Invocations、請求内訳を照合する。API への集中なら制限値を下げ、配信への集中なら AWS WAF のレート制限や一時配信停止の影響を判断する。復旧後は通常値と請求推移を再確認する。

## 公開一覧の表示期限

[一次要件](../Requirements/プログラ魅.md) の1時間を守るため、手動の再読み込みを前提としない（[#3](https://github.com/nishidemasami/20261228test/issues/3)）。

- 作品一覧と作品別のコメント一覧（0件を含む）は別々に、GET 開始時刻から「3600秒 − 応答の Age 秒」で期限を計算する。通信・解析中も時間を消費する。Age 省略時は Date から経過時間を推定し、どちらも使えないときは新規応答と仮定する（Date 推定は端末時計との比較を用いるため、端末時計がサーバー時刻より1時間以上進んでいる場合は期限切れ扱いとなる）。Age が不正な応答や期限切れの応答は表示しない。
- 表示中は期限に一度取得し、非表示のタブや閉じたコメントでは取得を保留する。タブ復帰・履歴復元・再展開時に期限を確認する。期限内・取得中は重複取得せず、POST 直後も追加 GET は行わない。ブラウザの HTTP キャッシュを再利用せず、同一 URL で CloudFront のキャッシュを共有する。
- 期限切れの内容は取得中から隠す。失敗時はエラーと再取得ボタンを表示し、常設作品は残す（一覧の復帰やコメントの再展開時には失敗状態から再取得を試みる）。短い間隔で取得が続く場合は、前回の取得開始から60秒未満で再び残り60秒未満の応答を受けた時点で自動取得を止める。
- ブラウザが停止中は処理再開時に判定する。応答の経過時間からは DB の保存完了からの遅延を判定できない。現行 main には旧 service/ がなく、結果整合性による古い読み取りとキャッシュを合わせた上限は [#6](https://github.com/nishidemasami/20261228test/issues/6) で別途検証する。投稿後の案内は再取得時期を示す。

検証は frontend で npm ci 後、Python Playwright と Chromium を用意し、リポジトリ直下で `bash frontend/tests/browser.sh` を実行する。

## 配信の構成管理

ギャラリーの CloudFront、OAC、キャッシュポリシー、S3 読み取りポリシーは terraform/gallery、レビュー資料の CloudFront は terraform/review で管理する。レビュー API のキャッシュは無効。バケット本体と API は引き続き各スタックが管理する。[既存配信の保持と取り込み](../../terraform/README.md) を先に行う。

問い合わせ API の Lambda、呼び出し権限、HTTP API、統合、ルート、ステージ、ドメインの SSM 出力は terraform/api が管理する。DSQL と実行ロールは db スタックから SSM で参照する。api/template.local.yaml はローカル専用。

[Terraform 実行ロールの IAM 権限と検証状況](terraform-iam.md) と、[管理者による CloudFormation 初期構築手順（案）](terraform-bootstrap.md) を参照する。調査は [Proposal 002](../Proposal/002-terraform-iam.md) に基づき、[#14](https://github.com/nishidemasami/20261228test/issues/14) で検証結果と文書化を追跡する。開発環境の Terraform CI/CD 用 OIDC ロールと state 基盤の構築・検証は [Proposal 004](../Proposal/004-terraform-dev-oidc.md) に基づき、[#29](https://github.com/nishidemasami/20261228test/issues/29) で AWS 管理者（人間）が実施・追跡する。
