//! # ギャラリー HTTP API Lambda バイナリ（`gallery-api`）
//!
//! AWS SAM（`template.yaml` の `Service` 関数、`provided.al2023` ランタイム）で動作するギャラリー 4 経路のエントリーポイント
//! （配備時は `bootstrap` として配置）。
//!
//! ## 実行ライフサイクル（設計 003 / PR C）
//!
//! 1. **INIT フェーズ**: 必須環境変数 `TABLE` を取得（未設定時は即座に失敗終了）し、AWS SDK 設定と [`gallery_dynamodb::Client`] を
//!    実行環境ごとに 1 度だけ初期化する。初期化時点では [`DynamoRepository`] を生成しない。
//! 2. **INVOKE フェーズ**: シングルスレッド Tokio ランタイム上で各イベントを [`gallery_api::handle`] に渡す。
//!    ルート判定・JWT クレーム認可・入力検証を通過したリクエストでのみ `Client::clone` から `DynamoRepository` を 1 回生成して実行する。

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use aws_config::SdkConfig;
use gallery_dynamodb::{Client, DynamoRepository};
use lambda_runtime::{Error, LambdaEvent, service_fn};
use serde_json::Value;

/// 環境変数と DynamoDB SDK クライアントを初期化し、Lambda ランタイムを起動する。
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let table: String = std::env::var("TABLE")?;
    let config: SdkConfig = aws_config::load_defaults(aws_config::BehaviorVersion::latest()).await;
    let client: Client = Client::new(&config);
    lambda_runtime::run(service_fn(|event: LambdaEvent<Value>| {
        let factory =
            || -> DynamoRepository { DynamoRepository::new(client.clone(), table.clone()) };
        let clock = || -> Duration {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
        };
        async move {
            let reply: Value =
                gallery_api::handle(event.payload, factory, clock, gallery_domain::issue_id).await;
            Ok::<Value, Error>(reply)
        }
    }))
    .await
}
