//! Lambda と同じ入口から、ループバック限定の DynamoDB 代替まで通す。
use gallery_api::handle;
use gallery_dynamodb::{Client, DynamoRepository, config};
use serde_json::{Value, json};
use std::{
    cell::Cell,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    time::Duration,
};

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
        assert_eq!(response["headers"]["Cache-Control"], "no-store")
    }
}

async fn rejected(input: Value, status: u16) {
    let reply = handle::<DynamoRepository>(
        input,
        || panic!("unexpected factory"),
        || panic!(),
        |_| panic!(),
    )
    .await;
    check(&reply, status, json!({}))
}

#[tokio::test]
async fn rejected_before_factory() {
    for route in [COMMENT, WORK] {
        for claims in [
            Value::Null,
            json!({"token_use":"id","sub":"user"}),
            json!({"token_use":"access","sub":" "}),
            json!({"token_use":"access","sub":123}),
        ] {
            let mut e = event(route);
            e["requestContext"]["authorizer"]["jwt"]["claims"] = claims;
            e["headers"] = json!({"authorization":"Bearer mock"});
            e["body"] = json!("{\"sub\":\"fake\"}");
            e["pathParameters"] = json!({});
            rejected(e, 401).await;
        }
        for body in [
            Value::Null,
            json!("[]"),
            json!("bad"),
            json!("{}"),
            json!(" ".repeat(50001)),
        ] {
            let mut e = event(route);
            e["body"] = body;
            rejected(e, 400).await;
        }
        let mut e = event(route);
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
            let mut e = event(route);
            e["pathParameters"]["id"] = json!(id);
            rejected(e, 400).await;
        }
        let mut e = event(route);
        e["pathParameters"] = json!({});
        rejected(e, 400).await;
    }
    for method in [json!("PUT"), Value::Null, json!("POST")] {
        let mut e = event(WORKS);
        e["requestContext"]["http"]["method"] = method;
        rejected(e, 404).await;
    }
    let mut e = event(WORKS);
    e["routeKey"] = json!("GET /unknown");
    rejected(e.clone(), 404).await;
    e["requestContext"]["routeKey"] = e["routeKey"].clone();
    rejected(e, 404).await;
    for key in ["title", "source", "credit", "code", "note", "theme", "text"] {
        for invalid in [json!(42), json!(" "), json!("𠮷".repeat(3001))] {
            let mut e = event(if key == "text" { COMMENT } else { WORK });
            let mut data = event(e["body"].as_str().unwrap());
            data[key] = invalid;
            e["body"] = json!(data.to_string());
            rejected(e, 400).await;
        }
    }
}

// 予定した応答ごとに SDK の実際の操作名と JSON を記録。認証ヘッダは保存しない。
async fn run(input: Value, answers: Vec<Value>, elapsed: i64) -> (Value, Vec<(String, Value)>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = config::Builder::new()
        .behavior_version_latest()
        .endpoint_url(format!("http://{}", listener.local_addr().unwrap()))
        .region(config::Region::new("us-east-1"))
        .credentials_provider(config::Credentials::new(
            "local", "local", None, None, "mock",
        ))
        .retry_config(config::retry::RetryConfig::disabled())
        .build();
    let client = Client::from_conf(config);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        for answer in answers {
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut size = 0;
            let mut op = String::new();
            for line in reader.by_ref().lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                if let Some((key, v)) = line.split_once(':') {
                    if key.eq_ignore_ascii_case("content-length") {
                        size = v.trim().parse().unwrap()
                    }
                    if key.eq_ignore_ascii_case("x-amz-target") {
                        op = v.rsplit('.').next().unwrap().into()
                    }
                }
            }
            let mut bytes = vec![0; size];
            reader.read_exact(&mut bytes).unwrap();
            let request: Value = serde_json::from_slice(&bytes).unwrap();
            let answer = if let Some(mut items) = answer.as_array().cloned() {
                if request["ScanIndexForward"] == false {
                    items.reverse()
                }
                items.truncate(request["Limit"].as_u64().unwrap() as usize);
                json!({"Items":items})
            } else {
                answer
            };
            tx.send((op, request)).unwrap();
            let status = if answer.is_null() {
                "500 Internal Server Error"
            } else {
                "200 OK"
            };
            let body = answer.to_string();
            write!(stream,"HTTP/1.1 {status}\r\nContent-Type: application/x-amz-json-1.0\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",body.len()).unwrap();
        }
    });
    let count = Cell::new(0);
    let time = Cell::new(1000999);
    let reply = handle(
        input,
        || {
            count.set(count.get() + 1);
            DynamoRepository::new(client, "gallery".into())
        },
        || Duration::from_millis(time.replace((1000999 + elapsed) as u64)),
        |_| Some(NEW.into()),
    )
    .await;
    assert_eq!(count.get(), 1);
    (reply, rx.try_iter().collect())
}

