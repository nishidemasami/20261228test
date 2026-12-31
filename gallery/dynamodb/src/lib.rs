//! ギャラリー基表へのアクセス。読み取り時には新規投稿の制約を適用しない。
use async_trait::async_trait;
use aws_sdk_dynamodb::types::AttributeValue as Attr;
pub use aws_sdk_dynamodb::{Client, config};
use gallery_domain::{Comment, Publication, Published, Repository, Unavailable, Work};
use std::collections::HashMap;
type Item = HashMap<String, Attr>;

pub struct DynamoRepository {
    client: Client,
    table: String,
}

fn string(item: &Item, key: &str) -> Result<String, Unavailable> {
    item.get(key)
        .and_then(|v| v.as_s().ok())
        .cloned()
        .ok_or(Unavailable)
}

impl DynamoRepository {
    pub fn new(client: Client, table: String) -> Self {
        Self { client, table }
    }

    async fn list<T>(
        &self,
        pk: &str,
        decode: impl Fn(&Item) -> Result<T, Unavailable>,
    ) -> Result<Vec<Published<T>>, Unavailable> {
        let result = self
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
            .map(|row| {
                let payload = row
                    .get("payload")
                    .and_then(|v| v.as_m().ok())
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
        self.list("works", |p| {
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
        self.list(work_id, |p| {
            Ok(Comment {
                text: string(p, "text")?,
            })
        })
        .await
    }
    async fn work_exists(&self, work_id: &str) -> Result<bool, Unavailable> {
        let response = self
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
        let (pk, payload) = match publication {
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
