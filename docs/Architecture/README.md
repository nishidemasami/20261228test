# プログラ魅 基本設計

[要件](../raw/プログラ魅.md) ｜ [Terraform（配信・問い合わせ API）](../../terraform/README.md) ｜ [ギャラリー残存スタック](../../template.yaml) ｜ [DB](../../db/template.yaml) ｜ [バケット](../../retained/template.yaml) ｜ [運用候補](../Proposal/001-cost.md)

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
- CloudFront の静的ファイルは原則最小60秒、ギャラリーの公開 GET は最小1秒。既定・最大は3600秒。Cookie・クエリ・認証情報によって結果を変えない。書き込みはキャッシュ対象外。投稿後は反映待ちを表示する。開きっぱなしの画面は再読み込みで更新する。
- 全環境のアプリケーション API は API Gateway v2（HTTP）を通し、各ルートに毎秒10件、バースト100件を適用する。直接アクセスにも適用される。実測した通常時の負荷と 429 を見て Rate、Burst を調整する。
- スロットリングはベストエフォート。異なるパスへの大量アクセス、CloudFront の転送、Cognito への直接通信には残余費用がある。費用の上限は保証されない。異常時は CloudFront の Requests・BytesDownloaded、API の Count・4xx、Lambda の Invocations、請求内訳を照合する。API への集中なら制限値を下げ、配信への集中なら AWS WAF のレート制限や一時配信停止の影響を判断する。復旧後は通常値と請求推移を再確認する。

## 配信の構成管理

ギャラリーの CloudFront、OAC、キャッシュポリシー、S3 読み取りポリシーは terraform/gallery、レビュー資料の CloudFront は terraform/review で管理する。レビュー API のキャッシュは無効。バケット本体と API は引き続き各スタックが管理する。[既存配信の保持と取り込み](../../terraform/README.md) を先に行う。

問い合わせ API の Lambda、呼び出し権限、HTTP API、統合、ルート、ステージ、ドメインの SSM 出力は terraform/api が管理する。DSQL と実行ロールは db スタックから SSM で参照する。api/template.local.yaml はローカル専用。

[Terraform 実行ロールの IAM 権限と検証状況](terraform-iam.md) と、[管理者による CloudFormation 初期構築手順（案）](terraform-bootstrap.md) を参照する。調査は [Proposal 002](../Proposal/002-terraform-iam.md) に基づき、[#14](https://github.com/nishidemasami/20261228test/issues/14) で検証結果と文書化を追跡する。
