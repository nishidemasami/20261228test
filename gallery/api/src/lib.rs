//! HTTP API v2 の処理選択とリクエスト単位の遅延生成。
use aws_lambda_events::apigw::ApiGatewayV2httpRequest;
use http::{Method, StatusCode};

/// POST の投稿者は Gateway が検証した JWT に限定する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route<'a> {
    /// 作品一覧
    ListWorks,
    /// コメント一覧
    ListComments,
    /// 作品投稿
    PostWork(&'a str),
    /// コメント投稿
    PostComment(&'a str),
}

/// 入力検証に成功した処理の依存先。
pub enum Plan<T, U> {
    /// DB 不要の応答
    Reply(U),
    /// DB を使う検証済みコマンド
    Database(T),
}

fn select(event: &ApiGatewayV2httpRequest) -> Result<Route<'_>, StatusCode> {
    if let Some(context_key) = &event.request_context.route_key
        && Some(context_key) != event.route_key.as_ref()
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let subject = || {
        event
            .request_context
            .authorizer
            .as_ref()
            .and_then(|auth| auth.jwt.as_ref())
            .map(|jwt| &jwt.claims)
            .filter(|claims| {
                claims
                    .get("token_use")
                    .is_some_and(|value| value == "access")
            })
            .and_then(|claims| claims.get("sub"))
            .map(String::as_str)
            .filter(|value| !value.trim().is_empty())
            .ok_or(StatusCode::UNAUTHORIZED)
    };
    match (
        &event.request_context.http.method,
        event.route_key.as_deref(),
    ) {
        (&Method::GET, Some("GET /api/works")) => Ok(Route::ListWorks),
        (&Method::GET, Some("GET /api/works/{id}/comments")) => Ok(Route::ListComments),
        (&Method::POST, Some("POST /api/works")) => Ok(Route::PostWork(subject()?)),
        (&Method::POST, Some("POST /api/works/{id}/comments")) => {
            Ok(Route::PostComment(subject()?))
        }
        _ => Err(StatusCode::NOT_FOUND),
    }
}

/// validate は ID・本文を検証し、失敗時に Err を返す。
/// factory は再利用可能なクライアントを捕捉し、DB 処理の直前に一度だけ生成する。
pub async fn dispatch<'a, T, U, R, F: Future<Output = Result<U, StatusCode>>>(
    event: &'a ApiGatewayV2httpRequest,
    validate: impl FnOnce(Route<'a>, &'a ApiGatewayV2httpRequest) -> Result<Plan<T, U>, StatusCode>,
    factory: impl FnOnce() -> R,
    execute: impl FnOnce(T, R) -> F,
) -> Result<U, StatusCode> {
    match validate(select(event)?, event)? {
        Plan::Reply(response) => Ok(response),
        Plan::Database(command) => execute(command, factory()).await,
    }
}
