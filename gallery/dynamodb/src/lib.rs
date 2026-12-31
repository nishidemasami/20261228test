//! # ギャラリー DynamoDB インフラストラクチャ層（`gallery-dynamodb`）
//!
//! [`gallery_domain::Repository`] の Amazon DynamoDB 基表実装（[`DynamoRepository`]）を担うクレート。
//!
//! ## Lambda 実行環境におけるクライアント再利用と遅延 `Repository` 生成
//!
//! - **実行環境単位での SDK クライアント保持**: [`Client`] は内部で HTTP コネクションプール・認証プロバイダ・設定を
//!   `Arc` で共有している。AWS Lambda の INIT フェーズで一度だけ生成して保持し、Hot Start 間で再利用する。
//! - **リクエスト単位の軽量生成**: `gallery-api` では、ルート判定・JWT 認証・入力検証をすべて通過し実際に DB アクセスが必要と確定した
//!   時点（`Plan::Database`）でのみ、[`Client::clone`] とテーブル名を用いて [`DynamoRepository::new`] を 1 回だけ呼び出す。
//!   未定義ルート（`404`）・認証失敗（`401`）・入力不備（`400`）では生成も通信も発生しない。
//!
//! ## 単一テーブル設計と強整合読み取り契約（設計 003 / Issue #6）
//!
//! | 属性名 | DynamoDB 型 | 内容 |
//! |---|---|---|
//! | `pk` | `S`（Partition Key） | 作品一覧は `"works"`、コメント一覧は親作品の ID |
//! | `id` | `S`（Sort Key） | `{13桁UNIXミリ秒}-{小文字UUIDv4}`（`ScanIndexForward = false` で新着順最大 30 件） |
//! | `author` | `S` | 検証済み JWT アクセストークンの `sub`（一覧 `Query` の `ProjectionExpression` 対象外） |
//! | `payload` | `M`（各値 `S`） | 公開欄のみを格納するマップ（[`Work`] または [`Comment`]） |
//!
//! 一覧 `Query` および親作品確認 `GetItem` はすべて基表への強整合読み取り（`ConsistentRead = true`）を行い、
//! 既存行の復元時には新規投稿用の文字数・URL・テーマ制限を遡及適用しない。

use std::collections::HashMap;

use async_trait::async_trait;
use aws_sdk_dynamodb::operation::get_item::GetItemOutput;
use aws_sdk_dynamodb::operation::query::QueryOutput;
use aws_sdk_dynamodb::types::AttributeValue as Attr;
pub use aws_sdk_dynamodb::{Client, config};
use gallery_domain::{Comment, Publication, Published, Repository, Unavailable, Work};

/// DynamoDB 1 項目またはマップ属性を表す属性マップ型。
type Item = HashMap<String, Attr>;

/// Amazon DynamoDB 単一テーブルに対する [`Repository`] 実装。
///
/// 読み取り時は `ProjectionExpression = "id, payload"` によって内部属性（`author` 等）を取得段階から除外し、
/// かつ公開構造体で要求されるキーのみを取り出すことで非公開フィールドの混入を防止する。
pub struct DynamoRepository {
    /// 実行環境内で共有される DynamoDB SDK クライアント。
    client: Client,
    /// ギャラリー基表の物理テーブル名（環境変数 `TABLE`）。
    table: String,
}

/// 属性マップから指定キーの文字列属性（`S`）を取得する。欠落または型不一致は [`Unavailable`] とする。
fn string(item: &Item, key: &str) -> Result<String, Unavailable> {
    item.get(key)
        .and_then(|v: &Attr| v.as_s().ok())
        .cloned()
        .ok_or(Unavailable)
}

impl DynamoRepository {
    /// 共有済みの DynamoDB [`Client`] と対象テーブル名から [`DynamoRepository`] を構築する。
    ///
    /// 本コンストラクタ自体はネットワーク I/O を行わず、[`Repository`] の各メソッド呼び出し時に初めて通信する。
    pub fn new(client: Client, table: String) -> Self {
        Self { client, table }
    }

    /// 指定パーティションキー `pk` に対して強整合・降順・最大 30 件の `Query` を実行し、公開行へ変換する。
    async fn list<T>(
        &self,
        pk: &str,
        decode: impl Fn(&Item) -> Result<T, Unavailable>,
    ) -> Result<Vec<Published<T>>, Unavailable> {
        let result: QueryOutput = self
            .client
            .query()
            .table_name(&self.table)
            .key_condition_expression("pk = :pk")
            .expression_attribute_values(":pk", Attr::S(pk.into()))
            .projection_expression("id, payload")
            .consistent_read(true)
            .scan_index_forward(false)
            .limit(30)
            .send()
            .await
            .map_err(|_| Unavailable)?;
        result
            .items()
            .iter()
            .map(|row: &Item| {
                let payload: &Item = row
                    .get("payload")
                    .and_then(|v: &Attr| v.as_m().ok())
                    .ok_or(Unavailable)?;
                Ok(Published {
                    id: string(row, "id")?,
                    payload: decode(payload)?,
                })
            })
            .collect()
    }
}

#[async_trait]
impl Repository for DynamoRepository {
    async fn list_works(&self) -> Result<Vec<Published<Work>>, Unavailable> {
        self.list("works", |p: &Item| {
            Ok(Work {
                title: string(p, "title")?,
                source: string(p, "source")?,
                credit: string(p, "credit")?,
                note: string(p, "note")?,
                code: string(p, "code")?,
                theme: string(p, "theme")?,
            })
        })
        .await
    }

    async fn list_comments(&self, work_id: &str) -> Result<Vec<Published<Comment>>, Unavailable> {
        self.list(work_id, |p: &Item| {
            Ok(Comment {
                text: string(p, "text")?,
            })
        })
        .await
    }

    async fn work_exists(&self, work_id: &str) -> Result<bool, Unavailable> {
        let response: GetItemOutput = self
            .client
            .get_item()
            .table_name(&self.table)
            .key("pk", Attr::S("works".into()))
            .key("id", Attr::S(work_id.into()))
            .projection_expression("id")
            .consistent_read(true)
            .send()
            .await
            .map_err(|_| Unavailable)?;
        Ok(response.item.is_some())
    }

    async fn save(
        &self,
        id: &str,
        author: &str,
        publication: Publication,
    ) -> Result<(), Unavailable> {
        let (pk, payload): (String, Item) = match publication {
            Publication::Work(w) => (
                "works".into(),
                Item::from([
                    ("title".into(), Attr::S(w.title)),
                    ("source".into(), Attr::S(w.source)),
                    ("credit".into(), Attr::S(w.credit)),
                    ("note".into(), Attr::S(w.note)),
                    ("code".into(), Attr::S(w.code)),
                    ("theme".into(), Attr::S(w.theme)),
                ]),
            ),
            Publication::Comment { work_id, payload } => (
                work_id,
                Item::from([("text".into(), Attr::S(payload.text))]),
            ),
        };
        self.client
            .put_item()
            .table_name(&self.table)
            .item("pk", Attr::S(pk))
            .item("id", Attr::S(id.into()))
            .item("author", Attr::S(author.into()))
            .item("payload", Attr::M(payload))
            .send()
            .await
            .map_err(|_| Unavailable)?;
        Ok(())
    }
}
