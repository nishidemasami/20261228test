use aws_lambda_events::apigw::ApiGatewayV2httpRequest;
use gallery_api::{Plan, Route, dispatch};
use http::{Method, StatusCode};
use std::cell::Cell;

const GET: &str = include_str!("../../events/get-works.json");
const POST: &str = include_str!("../../events/post-works.json");
const COMMENTS: &str = include_str!("../../events/get-comments.json");
const COMMENT: &str = include_str!("../../events/post-comments.json");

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

#[tokio::test]
async fn no_factory_or_db_on_rejection_or_local_response() {
    let mut unknown: ApiGatewayV2httpRequest = serde_json::from_str(GET).unwrap();
    unknown.route_key = Some("$default".into());
    let mut conflict: ApiGatewayV2httpRequest = serde_json::from_str(GET).unwrap();
    conflict.request_context.route_key = Some("POST /api/works".into());
    unknown.request_context.route_key = unknown.route_key.clone();
    let mut mismatch: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    mismatch.request_context.http.method = Method::GET;
    let mut missing: ApiGatewayV2httpRequest = serde_json::from_str(COMMENT).unwrap();
    missing.request_context.authorizer = None;
    missing.path_parameters.clear();
    let mut invalid: ApiGatewayV2httpRequest = serde_json::from_str(COMMENTS).unwrap();
    invalid.path_parameters.clear();
    let mut empty: ApiGatewayV2httpRequest = serde_json::from_str(POST).unwrap();
    empty.body = None;
    for (event, expected) in [
        (unknown, Err(StatusCode::NOT_FOUND)),
        (conflict, Err(StatusCode::NOT_FOUND)),
        (mismatch, Err(StatusCode::NOT_FOUND)),
        (missing, Err(StatusCode::UNAUTHORIZED)),
        (
            serde_json::from_str(&POST.replace("access", "id")).unwrap(),
            Err(StatusCode::UNAUTHORIZED),
        ),
        (
            serde_json::from_str(&POST.replace("fixture-user", "  ")).unwrap(),
            Err(StatusCode::UNAUTHORIZED),
        ),
        (invalid, Err(StatusCode::BAD_REQUEST)),
        (empty, Err(StatusCode::BAD_REQUEST)),
        (serde_json::from_str(GET).unwrap(), Ok(())),
    ] {
        let calls: Cell<u8> = Cell::new(0);
        let result: Result<(), StatusCode> = dispatch(
            &event,
            |route, request| match route {
                Route::ListWorks => Ok(Plan::Reply(())),
                Route::ListComments | Route::PostComment(_)
                    if !request.path_parameters.contains_key("id") =>
                {
                    Err(StatusCode::BAD_REQUEST)
                }
                Route::PostWork(_) if request.body.is_none() => Err(StatusCode::BAD_REQUEST),
                _ => Ok(Plan::Database(())),
            },
            || calls.set(calls.get() + 1),
            |_, _| async { panic!("unexpected DB access") },
        )
        .await;
        assert_eq!(calls.get(), 0);
        assert_eq!(result, expected);
    }
}
