use super::{Plan, Route, dispatch};
use aws_lambda_events::apigw::ApiGatewayV2httpRequest as Event;
use gallery_domain::{Comment, Publication, Repository, Work, valid_id};
use http::StatusCode;
use serde_json::{Value, json};
use std::time::Duration;

const BAD: StatusCode = StatusCode::BAD_REQUEST;
const DOWN: StatusCode = StatusCode::SERVICE_UNAVAILABLE;

enum Command<'a> {
    Works,
    Comments(&'a str),
    Save(&'a str, Publication),
}

fn body(event: &Event) -> Result<Value, StatusCode> {
    let raw = event.body.as_deref().ok_or(BAD)?;
    if event.is_base64_encoded || raw.encode_utf16().count() > 50000 {
        return Err(BAD);
    }
    serde_json::from_str(raw).map_err(|_| BAD)
}

fn validate<'a>(
    route: Route<'a>,
    event: &'a Event,
) -> Result<Plan<Command<'a>, Value>, StatusCode> {
    let parent = || {
        event
            .path_parameters
            .get("id")
            .map(String::as_str)
            .filter(|id| valid_id(id))
            .ok_or(BAD)
    };
    let command = match route {
        Route::ListWorks => Command::Works,
        Route::ListComments => Command::Comments(parent()?),
        Route::PostWork(author) => {
            let data = body(event)?;
            let field = |name: &str| data[name].as_str().map(String::from).ok_or(BAD);
            let work = Work {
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
            let work_id = parent()?.into();
            let payload = Comment {
                text: body(event)?["text"].as_str().ok_or(BAD)?.into(),
            }
            .validated()
            .ok_or(BAD)?;
            Command::Save(author, Publication::Comment { work_id, payload })
        }
    };
    Ok(Plan::Database(command))
}

fn response(status: StatusCode, body: Value) -> Value {
    json!({
        "statusCode": status.as_u16(),
        "headers": {"Content-Type": "application/json", "Cache-Control": "no-store"},
        "body": body.to_string(),
        "isBase64Encoded": false
    })
}

async fn execute(
    command: Command<'_>,
    db: impl Repository,
    clock: impl Fn() -> Duration,
    issue: impl FnOnce(u64) -> Option<String>,
) -> Result<Value, StatusCode> {
    let start = clock();
    let rows: Vec<Value> = match command {
        Command::Save(author, publication) => {
            if let Publication::Comment { work_id, .. } = &publication
                && !db.work_exists(work_id).await.map_err(|_| DOWN)?
            {
                return Err(StatusCode::NOT_FOUND);
            }
            let id = issue(clock().as_millis().try_into().map_err(|_| DOWN)?).ok_or(DOWN)?;
            db.save(&id, author, publication).await.map_err(|_| DOWN)?;
            return Ok(response(StatusCode::CREATED, json!({"id":id})));
        }
        Command::Works => db
            .list_works()
            .await
            .map_err(|_| DOWN)?
            .into_iter()
            .map(|row| {
                let w = row.payload;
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
            .map(|row| json!({"id":row.id,"text":row.payload.text}))
            .collect(),
    };
    let mut reply = response(StatusCode::OK, Value::Array(rows));
    // Query 前の絶対期限を維持し、時計の巻き戻りで TTL を延長しない。
    let expires = start.as_secs().checked_add(3540).ok_or(DOWN)?;
    let now = clock();
    let remaining = Duration::from_secs(expires).saturating_sub(now).as_secs();
    if now < start || remaining == 0 {
        return Err(DOWN);
    }
    reply["headers"]["X-Gallery-Expires"] = json!(expires.to_string());
    reply["headers"]["Cache-Control"] = json!(format!(
        "public, max-age=0, s-maxage={remaining}, must-revalidate, stale-if-error=0"
    ));
    Ok(reply)
}

/// HTTP API v2 の Lambda 入力。署名検証は Gateway で行う。
pub async fn handle<R: Repository>(
    mut raw: Value,
    factory: impl FnOnce() -> R,
    clock: impl Fn() -> Duration,
    issue: impl FnOnce(u64) -> Option<String>,
) -> Value {
    let error = |status| response(status, json!({}));
    let post = match raw
        .pointer("/requestContext/http/method")
        .and_then(Value::as_str)
    {
        Some("POST") => true,
        Some("GET") => false,
        _ => return error(StatusCode::NOT_FOUND),
    };
    // 非文字列の claim を文字列に変換しない。認可判定自体は dispatch で行う。
    if let Some(auth) = raw.pointer_mut("/requestContext/authorizer") {
        *auth = if post {
            let claims = &auth["jwt"]["claims"];
            match (claims["token_use"].as_str(), claims["sub"].as_str()) {
                (Some(token), Some(sub)) => json!({"jwt":{"claims":{"token_use":token,"sub":sub}}}),
                _ => Value::Null,
            }
        } else {
            Value::Null
        };
    }
    let Ok(event) = serde_json::from_value::<Event>(raw) else {
        return error(BAD);
    };
    dispatch(&event, validate, factory, |cmd, db| {
        execute(cmd, db, clock, issue)
    })
    .await
    .unwrap_or_else(error)
}
