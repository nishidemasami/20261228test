//! `gallery_api::handle` からループバック限定の DynamoDB 代替サーバーまでを通す HTTP API v2 結合テスト。
//!
//! ルート判定・JWT クレーム認可・非 ASCII ビューア転送属性の遮断・ID/本文/URL/UTF-16 境界検証・
//! 強整合 `Query` / `GetItem` / `PutItem`・遅延 `Repository` 1 回生成・期限ヘッダ（`X-Gallery-Expires` / `s-maxage`）と
//! システム時計異常時の `503` fail-closed 動作を検証する。

use std::{
    cell::Cell,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

use gallery_api::handle;
use gallery_dynamodb::{Client, DynamoRepository, config};
use serde_json::{Map, Value, json};

const WORKS: &str = include_str!("../../events/get-works.json");
const COMMENTS: &str = include_str!("../../events/get-comments.json");
const WORK: &str = include_str!("../../events/post-works.json");
const COMMENT: &str = include_str!("../../events/post-comments.json");
const PARENT: &str = "1798700400000-12345678-abcd-4000-8000-0123456789ab";
const NEW: &str = "1798700400001-12345678-abcd-4000-8000-0123456789ab";

fn event(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap()
}

fn check(response: &Value, status: u16, body: Value) {
    assert_eq!(response["statusCode"], status, "{response}");
    assert_eq!(event(response["body"].as_str().unwrap()), body);
    if status != 200 {
        assert_eq!(response["headers"]["Cache-Control"], "no-store");
    }
}

async fn rejected(input: Value, status: u16) {
    let reply: Value = handle::<DynamoRepository>(
        input,
        || panic!("unexpected factory"),
        || panic!(),
        |_| panic!(),
    )
    .await;
    check(&reply, status, json!({}));
}

#[tokio::test]
async fn rejected_before_factory() {
    for route in [COMMENT, WORK] {
        for claims in [
            Value::Null,
            json!({"token_use": "id", "sub": "user"}),
            json!({"token_use": "access", "sub": " "}),
            json!({"token_use": "access", "sub": 123}),
        ] {
            let mut e: Value = event(route);
            e["requestContext"]["authorizer"]["jwt"]["claims"] = claims;
            e["headers"] = json!({"authorization": "Bearer mock", "cookie": "name=日本語"});
            e["cookies"] = json!(["name=日本語"]);
            e["queryStringParameters"] = json!({"q": "日本語"});
            e["body"] = json!("{\"sub\":\"fake\"}");
            e["pathParameters"] = json!({"id": 123});
            rejected(e, 401).await;
        }
        for body in [
            Value::Null,
            json!("123"),
            json!("\"text\""),
            json!("[]"),
            json!("bad"),
            json!("{}"),
            json!(" ".repeat(50_001)),
        ] {
            let mut e: Value = event(route);
            e["body"] = body;
            rejected(e, 400).await;
        }
        let mut e: Value = event(route);
        e["isBase64Encoded"] = json!(true);
        rejected(e, 400).await;
    }
    for route in [COMMENT, COMMENTS] {
        for id in [
            String::new(),
            PARENT[1..].into(),
            format!("{}-{}", &PARENT[..13], "a".repeat(36)),
            PARENT.to_uppercase(),
            PARENT.replace("-4000", "-3000"),
            PARENT.replace("-8000", "-7000"),
            PARENT.replace("8-ab", "-8ab"),
            format!("{PARENT}\n"),
        ] {
            let mut e: Value = event(route);
            e["pathParameters"]["id"] = json!(id);
            rejected(e, 400).await;
        }
        let mut e: Value = event(route);
        e["pathParameters"] = json!({});
        rejected(e, 400).await;
    }
    for method in [json!("PUT"), Value::Null, json!("POST")] {
        let mut e: Value = event(WORKS);
        e["requestContext"]["http"]["method"] = method;
        e["headers"] = json!({"x-viewer": "日本語"});
        rejected(e, 404).await;
    }
    let mut e: Value = event(WORKS);
    e["routeKey"] = json!("GET /unknown");
    e["headers"] = json!({"cookie": "session=日本語"});
    rejected(e.clone(), 404).await;
    e["requestContext"]["routeKey"] = e["routeKey"].clone();
    rejected(e, 404).await;
    for key in ["title", "source", "credit", "code", "note", "theme", "text"] {
        for invalid in [json!(42), json!(" "), json!("𠮷".repeat(3001))] {
            let mut e: Value = event(if key == "text" { COMMENT } else { WORK });
            let mut data: Value = event(e["body"].as_str().unwrap());
            data[key] = invalid;
            e["body"] = json!(data.to_string());
            rejected(e, 400).await;
        }
    }
    // 出典 URL 内のタブ・改行混入（スラッシュ省略形バイパス等）も factory 呼び出し前に 400 で拒否する。
    for bad_source in ["https://\t/example.org", "https://ex\tample.org/"] {
        let mut e: Value = event(WORK);
        let mut data: Value = event(e["body"].as_str().unwrap());
        data["source"] = json!(bad_source);
        e["body"] = json!(data.to_string());
        rejected(e, 400).await;
    }
}

/// モック DynamoDB サーバーが記録した 1 回分の操作名とリクエスト JSON。
type RecordedCall = (String, Value);

/// 予定した応答ごとに SDK の実際の操作名と JSON を記録する（認証ヘッダは保存しない）。
async fn run(input: Value, answers: Vec<Value>, elapsed: i64) -> (Value, Vec<RecordedCall>) {
    let listener: TcpListener = TcpListener::bind("127.0.0.1:0").unwrap();
    let sdk_config: config::Config = config::Builder::new()
        .behavior_version_latest()
        .endpoint_url(format!("http://{}", listener.local_addr().unwrap()))
        .region(config::Region::new("us-east-1"))
        .credentials_provider(config::Credentials::new(
            "local", "local", None, None, "mock",
        ))
        .retry_config(config::retry::RetryConfig::disabled())
        .build();
    let client: Client = Client::from_conf(sdk_config);
    let (tx, rx): (Sender<RecordedCall>, Receiver<RecordedCall>) = mpsc::channel();
    std::thread::spawn(move || {
        for answer in answers {
            let (mut stream, _): (TcpStream, _) = listener.accept().unwrap();
            let mut reader: BufReader<&TcpStream> = BufReader::new(&stream);
            let mut size: usize = 0;
            let mut op: String = String::new();
            for line in reader.by_ref().lines() {
                let line: String = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some((key, v)) = line.split_once(':') {
                    if key.eq_ignore_ascii_case("content-length") {
                        size = v.trim().parse().unwrap();
                    }
                    if key.eq_ignore_ascii_case("x-amz-target") {
                        op = v.rsplit('.').next().unwrap().into();
                    }
                }
            }
            let mut bytes: Vec<u8> = vec![0; size];
            reader.read_exact(&mut bytes).unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            let answer: Value = if let Some(mut items) = answer.as_array().cloned() {
                if request["ScanIndexForward"] == false {
                    items.reverse();
                }
                let limit: usize = request["Limit"].as_u64().unwrap() as usize;
                items.truncate(limit);
                json!({"Items": items})
            } else {
                answer
            };
            tx.send((op, request)).unwrap();
            let status: &str = if answer.is_null() {
                "500 Internal Server Error"
            } else {
                "200 OK"
            };
            let body: String = answer.to_string();
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Type: application/x-amz-json-1.0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .unwrap();
        }
    });
    let count: Cell<u8> = Cell::new(0);
    let time: Cell<u64> = Cell::new(1_000_999);
    let reply: Value = handle(
        input,
        || {
            count.set(count.get() + 1);
            DynamoRepository::new(client, "gallery".into())
        },
        || Duration::from_millis(time.replace((1_000_999i64 + elapsed) as u64)),
        |_| Some(NEW.into()),
    )
    .await;
    assert_eq!(count.get(), 1);
    (reply, rx.try_iter().collect())
}

#[tokio::test]
async fn public_query_and_deadline() {
    for (route, pk) in [(WORKS, "works"), (COMMENTS, PARENT)] {
        let mut items: Vec<Value> = vec![];
        let mut expected: Vec<Value> = vec![];
        for i in 0..31 {
            let id: String = format!("{i:013}-12345678-abcd-4000-8000-0123456789ab");
            let mut published: Value = if route == WORKS {
                json!({
                    "title": "作品", "source": format!("https://example.org/{}", "a".repeat(501)),
                    "credit": "作者", "note": "解説", "theme": "legacy", "code": "  x  "
                })
            } else {
                json!({"text": "旧コメント"})
            };
            let mut payload: Value = json!({"author": {"S": "private"}, "extra": {"S": "private"}});
            let obj: &Map<String, Value> = published.as_object().unwrap();
            for (k, v) in obj {
                payload[k] = json!({"S": v});
            }
            items.push(json!({
                "pk": {"S": pk}, "author": {"S": "private"},
                "id": {"S": id}, "payload": {"M": payload}
            }));
            published["id"] = json!(id);
            expected.push(published);
        }
        let mut input: Value = event(route);
        input["requestContext"]["authorizer"] = json!({"jwt": {"claims": {"sub": "ignored"}}});
        // CloudFront AllViewerExceptHostHeader から転送される非 ASCII Cookie・ヘッダ・クエリに依存しないこと。
        input["headers"] = json!({"cookie": "lang=日本語", "x-custom": "非ASCIIヘッダ"});
        input["cookies"] = json!(["lang=日本語"]);
        input["queryStringParameters"] = json!({"filter": "日本語"});
        input["rawQueryString"] = json!("filter=%E6%97%A5%E6%9C%AC%E8%AA%9E");
        input["stageVariables"] = json!({"env": 123});
        let (reply, requests): (Value, Vec<(String, Value)>) =
            run(input, vec![Value::Array(items)], 1002).await;
        expected.reverse();
        expected.truncate(30);
        check(&reply, 200, Value::Array(expected));
        assert_eq!(
            requests,
            vec![(
                "Query".into(),
                json!({
                    "TableName": "gallery", "KeyConditionExpression": "pk = :pk",
                    "ExpressionAttributeValues": {":pk": {"S": pk}},
                    "ConsistentRead": true, "ScanIndexForward": false,
                    "Limit": 30, "ProjectionExpression": "id, payload"
                })
            )]
        );
        assert_eq!(reply["headers"]["X-Gallery-Expires"], "4540");
        assert_eq!(
            reply["headers"]["Cache-Control"],
            "public, max-age=0, s-maxage=3537, must-revalidate, stale-if-error=0"
        );
        for elapsed in [-1i64, 3_538_002, 3_599_000, 3_600_000, 3_601_000] {
            let (reply, requests): (Value, Vec<(String, Value)>) =
                run(event(route), vec![json!([])], elapsed).await;
            check(&reply, 503, json!({}));
            assert_eq!(requests.len(), 1);
        }
        let (reply, requests): (Value, Vec<(String, Value)>) =
            run(event(route), vec![json!([])], 3_538_001).await;
        check(&reply, 200, json!([]));
        assert_eq!(requests.len(), 1);
        assert!(
            reply["headers"]["Cache-Control"]
                .as_str()
                .unwrap()
                .contains("s-maxage=1,")
        );
    }
}

#[tokio::test]
async fn epoch_zero_clock_fails_closed_without_db_calls() {
    for raw_route in [WORKS, COMMENTS, WORK, COMMENT] {
        let count: Cell<u8> = Cell::new(0);
        let sdk_config: config::Config = config::Builder::new()
            .behavior_version_latest()
            .endpoint_url("http://127.0.0.1:9")
            .region(config::Region::new("us-east-1"))
            .credentials_provider(config::Credentials::new(
                "local", "local", None, None, "mock",
            ))
            .retry_config(config::retry::RetryConfig::disabled())
            .build();
        let client: Client = Client::from_conf(sdk_config);
        let reply: Value = handle(
            event(raw_route),
            || {
                count.set(count.get() + 1);
                DynamoRepository::new(client, "gallery".into())
            },
            || Duration::ZERO,
            |_| panic!("unexpected id issue on broken clock"),
        )
        .await;
        assert_eq!(count.get(), 1);
        check(&reply, 503, json!({}));
    }
}

#[tokio::test]
async fn write_and_parent_check() {
    let mut e: Value = event(WORK);
    e["headers"] = json!({"x-note": "日本語ヘッダ"});
    e["body"] = Value::String(
        json!({
            "author": "fake", "id": "fake", "title": "例", "source": " HTTPS://EXAMPLE.ORG ",
            "credit": "作者", "note": "解説", "code": "  x  ", "theme": "paper"
        })
        .to_string(),
    );
    let (reply, requests): (Value, Vec<(String, Value)>) = run(e, vec![json!({})], 0).await;
    check(&reply, 201, json!({"id": NEW}));
    assert_eq!(
        requests,
        vec![(
            "PutItem".into(),
            json!({"TableName": "gallery", "Item": {
                "pk": {"S": "works"}, "id": {"S": NEW}, "author": {"S": "fixture-user"},
                "payload": {"M": {
                    "title": {"S": "例"}, "source": {"S": "https://example.org/"},
                    "credit": {"S": "作者"}, "note": {"S": "解説"},
                    "code": {"S": "  x  "}, "theme": {"S": "paper"}
                }}
            }})
        )]
    );
    let (reply, requests): (Value, Vec<(String, Value)>) =
        run(event(COMMENT), vec![json!({})], 0).await;
    check(&reply, 404, json!({}));
    assert_eq!(
        requests,
        vec![(
            "GetItem".into(),
            json!({"TableName": "gallery", "Key": {"pk": {"S": "works"}, "id": {"S": PARENT}}, "ConsistentRead": true, "ProjectionExpression": "id"})
        )]
    );
    let parent: Value = json!({"Item": {"id": {"S": PARENT}}});
    for answer in [json!({}), Value::Null] {
        let (reply, ops): (Value, Vec<(String, Value)>) =
            run(event(COMMENT), vec![parent.clone(), answer.clone()], 0).await;
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0], requests[0]);
        assert_eq!(
            ops[1],
            (
                "PutItem".into(),
                json!({"TableName": "gallery", "Item": {"pk": {"S": PARENT}, "id": {"S": NEW}, "author": {"S": "fixture-user"}, "payload": {"M": {"text": {"S": "感想"}}}}})
            )
        );
        if answer.is_null() {
            check(&reply, 503, json!({}));
        } else {
            check(&reply, 201, json!({"id": NEW}));
        }
    }
}

