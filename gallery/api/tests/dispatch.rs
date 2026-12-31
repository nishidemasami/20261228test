//! `gallery_api::dispatch` のルート選択・JWT クレーム認可・入力検証・遅延 `Repository` 生成順序の統合テスト。
//!
//! `gallery/events/*.json` の共通 HTTP API v2 フィクスチャを入力とし、後続の PR C が本物の `validate` と
//! DynamoDB `Repository` を接続する際の呼び出し回数契約（正常系は生成 1 回、拒否・即時応答は生成 0 回、
//! `404` / `401` 時は `validate` も 0 回、DB 障害時も再生成なし）を検証する。

use std::cell::Cell;
use std::collections::HashMap;

use aws_lambda_events::apigw::{
    ApiGatewayRequestAuthorizer, ApiGatewayRequestAuthorizerJwtDescription, ApiGatewayV2httpRequest,
};
use gallery_api::{Plan, Route, dispatch};
use http::{Method, StatusCode};

/// 公開作品一覧取得（`GET /api/works`）の共通イベント例。
const GET: &str = include_str!("../../events/get-works.json");
/// 作品投稿（`POST /api/works`）の共通イベント例。
const POST: &str = include_str!("../../events/post-works.json");
/// 公開コメント一覧取得（`GET /api/works/{id}/comments`）の共通イベント例。
const COMMENTS: &str = include_str!("../../events/get-comments.json");
/// コメント投稿（`POST /api/works/{id}/comments`）の共通イベント例。
const COMMENT: &str = include_str!("../../events/post-comments.json");

/// 4 つの定義済みルートすべてにおいて、入力検証（`validate`）完了後にのみ `factory` が 1 回だけ呼ばれ、
/// 生成されたインスタンスが `execute` に渡されることを検証する。
#[tokio::test]
async fn routes_create_once_after_validation() {
    for (json, expected) in [
        (GET, Route::ListWorks),
        (POST, Route::PostWork("fixture-user")),
        (COMMENTS, Route::ListComments),
        (COMMENT, Route::PostComment("fixture-user")),
    ] {
        let event: ApiGatewayV2httpRequest = serde_json::from_str(json).unwrap();
        let calls: Cell<u8> = Cell::new(0);
        let result: Result<(), StatusCode> = dispatch(
            &event,
            |route, _| {
                assert_eq!(route, expected);
                // validate 実行中はまだ factory が一度も呼ばれていないこと。
                assert_eq!(calls.get(), 0);
                Ok(Plan::Database(route))
            },
            || {
                calls.set(calls.get() + 1);
                &calls
            },
            |command, repository| async move {
                assert_eq!(command, expected);
                assert_eq!(repository.get(), 1);
                Ok(())
            },
        )
        .await;
        assert_eq!(result, Ok(()));
        assert_eq!(calls.get(), 1);
    }
}

/// ルート不一致（`404`）・認証失敗（`401`）・入力検証失敗（`400`）・DB 不要応答（`Plan::Reply`）のいずれにおいても、
/// `factory` および `execute` が一度も呼ばれないことを検証する。
/// あわせて `404`・`401` では `validate` 自体も呼ばれないことを確認する。
#[tokio::test]
async fn no_factory_or_db_on_rejection_or_local_response() {
    // 1. 未知の routeKey（"$default"）
    let mut unknown: ApiGatewayV2httpRequest = serde_json::from_str(GET).unwrap();
    unknown.route_key = Some("$default".into());
    unknown.request_context.route_key = unknown.route_key.clone();

    // 2. トップレベル routeKey と requestContext.routeKey の食い違い
    let mut conflict: ApiGatewayV2httpRequest = serde_json::from_str(GET).unwrap();
    conflict.request_context.route_key = Some("POST /api/works".into());

    // 3. 両方の routeKey が欠落（None）
    let mut no_route_key: ApiGatewayV2httpRequest = serde_json::from_str(GET).unwrap();
    no_route_key.route_key = None;
    no_route_key.request_context.route_key = None;

    // 4. HTTP メソッドと routeKey の食い違い
    let mut mismatch: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    mismatch.request_context.http.method = Method::GET;

    // 5. POST で authorizer 自体が欠落（pathParameters も空にし、400 より先に 401 となることも確認）
    let mut missing_auth: ApiGatewayV2httpRequest = serde_json::from_str(COMMENT).unwrap();
    missing_auth.request_context.authorizer = None;
    missing_auth.path_parameters.clear();

    // 6. POST で authorizer は存在するが jwt が None
    let mut missing_jwt: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    missing_jwt.request_context.authorizer = Some(ApiGatewayRequestAuthorizer::default());

    // 7. POST で token_use クレームが欠落
    let mut missing_token_use: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    missing_token_use
        .request_context
        .authorizer
        .as_mut()
        .unwrap()
        .jwt
        .as_mut()
        .unwrap()
        .claims
        .remove("token_use");

    // 8. POST で sub クレームが欠落
    let mut missing_sub: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    missing_sub
        .request_context
        .authorizer
        .as_mut()
        .unwrap()
        .jwt
        .as_mut()
        .unwrap()
        .claims
        .remove("sub");

    // 9. GET コメント一覧で必須パスパラメータ id が欠落（validate で 400）
    let mut invalid: ApiGatewayV2httpRequest = serde_json::from_str(COMMENTS).unwrap();
    invalid.path_parameters.clear();

    // 10. POST 作品投稿で認証通過後に body が欠落（validate で 400）
    let mut empty: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    empty.body = None;

    for (event, expected, expected_validate_calls) in [
        (unknown, Err(StatusCode::NOT_FOUND), 0u8),
        (conflict, Err(StatusCode::NOT_FOUND), 0u8),
        (no_route_key, Err(StatusCode::NOT_FOUND), 0u8),
        (mismatch, Err(StatusCode::NOT_FOUND), 0u8),
        (missing_auth, Err(StatusCode::UNAUTHORIZED), 0u8),
        (missing_jwt, Err(StatusCode::UNAUTHORIZED), 0u8),
        (missing_token_use, Err(StatusCode::UNAUTHORIZED), 0u8),
        (missing_sub, Err(StatusCode::UNAUTHORIZED), 0u8),
        (
            serde_json::from_str(&POST.replace("access", "id")).unwrap(),
            Err(StatusCode::UNAUTHORIZED),
            0u8,
        ),
        (
            serde_json::from_str(&POST.replace("fixture-user", "")).unwrap(),
            Err(StatusCode::UNAUTHORIZED),
            0u8,
        ),
        (
            serde_json::from_str(&POST.replace("fixture-user", "  ")).unwrap(),
            Err(StatusCode::UNAUTHORIZED),
            0u8,
        ),
        (invalid, Err(StatusCode::BAD_REQUEST), 1u8),
        (empty, Err(StatusCode::BAD_REQUEST), 1u8),
        (serde_json::from_str(GET).unwrap(), Ok(()), 1u8),
    ] {
        let validate_calls: Cell<u8> = Cell::new(0);
        let factory_calls: Cell<u8> = Cell::new(0);
        let result: Result<(), StatusCode> = dispatch(
            &event,
            |route, request| {
                validate_calls.set(validate_calls.get() + 1);
                match route {
                    Route::ListWorks => Ok(Plan::Reply(())),
                    Route::ListComments | Route::PostComment(_)
                        if !request.path_parameters.contains_key("id") =>
                    {
                        Err(StatusCode::BAD_REQUEST)
                    }
                    Route::PostWork(_) if request.body.is_none() => Err(StatusCode::BAD_REQUEST),
                    _ => Ok(Plan::Database(())),
                }
            },
            || factory_calls.set(factory_calls.get() + 1),
            |_, _| async { panic!("unexpected DB access") },
        )
        .await;
        assert_eq!(validate_calls.get(), expected_validate_calls);
        assert_eq!(factory_calls.get(), 0);
        assert_eq!(result, expected);
    }
}

