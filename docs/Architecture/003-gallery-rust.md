---
Status: Approve
---
# 003 ギャラリー API 基本設計

[要件](../Requirements/プログラ魅.md) → [提案003](../Proposal/003-gallery-rust.md) → 本書。

## 判断履歴

- 2026-12-31 所有者が [PR #27](https://github.com/nishidemasami/20261228test/pull/27) の承認・マージを明言し、実装に向けて Repository の new をルート判定後にするよう依頼。同 PR の提案採用を確認し、同梱の基本設計を承認済み（Approve）として製造を開始。追加指示を以下の生成順に反映。
- #6 は強整合読み取りと3540秒の期限を採用。#7・#9 は個別の選択回答なし。推奨案（正規化後500 ASCII 文字以内の HTTPS URL、その他の長さは UTF-16 単位）を実装前提と解釈し、C/E で共通例を照合する。
- 2027-01-02 [PR #32](https://github.com/nishidemasami/20261228test/pull/32) のローカル検証で、CodeUri がルートの場合はビルド前の直接梱包に作業ツリー全体が含まれることを合成ファイルで確認。梱包範囲をビルド入口に限定し、5資産の保持設定と置換・削除時の中止条件を配備境界に反映。実環境の変更セットは未確認。

## 責務と互換性

[旧 service](https://github.com/nishidemasami/20261228test/tree/84d8d5487a1d69828507e29db89cbe559722c46a2eb5968110844184e7a6418e/service) の api/gallery、core/gallery、db/gallery、api/signup を契約の基準とする。main 13bc79e の AGENTS.md にある旧パスは現存しない。新設 gallery/api、gallery/domain、gallery/dynamodb、gallery/signup の各 crate に対応させる。domain に一覧・存在確認・保存の trait と入力型を置き、API が時計・ID 発行器・DB 実装を注入する。[問い合わせ](../../api/lambda/src/main.rs) の HTTP v2 イベント処理を参考にする。/api/v1/inquiry、/api/v1/inquiries、SeaORM、DSQL、terraform/api とローカル SAM は変更しない。

|HTTP v2 routeKey|認可|処理と JSON|
|---|---|---|
|GET /api/works|公開|works を Query、200 配列|
|GET /api/works/{id}/comments|公開|作品 ID を Query、親確認なし、0件も 200 []|
|POST /api/works|Member|作品を PutItem、201 {"id":"発行値"}|
|POST /api/works/{id}/comments|Member|親を強整合 GetItem、なしは404、ありはコメントを PutItem し201で同じ形式|

POST は Bearer を Gateway が Pool の issuer、Client の audience、署名・期限で検証。Lambda は requestContext.authorizer.jwt.claims の token_use=access と空白でない sub を必須とし、欠落・ID トークンは401。GET は個人化しない。未定義経路は404。Gateway 制限時429。関数エラーは空 JSON オブジェクト、DB 障害は503。POST とエラーは no-store。公開 GET の最小 TTL によるエラー保持も想定し、本文に内部情報を出さない。

- 本文なし、base64、不正 JSON、オブジェクト以外、本文が UTF-16 で50000単位超なら400。必須欄は文字列かつ trim 後非空、長さは加工前。コードなどの空白を保持。作品は title 80、source 500、credit 200、note 800、code 6000、theme 20（ink/paper/forest）。コメントは text 800。余分なキーは捨てる。投稿コードを実行しない。
- TABLE の pk と id は S。作品は pk=works、コメントは pk=親作品ID。author は検証済み sub の S、payload は各公開欄だけの M（各値 S）。一覧は基表で pk 一致、ScanIndexForward=false、Limit=30、ProjectionExpression は id, payload のみ。公開型に復元して id と各欄を同階層で返し、既存行に新規入力制限を遡及しない。
- #8 は発行・受信とも UNIX ミリ秒と小文字 UUID v4。コメント両経路で pathParameters.id を共通型で全文照合する。規則は `^[0-9]{13}-[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$`。欠落、桁違い、36個の a、区切り移動、大文字、版・variant 違いは DB 呼出し0で400（POST は認証後）。正形式の未登録と登録済みで表の差を確認する。

## #6 保存から1時間の上限

T は PutItem 成功時点。201 到着時刻やキャッシュ格納時刻で延長しない。作品とコメント双方の基表 Query は ConsistentRead=true。読取開始 R が T 以降なら保存済み行を反映する（最新30件の範囲内）。保存と競合した旧結果は R ≤ T なので、R 起算で打ち切れば T+3600秒を超えない。

1. Query 直前の UTC 時刻 R に3540秒を足した期限 E を X-Gallery-Expires（Unix 秒、切捨て）で返す。200 は public, max-age=0, s-maxage=N, must-revalidate, stale-if-error=0。N は応答生成時刻から E までの残秒を切り捨てる。1未満なら503。配信の API min=1、既定・最大3600、静的 min=60 を維持。障害時の旧200再利用を禁止し、配信遅延・時計差・丸めの合計60秒以内を成立条件とする。
2. [PR #26](https://github.com/nishidemasami/20261228test/pull/26)（main 13bc79e でマージ済み）の固定3600秒と Age/Date 欠落時の新規扱いを改め、画面は X-Gallery-Expires と Cache-Control の s-maxage=N を解析し、E と GET 開始時刻＋N−Age の早い方で非表示・再取得する。Age なしは Date で補正し、X-Gallery-Expires または s-maxage の欠落・不正時は期限不明として扱う。期限不明、期限超過、取得失敗なら旧内容を隠し再試行を案内。復帰・再展開時も描画前に再判定。旧キャッシュ消失と対応画面への更新を確認してから保証を判定する。停止中のタブや上記誤差条件外は保証未確認。
3. 両一覧で空・非空、保存直後の miss、R<T の遅延応答、hit、T+3599/3600/3601秒、時刻欠落、オリジン障害を模擬。期限後に古い本文を表示しないこと、保存後の再 Query と新しい行を確認。許可後の STG で直通と配信の Date、Age、E、X-Cache、読取時間と画面の消去時刻を照合し、余裕超過や stale 配信なら切替を止める。
4. 同じ読取量なら結果整合の約2倍の読み取り単位。例として4 KiB 分の Query 1万回は概算5000→10000単位。親確認は従来から強整合。月次差額は各案のミス回数×平均消費単位の差に対象地域の単価を掛け、追加の Gateway・Lambda 費も加える。実測は ConsumedCapacity、ヒット率、429、請求で比較する。実額は未測定。

## URL と文字数の実装前提・代替案

|対象|推奨案|代替案と検証|
|---|---|---|
|#7|前後空白を除き大小不問の https:// を必須にし、省略形と userinfo を拒否。ホスト必須、WHATWG 互換で正規化し保存形で500 ASCII 文字まで|旧 API 同様、入力500 UTF-16 単位で判定してから解析し省略形も許可。保存値は長くなる。HTTPS 大文字、https:example.org、user@、日本語パス「和」480字、499/500/501を画面と API の共通例にし、送信前に出典欄で案内|
|#9|互換優先で source 以外の全欄は UTF-16 単位（encode_utf16().count()）。残量と超過を表示し貼付時の黙示切断を避け、超過送信を止める|Unicode スカラー数なら 𠮷 も1、書記素なら結合絵文字も1だが分割規則の統一が必要。通常漢字・𠮷・絵文字混在で上限と+1、𠮷 の400/401・3000/3001を両側で照合|

## 配備境界と復旧

[template.yaml](../../template.yaml) の Service と Signup は provided.al2023、Handler bootstrap、別々の成果物とする。元テンプレートの直接梱包で workspace 全体を含めないよう、CodeUri は Makefile 専用の `gallery/sam/` に限定する。`sam build --build-in-source` から workspace ルートの build-Service / build-Signup を呼び、模擬 Runtime API への取得要求を確認して Linux x86_64 向け各バイナリを ARTIFACTS_DIR/bootstrap に配置。Service は Timeout 6、Gallery の Query/GetItem/PutItem のみ。Http の各経路 Rate 10、Burst 100 を維持する。[terraform/gallery](../../terraform/gallery/main.tf) は /api/* で Authorization を転送しキャッシュキーから除外、GET/HEAD のみキャッシュする。

Signup と InvokeSignup は Staging 条件、Pool の PreSignUp と SourceArn を維持。ALLOWED は NoEcho の AllowedEmails をカンマ分割し空要素を除く。双方 trim・小文字化したメール完全一致だけ元イベントを無変更で返し、欠落・空リスト・部分一致は拒否。自動確認なし。prod は hook・権限ともなし。既存利用者は失効させない。メール・イベント・トークンをログに残さない。

- 既存環境はスタック、物理 ID、配信 state、旧成果物、バックアップと復元可否を先に確認。Gallery、Pool、Client、Site、Http は DeletionPolicy と UpdateReplacePolicy に Retain を設定。Retain は物理資産を残しても置換・削除操作を止めず、再接続も保証しない。変更セットにこの5資産の置換の可能性や削除がある場合、または配信を二重作成する場合は中止。既存配信は取り込みと差分ゼロ確認後に扱う。既存作品・コメントと既存ユーザーの SRP 再ログインを前後比較。失敗時は旧関数と画面・設定に戻し、保存行と Pool を残す。旧成果物がなければ切替保留。
- 新設 STG は別スタック・別 state、空テーブルと新規 Pool。SAM 出力 Bucket/ApiDomain を配信へ、PoolId/ClientId を画面ビルドへ渡す。許可・拒否登録、メール確認、ログイン、公開一覧、投稿、制限を確認。既存データ移行の証跡には使わない。AWS 操作は別途許可後。

## 承認後の実装 PR と依存

|PR|先行条件と担当範囲|合格条件|
|---|---|---|
|A 共通|設計承認後。1担当が Cargo.toml、各 manifest、Cargo.lock、trait、イベント例、バイナリ名を固定。uuid v4、AWS SDK、URL 依存を集約|cargo fmt -- --check、cargo check --workspace --locked、cargo clippy --all-targets --all-features -- -D warnings、問い合わせ回帰|
|B インフラ|A 後。SAM、Makefile、配信モック、README と旧パス案内|sam validate --lint、terraform/gallery の terraform test、C/D 後 sam build で2成果物|
|C API・ドメイン・DB|A 後。4経路、#6・#8、旧行 fixture。#7・#9 は推奨案に基づき E と照合|認証偽装、全状態、31件降順、公開欄、DB 呼出しと保存内容をテスト|
|D PreSignUp|A 後。専用 crate とイベント試験|許可・拒否・空・大小文字・無変更返却、B と prod 条件確認|
|E 画面・回帰|A 後に共通例で並行。main マージ済みの #26（useGallery.ts）を上記契約へ更新。B/C/D 後に結合|cargo fmt -- --check、cargo clippy --all-targets --all-features -- -D warnings、cargo test --workspace --locked、SAM ローカル HTTP と DB 代替、frontend lint/build、bash frontend/tests/browser.sh。[PR #25](https://github.com/nishidemasami/20261228test/pull/25) の401・下書き破棄・送信中保護・429保持と #26 の期限・復帰を再検証|

B/C/D/E は並行可能。依存追加は A 担当に集約。担当者・期限は未定。実環境試験と移行判断は結合結果のレビュー後に分ける。

## PR A からの引き継ぎ

- A がルートと各 crate の Cargo.toml、Cargo.lock、[イベント例](../../gallery/events/) を管理する。B は template.yaml、Makefile、terraform/gallery、README を担当。Service は `cargo build --locked -p gallery-api --bin gallery-api`、Signup は `cargo build --locked -p gallery-signup --bin gallery-signup` に対象と release 指定を追加し、別々の bootstrap にする。A 時点の main は失敗終了する予約用であり、C/D 接続前の配備は禁止。
- C は gallery/api/src、gallery/domain/src、gallery/dynamodb/src と各 tests を担当。[domain](../../gallery/domain/src/lib.rs) の Repository は list_works、list_comments、work_exists、save。公開行は `Published<Work>` / `Published<Comment>`、保存は Publication と id・author を分離。Unavailable は HTTP 503 に変換する。時計と ID 発行器は C の execute に注入する。
- D は gallery/signup/src、gallery/signup/tests で pre-signup.json を使い、未知欄も含めて元イベントの同一性を検証する。E は frontend と結合試験を担当。get-works、post-works、get-comments、post-comments の JSON を C と共有する。例の claims は Gateway 通過後を模した値であり、外部 HTTP の認証を代替しない。

### C の生成順と受入試験

1. Lambda 実行環境ごとに SDK 設定と gallery_dynamodb::Client を一度だけ用意する。初期化時に Repository を作らない。各イベントを [gallery_api::dispatch](../../gallery/api/src/lib.rs) に渡す。トップレベルと requestContext の routeKey が双方ある場合は一致を要求し（片方省略時は設定側の値を採用）、requestContext.http.method と routeKey が対応しない場合や欠落・未知の経路は404。POST のみ JWT を確認し、失敗なら401（公開 GET は authorizer に依存しない）。
2. validate(route, event) で ID・本文・各欄をすべて検証し、失敗は Err(400)、DB 不要なら Ok(Plan::Reply(response))、DB が必要な場合だけ Ok(Plan::Database(command)) を返す。検証済みコマンドに対象処理と引数を含める。factory は `|| DynamoRepository::new(client.clone(), table.clone())` のように渡す（具象型は C が実装）。execute(command, repository) で初めて DB にアクセスする。コメント投稿の親確認と保存は同じインスタンスを使う。
3. [dispatch テスト](../../gallery/api/tests/dispatch.rs) は入力検証を代役で試す。C は本物の validate と計数用 factory・Repository をつないで再試験する。未定義、認証失敗、ID 不備、本文・各欄不備、DB 不要なら生成・DB とも0回。各正常系は生成1回。コメント投稿は親なしなら確認1回・保存0回、親ありなら確認1回・保存1回。DB 障害時も再生成しない。
