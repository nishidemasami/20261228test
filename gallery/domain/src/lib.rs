//! ギャラリーの公開データと永続化契約。HTTP と AWS の型は持ち込まない。
use async_trait::async_trait;

/// 作品の公開欄。既存行の復元時には新規投稿の制約を適用しない。
#[derive(Clone, PartialEq, Eq)]
pub struct Work {
    /// 作品名
    pub title: String,
    /// 出典 URL
    pub source: String,
    /// クレジット
    pub credit: String,
    /// 解説
    pub note: String,
    /// 表示専用のコード
    pub code: String,
    /// 配色名
    pub theme: String,
}

/// コメントの公開欄。
#[derive(Clone, PartialEq, Eq)]
pub struct Comment {
    /// 本文
    pub text: String,
}

/// 一覧の一行。投稿者やパーティションキーは含めない。
pub struct Published<T> {
    /// 発行済み ID
    pub id: String,
    /// 公開欄
    pub payload: T,
}

/// 検証済みの保存内容。コメントには親作品を必ず指定する。
pub enum Publication {
    /// 作品
    Work(Work),
    /// コメント
    Comment {
        /// 親作品 ID
        work_id: String,
        /// 公開欄
        payload: Comment,
    },
}

/// ストレージ障害。外部に SDK の詳細を渡さない。
#[derive(Debug, thiserror::Error)]
#[error("gallery unavailable")]
pub struct Unavailable;

/// 一覧は基表の強整合読み取り、ID 降順で最大30件。
#[async_trait]
pub trait Repository: Send + Sync {
    /// 公開作品一覧
    async fn list_works(&self) -> Result<Vec<Published<Work>>, Unavailable>;
    /// 親確認を伴わない公開コメント一覧
    async fn list_comments(&self, work_id: &str) -> Result<Vec<Published<Comment>>, Unavailable>;
    /// 親作品の強整合読み取り
    async fn work_exists(&self, work_id: &str) -> Result<bool, Unavailable>;
    /// 発行済み ID と認証済み sub を指定して保存
    async fn save(
        &self,
        id: &str,
        author: &str,
        publication: Publication,
    ) -> Result<(), Unavailable>;
}