/// トップレベルまたは `requestContext` の片方のみに `routeKey` がある場合の対称な解決、
/// 公開 `GET` が不正な `authorizer` に影響されない非個人化契約、および `execute` 失敗時に `factory` が再実行されないことを検証する。
#[tokio::test]
async fn symmetric_route_key_public_get_non_personalization_and_single_factory_on_db_error() {
    // トップレベル routeKey のみ設定（requestContext.routeKey = None）
    let mut top_only: ApiGatewayV2httpRequest = serde_json::from_str(GET).unwrap();
    top_only.request_context.route_key = None;

    // requestContext.routeKey のみ設定（トップレベル routeKey = None）
    let mut context_only: ApiGatewayV2httpRequest = serde_json::from_str(GET).unwrap();
    context_only.route_key = None;

    // 公開 GET に ID トークンや空白 sub の authorizer が付与されていても 401 にならず公開ルートとして扱う
    let mut public_get_with_id_token: ApiGatewayV2httpRequest =
        serde_json::from_str(COMMENTS).unwrap();
    let mut claims: HashMap<String, String> = HashMap::new();
    claims.insert("token_use".into(), "id".into());
    claims.insert("sub".into(), "   ".into());
    let mut authorizer: ApiGatewayRequestAuthorizer = ApiGatewayRequestAuthorizer::default();
    let mut jwt: ApiGatewayRequestAuthorizerJwtDescription =
        ApiGatewayRequestAuthorizerJwtDescription::default();
    jwt.claims = claims;
    authorizer.jwt = Some(jwt);
    public_get_with_id_token.request_context.authorizer = Some(authorizer);

    for (event, expected_route) in [
        (top_only, Route::ListWorks),
        (context_only, Route::ListWorks),
        (public_get_with_id_token, Route::ListComments),
    ] {
        let factory_calls: Cell<u8> = Cell::new(0);
        let result: Result<Route<'_>, StatusCode> = dispatch(
            &event,
            |route, _| Ok(Plan::Database(route)),
            || {
                factory_calls.set(factory_calls.get() + 1);
            },
            |route, ()| async move { Ok(route) },
        )
        .await;
        assert_eq!(result, Ok(expected_route));
        assert_eq!(factory_calls.get(), 1);
    }

    // DB 障害（503 Service Unavailable）発生時も factory は 1 回のみで再生成されないこと
    let post_event: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    let factory_calls: Cell<u8> = Cell::new(0);
    let error_result: Result<(), StatusCode> = dispatch(
        &post_event,
        |route, _| Ok(Plan::Database(route)),
        || {
            factory_calls.set(factory_calls.get() + 1);
        },
        |_route, ()| async { Err(StatusCode::SERVICE_UNAVAILABLE) },
    )
    .await;
    assert_eq!(error_result, Err(StatusCode::SERVICE_UNAVAILABLE));
    assert_eq!(factory_calls.get(), 1);
}
