//! # ギャラリー HTTP API ディスパッチ基盤（`gallery-api`）
//!
//! Amazon API Gateway HTTP API（ペイロード形式バージョン 2.0）のイベントを受け取り、
//! ルート判定・JWT クレーム認可・入力検証を通過したリクエストに対してのみ `Repository` を遅延生成して実行する共通制御を提供する。
//!
//! ## リクエスト処理パイプラインと遅延生成の設計意図
//!
//! ```text
//! ApiGatewayV2httpRequest
//!   └─▶ 1. select(event)
//!         ├─ routeKey 整合確認（トップレベルと requestContext の不一致・欠落は 404）
//!         ├─ HTTP method と routeKey の照合（未知ルート・メソッド不一致は 404）
//!         └─ POST のみ JWT クレーム検証（token_use == "access" かつ非空白 sub、失敗は 401）
//!              ※ 公開 GET では authorizer を参照せず、個人化や不要な 401 を防ぐ
//!   └─▶ 2. validate(route, event)
//!         ├─ パスパラメータ（作品 ID）や JSON ボディを検証（不備は 400）
//!         ├─ Plan::Reply(response)    ──▶ DB 不要の即時応答（factory 呼び出し 0 回）
//!         └─ Plan::Database(command)  ──▶ 3. factory() で Repository を 1 回だけ生成
//!                                           └─▶ 4. execute(command, repository).await
//! ```
//!
//! この順序により、未定義経路（`404`）・未認証リクエスト（`401`）・不正入力（`400`）・ローカル即時応答では
//! `Repository` のインスタンス化（`factory`）も DynamoDB 呼び出し（`execute`）も一切発生しないことを保証する。

use std::collections::HashMap;
use std::future::Future;

use aws_lambda_events::apigw::{ApiGatewayRequestAuthorizer, ApiGatewayV2httpRequest};
use http::{Method, StatusCode};

/// API Gateway HTTP API v2 のメソッドと `routeKey`、および認可結果から確定したギャラリー API のルート。
///
/// - 公開読み取りルート（[`Route::ListWorks`]・[`Route::ListComments`]）は認証情報を保持せず、誰からのリクエストであっても同一の公開結果を返す。
/// - 書き込みルート（[`Route::PostWork`]・[`Route::PostComment`]）は、API Gateway の JWT オーソライザー検証を通過し、
///   かつ Lambda 側でも `token_use == "access"` と非空白 `sub` を確認した投稿者識別子（`&'a str`）のみを保持する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route<'a> {
    /// 公開作品一覧の取得（`GET /api/works`、認証不要・キャッシュ対象）。
    ListWorks,
    /// 指定作品の公開コメント一覧の取得（`GET /api/works/{id}/comments`、認証不要・キャッシュ対象）。
    ///
    /// パスパラメータ `id` の形式検証は後続の `validate` 段階で行い、形式不備は DB アクセス前に `400 Bad Request` とする。
    ListComments,
    /// 新規作品の投稿（`POST /api/works`、ログイン必須・`Cache-Control: no-store`）。
    ///
    /// タプル要素は検証済み JWT アクセストークンの `sub` クレーム（投稿者 ID）。
    PostWork(&'a str),
    /// 指定作品への新規コメント投稿（`POST /api/works/{id}/comments`、ログイン必須・`Cache-Control: no-store`）。
    ///
    /// タプル要素は検証済み JWT アクセストークンの `sub` クレーム（投稿者 ID）。
    PostComment(&'a str),
}

/// 入力検証（`validate`）を通過した後の実行計画。
///
/// 後続処理で永続化層（`Repository`）の生成が必要かどうかを型で表現し、[`dispatch`] における `factory` の呼び出し有無を決定する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Plan<T, U> {
    /// データベースへアクセスせずに即座に返却できる応答。
    ///
    /// このバリアントが返された場合、[`dispatch`] は `factory` および `execute` を一度も呼び出さない。
    Reply(U),
    /// データベース操作を必要とする検証済みコマンド。
    ///
    /// このバリアントが返された場合のみ、[`dispatch`] は `factory` を 1 回だけ呼び出して `Repository` を生成し、`execute` に渡す。
    Database(T),
}

/// イベントのトップレベル `routeKey` と `requestContext.routeKey` を照合・解決する。
///
/// - 両方が設定されている場合は完全一致を要求し、食い違う不整合イベントは `Err(StatusCode::NOT_FOUND)` で拒否する。
/// - 片方のみが設定されている場合（簡易テストイベント等）はその値を採用する。
/// - 両方とも欠落している場合は `Err(StatusCode::NOT_FOUND)` を返す。
fn resolve_route_key(event: &ApiGatewayV2httpRequest) -> Result<&str, StatusCode> {
    match (
        event.route_key.as_deref(),
        event.request_context.route_key.as_deref(),
    ) {
        (Some(top_key), Some(context_key)) if top_key == context_key => Ok(top_key),
        (Some(_), Some(_)) => Err(StatusCode::NOT_FOUND),
        (Some(key), None) | (None, Some(key)) => Ok(key),
        (None, None) => Err(StatusCode::NOT_FOUND),
    }
}