#[tokio::test]
async fn failed_operation_is_not_reissued() {
    for route in [WORKS, COMMENTS, WORK, COMMENT] {
        let (reply, requests): (Value, Vec<(String, Value)>) =
            run(event(route), vec![Value::Null], 0).await;
        check(&reply, 503, json!({}));
        assert_eq!(requests.len(), 1);
    }
}

#[tokio::test]
async fn body_limit_and_read_after_write() {
    for (post, get) in [(WORK, WORKS), (COMMENT, COMMENTS)] {
        let (empty, _): (Value, Vec<(String, Value)>) = run(event(get), vec![json!([])], 0).await;
        check(&empty, 200, json!([]));
        let mut input: Value = event(post);
        let mut data: Value = event(input["body"].as_str().unwrap());
        data["ignored"] = json!("𠮷");
        let mut raw: String = data.to_string();
        raw.push_str(&" ".repeat(50_000 - raw.encode_utf16().count()));
        input["body"] = json!(format!("{raw} "));
        rejected(input.clone(), 400).await;
        input["body"] = json!(raw);
        let mut answers: Vec<Value> = vec![];
        if post == COMMENT {
            answers.push(json!({"Item": {"id": {"S": PARENT}}}));
        }
        answers.push(json!({}));
        let (created, ops): (Value, Vec<(String, Value)>) = run(input, answers, 0).await;
        check(&created, 201, json!({"id": NEW}));
        let item: &Value = &ops.last().unwrap().1["Item"];
        let (fresh, query): (Value, Vec<(String, Value)>) =
            run(event(get), vec![json!([item])], 0).await;
        assert_eq!(query[0].1["ExpressionAttributeValues"][":pk"], item["pk"]);
        data.as_object_mut().unwrap().remove("ignored");
        data["id"] = json!(NEW);
        check(&fresh, 200, json!([data]));
    }
}

