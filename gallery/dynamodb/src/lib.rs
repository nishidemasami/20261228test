//! # ギャラリー DynamoDB インフラストラクチャ層（`gallery-dynamodb`）
//!
//! [`gallery_domain::Repository`] の Amazon DynamoDB 実装を担うクレート。
//!
//! ## Lambda 実行環境におけるクライアント再利用と遅延 `Repository` 生成
//!
//! - **実行環境単位での SDK クライアント保持**: [`Client`] は内部で HTTP コネクションプール・認証プロバイダ・設定を
//!   `Arc` で共有している。AWS Lambda の Cold Start（INIT フェーズ）または初回初期化時に一度だけ生成して保持し、
//!   Hot Start 間で再利用する。
//! - **リクエスト単位の軽量複製**: `gallery-api` のディスパッチ処理では、ルート判定・JWT 認証・入力検証をすべて通過し
//!   実際に DB アクセスが必要と確定した時点（`Plan::Database`）でのみ、`Client::clone` による軽量なハンドル複製を用いて
//!   `Repository` 実装を生成する。未定義ルート（`404`）・認証失敗（`401`）・入力不備（`400`）では `Repository` を生成しない。
//!
//! ## 単一テーブル設計の概要（PR C で実装）
//!
//! | 属性名 | DynamoDB 型 | 内容 |
//! |---|---|---|
//! | `pk` | `S`（Partition Key） | 作品一覧は `"works"`、コメント一覧は親作品の ID |
//! | `id` | `S`（Sort Key） | `{13桁UNIXミリ秒}-{小文字UUIDv4}`（降順走査で新着順） |
//! | `author` | `S` | 検証済み JWT アクセストークンの `sub`（一覧 `Query` の投影対象外） |
//! | `payload` | `M`（各値 `S`） | 公開欄のみを格納するマップ（[`gallery_domain::Work`] または [`gallery_domain::Comment`]） |

// 後続の PR C（DynamoDB Repository 実装）で使用するため、
// PR A（共通基盤）で依存関係と Cargo.lock を先行固定している。
use async_trait as _;
use gallery_domain as _;

/// AWS Lambda 実行環境単位で 1 度だけ初期化して保持し、検証通過後の `Repository` 生成時に軽量複製（`Clone`）して渡す DynamoDB SDK クライアント。
pub use aws_sdk_dynamodb::Client;
