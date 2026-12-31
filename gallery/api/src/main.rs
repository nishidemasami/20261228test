//! Lambda の実行環境内で SDK クライアントを共有する。
use gallery_dynamodb::{Client, DynamoRepository};
use lambda_runtime::{Error, LambdaEvent, service_fn};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let table = std::env::var("TABLE")?;
    let config = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;
    let client = Client::new(&config);
    lambda_runtime::run(service_fn(|event: LambdaEvent<Value>| {
        let factory = || DynamoRepository::new(client.clone(), table.clone());
        async move {
            Ok::<_, Error>(
                gallery_api::handle(
                    event.payload,
                    factory,
                    || {
                        SystemTime::now()
                            .duration_since(UNIX_EPOCH)
                            .unwrap_or_default()
                    },
                    gallery_domain::issue_id,
                )
                .await,
            )
        }
    }))
    .await
}
