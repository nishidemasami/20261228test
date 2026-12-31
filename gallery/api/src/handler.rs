//! # ギャラリー HTTP API v2 イベントハンドラ実装
//!
//! Lambda ランタイムが受信した生の JSON ペイロード（[`serde_json::Value`]）をサニタイズした上で
//! [`dispatch`] パイプラインへ接続し、入力検証・DynamoDB 操作・鮮度保証キャッシュヘッダ生成を行う。

use std::time::Duration;

use aws_lambda_events::apigw::ApiGatewayV2httpRequest as Event;
use gallery_domain::{Comment, Publication, Published, Repository, Work, valid_id};
use http::StatusCode;
use serde_json::{Map, Value, json};

use super::{Plan, Route, dispatch};

/// 入力不備に対する HTTP `400 Bad Request`。
const BAD: StatusCode = StatusCode::BAD_REQUEST;
/// ストレージ障害やシステム時計異常に対する HTTP `503 Service Unavailable`。
const DOWN: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

/// 入力検証を通過し、[`Repository`] に対して実行される確定済みコマンド。
enum Command<'a> {
    /// 公開作品一覧の強整合取得（`GET /api/works`）。
    Works,
    /// 指定した親作品 ID に紐づく公開コメント一覧の強整合取得（`GET /api/works/{id}/comments`）。
    Comments(&'a str),
    /// 検証済み投稿者 `sub` による作品またはコメントの保存（`POST`）。
    Save(&'a str, Publication),
}

/// リクエストボディが非 base64・50,000 UTF-16 単位以内の有効な JSON オブジェクトであることを検証する。
///
/// 未知の余分なキーはエラーにせず後続のフィールド抽出時に無視する（設計 003）。
fn body(event: &Event) -> Result<Map<String, Value>, StatusCode> {
    let raw: &str = event.body.as_deref().ok_or(BAD)?;
    if event.is_base64_encoded || raw.encode_utf16().count() > 50_000 {
        return Err(BAD);
    }
    let parsed: Value = serde_json::from_str(raw).map_err(|_| BAD)?;
    match parsed {
        Value::Object(object) => Ok(object),
        _ => Err(BAD),
    }
}

/// 確定した [`Route`] に応じてパスパラメータおよび JSON ボディをすべて検証し、[`Plan`] を構築する。
///
/// ここで `Err(BAD)` が返された場合、[`dispatch`] は `Repository` の生成（`factory`）を一切行わない。
fn validate<'a>(
    route: Route<'a>,
    event: &'a Event,
) -> Result<Plan<Command<'a>, Value>, StatusCode> {
    let parent = || -> Result<&'a str, StatusCode> {
        event
            .path_parameters
            .get("id")
            .map(String::as_str)
            .filter(|id: &&str| valid_id(id))
            .ok_or(BAD)
    };
    let command: Command<'a> = match route {
        Route::ListWorks => Command::Works,
        Route::ListComments => Command::Comments(parent()?),
        Route::PostWork(author) => {
            let data: Map<String, Value> = body(event)?;
            let field = |name: &str| -> Result<String, StatusCode> {
                data.get(name)
                    .and_then(Value::as_str)
                    .map(String::from)
                    .ok_or(BAD)
            };
            let work: Work = Work {
                title: field("title")?,
                source: field("source")?,
                credit: field("credit")?,
                note: field("note")?,
                code: field("code")?,
                theme: field("theme")?,
            }
            .validated()
            .ok_or(BAD)?;
            Command::Save(author, Publication::Work(work))
        }
        Route::PostComment(author) => {
            let work_id: String = parent()?.into();
            let data: Map<String, Value> = body(event)?;
            let text: String = data
                .get("text")
                .and_then(Value::as_str)
                .map(String::from)
                .ok_or(BAD)?;
            let payload: Comment = Comment { text }.validated().ok_or(BAD)?;
            Command::Save(author, Publication::Comment { work_id, payload })
        }
    };
    Ok(Plan::Database(command))
}

/// API Gateway HTTP API v2 ペイロード形式の JSON レスポンスを生成する。
///
/// 既定の `Cache-Control` は `"no-store"` とし、公開 `GET` の正常応答（`200 OK`）のみ呼び出し側で上書きする。
fn response(status: StatusCode, body: Value) -> Value {
    json!({
        "statusCode": status.as_u16(),
        "headers": {"Content-Type": "application/json", "Cache-Control": "no-store"},
        "body": body.to_string(),
        "isBase64Encoded": false
    })
}