#[tokio::test]
async fn public_query_and_deadline() {
    for (route, pk) in [(WORKS, "works"), (COMMENTS, PARENT)] {
        let mut items = vec![];
        let mut expected = vec![];
        for i in 0..31 {
            let id = format!("{i:013}-12345678-abcd-4000-8000-0123456789ab");
            let mut published = if route == WORKS {
                json!({
                    "title": "作品", "source": format!("https://example.org/{}", "a".repeat(501)),
                    "credit": "作者", "note": "解説", "theme": "legacy", "code": "  x  "
                })
            } else {
                json!({"text":"旧コメント"})
            };
            let mut payload = json!({"author":{"S":"private"},"extra":{"S":"private"}});
            for (k, v) in published.as_object().unwrap() {
                payload[k] = json!({"S":v})
            }
            items.push(json!({"pk":{"S":pk},"author":{"S":"private"},"id":{"S":id},"payload":{"M":payload}}));
            published["id"] = json!(id);
            expected.push(published);
        }
        let mut input = event(route);
        input["requestContext"]["authorizer"] = json!({"jwt":{"claims":{"sub":"ignored"}}});
        let (reply, requests) = run(input, vec![Value::Array(items)], 1002).await;
        expected.reverse();
        expected.truncate(30);
        check(&reply, 200, Value::Array(expected));
        assert_eq!(
            requests,
            vec![(
                "Query".into(),
                json!({
                    "TableName": "gallery", "KeyConditionExpression": "pk = :pk",
                    "ExpressionAttributeValues": {":pk":{"S":pk}},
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
        for elapsed in [-1, 3538002, 3599000, 3600000, 3601000] {
            let (reply, requests) = run(event(route), vec![json!([])], elapsed).await;
            check(&reply, 503, json!({}));
            assert_eq!(requests.len(), 1);
        }
        let (reply, requests) = run(event(route), vec![json!([])], 3538001).await;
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
async fn write_and_parent_check() {
    let mut e = event(WORK);
    e["body"] = Value::String(
        json!({
            "author": "fake", "id": "fake", "title": "例", "source": " HTTPS://EXAMPLE.ORG ",
            "credit": "作者", "note": "解説", "code": "  x  ", "theme": "paper"
        })
        .to_string(),
    );
    let (reply, requests) = run(e, vec![json!({})], 0).await;
    check(&reply, 201, json!({"id":NEW}));
    assert_eq!(
        requests,
        vec![(
            "PutItem".into(),
            json!({"TableName":"gallery","Item":{
                "pk":{"S":"works"}, "id":{"S":NEW}, "author":{"S":"fixture-user"},
                "payload":{"M":{
                    "title":{"S":"例"}, "source":{"S":"https://example.org/"},
                    "credit":{"S":"作者"}, "note":{"S":"解説"},
                    "code":{"S":"  x  "}, "theme":{"S":"paper"}
                }}
            }})
        )]
    );
    let (reply, requests) = run(event(COMMENT), vec![json!({})], 0).await;
    check(&reply, 404, json!({}));
    assert_eq!(
        requests,
        vec![(
            "GetItem".into(),
            json!({"TableName":"gallery","Key":{"pk":{"S":"works"},"id":{"S":PARENT}},"ConsistentRead":true,"ProjectionExpression":"id"})
        )]
    );
    let parent = json!({"Item":{"id":{"S":PARENT}}});
    for answer in [json!({}), Value::Null] {
        let (reply, ops) = run(event(COMMENT), vec![parent.clone(), answer.clone()], 0).await;
        assert_eq!(ops.len(), 2);
        assert_eq!(ops[0], requests[0]);
        assert_eq!(
            ops[1],
            (
                "PutItem".into(),
                json!({"TableName":"gallery","Item":{"pk":{"S":PARENT},"id":{"S":NEW},"author":{"S":"fixture-user"},"payload":{"M":{"text":{"S":"感想"}}}}})
            )
        );
        if answer.is_null() {
            check(&reply, 503, json!({}))
        } else {
            check(&reply, 201, json!({"id":NEW}))
        }
    }
}

#[tokio::test]
async fn failed_operation_is_not_reissued() {
    for route in [WORKS, COMMENTS, WORK, COMMENT] {
        let (reply, requests) = run(event(route), vec![Value::Null], 0).await;
        check(&reply, 503, json!({}));
        assert_eq!(requests.len(), 1)
    }
}

#[tokio::test]
async fn body_limit_and_read_after_write() {
    for (post, get) in [(WORK, WORKS), (COMMENT, COMMENTS)] {
        let (empty, _) = run(event(get), vec![json!([])], 0).await;
        check(&empty, 200, json!([]));
        let mut input = event(post);
        let mut data = event(input["body"].as_str().unwrap());
        data["ignored"] = json!("𠮷");
        let mut raw = data.to_string();
        raw.push_str(&" ".repeat(50000 - raw.encode_utf16().count()));
        input["body"] = json!(format!("{raw} "));
        rejected(input.clone(), 400).await;
        input["body"] = json!(raw);
        let mut answers = vec![];
        if post == COMMENT {
            answers.push(json!({"Item":{"id":{"S":PARENT}}}))
        }
        answers.push(json!({}));
        let (created, ops) = run(input, answers, 0).await;
        check(&created, 201, json!({"id":NEW}));
        let item = &ops.last().unwrap().1["Item"];
        let (fresh, query) = run(event(get), vec![json!([item])], 0).await;
        assert_eq!(query[0].1["ExpressionAttributeValues"][":pk"], item["pk"]);
        data.as_object_mut().unwrap().remove("ignored");
        data["id"] = json!(NEW);
        check(&fresh, 200, json!([data]));
    }
}

#[tokio::test]
async fn submission_trim_rejects_before_factory_and_preserves_text() {
    for key in ["title", "credit", "note", "code", "text"] {
        let mut input = event(if key == "text" { COMMENT } else { WORK });
        let mut data = event(input["body"].as_str().unwrap());
        data[key] = json!("\u{feff}");
        input["body"] = json!(data.to_string());
        rejected(input, 400).await;
    }
    let mut input = event(WORK);
    let mut data = event(input["body"].as_str().unwrap());
    data["source"] = json!("\u{85}https://example.org/");
    input["body"] = json!(data.to_string());
    rejected(input.clone(), 400).await;
    data["source"] = json!("\u{feff} HTTPS://EXAMPLE.ORG/ \u{feff}");
    data["title"] = json!("\u{85}");
    data["code"] = json!("\u{feff} x \u{feff}");
    input["body"] = json!(data.to_string());
    let (reply, ops) = run(input, vec![json!({})], 0).await;
    check(&reply, 201, json!({"id":NEW}));
    let payload = &ops[0].1["Item"]["payload"]["M"];
    assert_eq!(payload["title"]["S"], data["title"]);
    assert_eq!(payload["code"]["S"], data["code"]);
    assert_eq!(payload["source"]["S"], "https://example.org/");
    let mut auth = event(WORK);
    auth["requestContext"]["authorizer"]["jwt"]["claims"]["sub"] = json!("\u{85}");
    rejected(auth, 401).await;
}