#[tokio::test]
async fn submission_trim_rejects_before_factory_and_preserves_text() {
    for key in ["title", "credit", "note", "code", "text"] {
        let mut input: Value = event(if key == "text" { COMMENT } else { WORK });
        let mut data: Value = event(input["body"].as_str().unwrap());
        data[key] = json!("\u{feff}");
        input["body"] = json!(data.to_string());
        rejected(input, 400).await;
    }
    let mut input: Value = event(WORK);
    let mut data: Value = event(input["body"].as_str().unwrap());
    data["source"] = json!("\u{85}https://example.org/");
    input["body"] = json!(data.to_string());
    rejected(input.clone(), 400).await;
    data["source"] = json!("\u{feff} HTTPS://EXAMPLE.ORG/ \u{feff}");
    data["title"] = json!("\u{85}");
    data["code"] = json!("\u{feff} x \u{feff}");
    input["body"] = json!(data.to_string());
    let (reply, ops): (Value, Vec<(String, Value)>) = run(input, vec![json!({})], 0).await;
    check(&reply, 201, json!({"id": NEW}));
    let payload: &Value = &ops[0].1["Item"]["payload"]["M"];
    assert_eq!(payload["title"]["S"], data["title"]);
    assert_eq!(payload["code"]["S"], data["code"]);
    assert_eq!(payload["source"]["S"], "https://example.org/");
    let mut auth: Value = event(WORK);
    auth["requestContext"]["authorizer"]["jwt"]["claims"]["sub"] = json!("\u{85}");
    rejected(auth, 401).await;
}