/// 検証済み [`Command`] を [`Repository`] 上で実行し、鮮度保証ヘッダ付きの HTTP 応答を構築する。
///
/// ## 保存後 1 時間以内の鮮度保証契約（設計 003 / Issue #6）
///
/// 1. `Query` 開始前の時刻 `R`（`start`）を記録し、絶対期限 `E = floor(R) + 3540`（Unix 秒）を算出する。
/// 2. 強整合 `Query` 完了後の時刻 `now` から残余秒数 `N = floor(E - now)` を算出し、`X-Gallery-Expires: E` と
///    `Cache-Control: public, max-age=0, s-maxage=N, must-revalidate, stale-if-error=0` を付与する。
/// 3. システム時計がエポック異常（`0`）・逆行（`now < start`）・または残余 1 秒未満（`N == 0`）の場合は、
///    期限超過キャッシュを防ぐため `503 Service Unavailable`（`Cache-Control: no-store`）とする。
async fn execute(
    command: Command<'_>,
    db: impl Repository,
    clock: impl Fn() -> Duration,
    issue: impl FnOnce(u64) -> Option<String>,
) -> Result<Value, StatusCode> {
    let start: Duration = clock();
    if start.is_zero() {
        return Err(DOWN);
    }
    let rows: Vec<Value> = match command {
        Command::Save(author, publication) => {
            if let Publication::Comment { work_id, .. } = &publication
                && !db.work_exists(work_id).await.map_err(|_| DOWN)?
            {
                return Err(StatusCode::NOT_FOUND);
            }
            let issued_at: Duration = clock();
            if issued_at < start {
                return Err(DOWN);
            }
            let now_ms: u64 = issued_at.as_millis().try_into().map_err(|_| DOWN)?;
            let id: String = issue(now_ms).ok_or(DOWN)?;
            db.save(&id, author, publication).await.map_err(|_| DOWN)?;
            return Ok(response(StatusCode::CREATED, json!({"id": id})));
        }
        Command::Works => db
            .list_works()
            .await
            .map_err(|_| DOWN)?
            .into_iter()
            .map(|row: Published<Work>| {
                let w: Work = row.payload;
                json!({
                    "id": row.id, "title": w.title, "source": w.source,
                    "credit": w.credit, "note": w.note, "code": w.code, "theme": w.theme
                })
            })
            .collect(),
        Command::Comments(parent) => db
            .list_comments(parent)
            .await
            .map_err(|_| DOWN)?
            .into_iter()
            .map(|row: Published<Comment>| json!({"id": row.id, "text": row.payload.text}))
            .collect(),
    };
    let mut reply: Value = response(StatusCode::OK, Value::Array(rows));
    // Query 前の絶対期限を維持し、時計の巻き戻りで TTL を延長しない。
    let expires: u64 = start.as_secs().checked_add(3540).ok_or(DOWN)?;
    let now: Duration = clock();
    let remaining: u64 = Duration::from_secs(expires).saturating_sub(now).as_secs();
    if now < start || remaining == 0 {
        return Err(DOWN);
    }
    reply["headers"]["X-Gallery-Expires"] = json!(expires.to_string());
    reply["headers"]["Cache-Control"] = json!(format!(
        "public, max-age=0, s-maxage={remaining}, must-revalidate, stale-if-error=0"
    ));
    Ok(reply)
}

/// API Gateway HTTP API（v2）の Lambda イベント JSON を受け取り、HTTP レスポンス JSON を返すエントリー関数。
///
/// ## 入力サニタイズと非個人化境界
///
/// - **JWT 署名検証の分担**: トークンの署名・`iss`・`aud`・`exp` は API Gateway JWT オーソライザーが検証し、
///   本関数は `POST` 時の `token_use == "access"` と非空白 `sub`（どちらも文字列型のみ受理、数値等の暗黙文字列化は拒否）を検証する。
/// - **ビューア転送属性の遮断**: CloudFront の `/api/*`（`AllViewerExceptHostHeader`）から非 ASCII 文字を含む `Cookie` や任意ヘッダ、
///   クエリ文字列等が転送されても `ApiGatewayV2httpRequest` の `HeaderMap` デシリアライズ失敗（`400` 誤応答・共有キャッシュ汚染）や
///   公開 `GET` の個人化が起きないよう、本 API で使用しない `headers`・`cookies`・`queryStringParameters`・`rawQueryString`・`stageVariables`
///   はデシリアライズ前に除去する。
pub async fn handle<R: Repository>(
    mut raw: Value,
    factory: impl FnOnce() -> R,
    clock: impl Fn() -> Duration,
    issue: impl FnOnce(u64) -> Option<String>,
) -> Value {
    let error = |status: StatusCode| -> Value { response(status, json!({})) };
    let post: bool = match raw
        .pointer("/requestContext/http/method")
        .and_then(Value::as_str)
    {
        Some("POST") => true,
        Some("GET") => false,
        _ => return error(StatusCode::NOT_FOUND),
    };
    if let Some(object) = raw.as_object_mut() {
        for unused in [
            "headers",
            "cookies",
            "queryStringParameters",
            "rawQueryString",
            "stageVariables",
        ] {
            object.remove(unused);
        }
        if let Some(params) = object
            .get_mut("pathParameters")
            .and_then(Value::as_object_mut)
        {
            params.retain(|_, v: &mut Value| v.is_string());
        }
    }
    // 非文字列の claim を文字列に変換しない。認可判定自体は dispatch で行う。
    if let Some(auth) = raw.pointer_mut("/requestContext/authorizer") {
        *auth = if post {
            let claims: &Value = &auth["jwt"]["claims"];
            match (claims["token_use"].as_str(), claims["sub"].as_str()) {
                (Some(token), Some(sub)) => {
                    json!({"jwt": {"claims": {"token_use": token, "sub": sub}}})
                }
                _ => Value::Null,
            }
        } else {
            Value::Null
        };
    }
    let Ok(event): Result<Event, serde_json::Error> = serde_json::from_value::<Event>(raw) else {
        return error(BAD);
    };
    dispatch(&event, validate, factory, |cmd: Command<'_>, db: R| {
        execute(cmd, db, clock, issue)
    })
    .await
    .unwrap_or_else(error)
}