/// `POST` リクエストの `requestContext.authorizer.jwt.claims` から検証済み投稿者 `sub` を抽出する。
///
/// API Gateway HTTP API の JWT オーソライザーによる署名・発行元（issuer）・対象（audience）・有効期限の検証に加え、
/// Lambda 側の多層防御として以下を確認する：
/// 1. `token_use` クレームが `"access"` であること（Cognito ID トークン等の誤用を拒否）。
/// 2. `sub` クレームが存在し、空白文字のみ（空文字を含む）でないこと。
///
/// 識別子の勝手な書き換えによる別ユーザーとの衝突を避けるため、`trim()` は空白判定のみに使用し、返却値は元の文字列スライスを保持する。
fn authenticated_subject(event: &ApiGatewayV2httpRequest) -> Result<&str, StatusCode> {
    let authorizer: &ApiGatewayRequestAuthorizer = event
        .request_context
        .authorizer
        .as_ref()
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let claims: &HashMap<String, String> = authorizer
        .jwt
        .as_ref()
        .map(|jwt| &jwt.claims)
        .ok_or(StatusCode::UNAUTHORIZED)?;
    let is_access_token: bool = claims
        .get("token_use")
        .is_some_and(|value| value == "access");
    if !is_access_token {
        return Err(StatusCode::UNAUTHORIZED);
    }
    let subject: &str = claims
        .get("sub")
        .map(String::as_str)
        .filter(|value| !value.trim().is_empty())
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(subject)
}

/// HTTP API v2 イベントから対象 [`Route`] を選択し、`POST` ルートでは JWT クレーム認可を実行する。
///
/// - 未定義の `routeKey`、トップレベルと `requestContext` の `routeKey` 不一致、または HTTP メソッドと `routeKey` の不一致は
///   すべて `Err(StatusCode::NOT_FOUND)` を返す。
/// - 定義済み `POST` ルートでは入力検証より先に [`authenticated_subject`] を評価し、認証不備は `Err(StatusCode::UNAUTHORIZED)` とする。
/// - 公開 `GET` ルートでは `authorizer` を一切参照しない。
fn select(event: &ApiGatewayV2httpRequest) -> Result<Route<'_>, StatusCode> {
    let route_key: &str = resolve_route_key(event)?;
    match (&event.request_context.http.method, route_key) {
        (&Method::GET, "GET /api/works") => Ok(Route::ListWorks),
        (&Method::GET, "GET /api/works/{id}/comments") => Ok(Route::ListComments),
        (&Method::POST, "POST /api/works") => Ok(Route::PostWork(authenticated_subject(event)?)),
        (&Method::POST, "POST /api/works/{id}/comments") => {
            Ok(Route::PostComment(authenticated_subject(event)?))
        }
        _ => Err(StatusCode::NOT_FOUND),
    }
}

/// HTTP API v2 リクエストをルート選択・認可・入力検証・遅延リソース生成の順にディスパッチする。
///
/// ## 処理順序と呼び出し回数の保証
///
/// 1. **ルート選択と認可**: 内部で `select(event)` を実行する。未定義ルート（`404 Not Found`）や未認証の `POST`（`401 Unauthorized`）で
///    失敗した場合、`validate`・`factory`・`execute` はいずれも **0 回** のまま即座に `Err(StatusCode)` を返す。
/// 2. **入力検証**: `validate(route, event)` を 1 回呼び出し、パスパラメータ（作品 ID 形式）やリクエストボディ（JSON 構文・文字数・URL・テーマ等）を検証する。
///    - `Err(status)` が返った場合（例: `400 Bad Request`）、`factory` と `execute` は **0 回** のまま終了する。
///    - `Ok(Plan::Reply(response))` が返った場合、`factory` と `execute` は **0 回** のまま `Ok(response)` を返す。
/// 3. **遅延生成と DB 実行**: `Ok(Plan::Database(command))` が返った場合のみ、`factory()` を **1 回だけ** 呼び出して
///    `Repository`（または DB ハンドル `R`）を生成し、`execute(command, repository).await` に引き渡す。
///    コメント投稿時の「親作品の存在確認（`work_exists`）→ 保存（`save`）」のように複数回の DB 操作を行うルートでも、
///    同一リクエスト内ではこの 1 つのインスタンスを使い回し、DB エラー発生時も再生成しない。
///
/// ## 引数
///
/// - `event`: API Gateway HTTP API（v2）から渡されたリクエストイベント。
/// - `validate`: 確定した [`Route`] とリクエストイベントを受け取り、DB アクセス前にすべての入力検証を行う関数。
/// - `factory`: 実行環境で共有している SDK クライアント等を複製してリクエスト単位の `Repository` を構築するクロージャ。
/// - `execute`: 検証済みコマンド `T` と `factory` が生成した `R` を受け取り、非同期の永続化処理と応答構築を行う関数。
///
/// ## 戻り値
///
/// - `Ok(U)`: 正常応答（`Plan::Reply` の即時応答または `execute` の完了結果）。
/// - `Err(StatusCode)`: ルート不一致（`404`）、認証失敗（`401`）、入力不備（`400`）、親作品不在（`404`）、または DB 障害（`503`）等のステータス。
pub async fn dispatch<'a, T, U, R, F: Future<Output = Result<U, StatusCode>>>(
    event: &'a ApiGatewayV2httpRequest,
    validate: impl FnOnce(Route<'a>, &'a ApiGatewayV2httpRequest) -> Result<Plan<T, U>, StatusCode>,
    factory: impl FnOnce() -> R,
    execute: impl FnOnce(T, R) -> F,
) -> Result<U, StatusCode> {
    let route: Route<'a> = select(event)?;
    let plan: Plan<T, U> = validate(route, event)?;
    match plan {
        Plan::Reply(response) => Ok(response),
        Plan::Database(command) => execute(command, factory()).await,
    }
}

mod handler;
pub use handler::handle;
