//! # ギャラリードメイン層（`gallery-domain`）
//!
//! プログラ魅のギャラリー機能における公開データ構造、保存コマンド型、および永続化境界（[`Repository`]）を定義する。
//!
//! ## アーキテクチャ上の責務と制約
//!
//! - **外部技術からの独立**: クリーンアーキテクチャおよび DDD の原則に従い、本クレートには HTTP（API Gateway / `http`）、
//!   Lambda ランタイム、および AWS SDK（DynamoDB の属性型やエラー型）を持ち込まない。
//! - **公開データと内部属性の分離**: 公開 GET API で返却する一覧行（[`Published`]）には、公開対象のデータ（[`Work`] / [`Comment`]）と
//!   発行済み ID のみを持たせ、投稿者の認証識別子（Cognito `sub`）や DynamoDB のパーティションキー（`pk`）を型レベルで除外する。
//!   これにより、公開レスポンスへ個人別の値や内部ストレージ構造が混入することを防ぐ。
//! - **既存データ復元時の互換性維持**: 新規投稿時の入力制約（文字列長、URL 正規化形式、許可テーマ等）は入力検証時に適用し、
//!   ストレージから既存行を [`Work`]・[`Comment`] へ復元する際には新規制限を遡及適用しない。過去の有効な投稿データを欠落なく表示するため、
//!   公開欄の各フィールドは素の [`String`] として保持する。
//!
//! ## レイヤー間の関係
//!
//! ```text
//! gallery-api (HTTP API ルーティング・認証・入力検証・レスポンス変換)
//!     │
//!     ▼
//! gallery-domain (本クレート: Work / Comment / Published / Publication / Repository)
//!     ▲
//!     │ 実装
//! gallery-dynamodb (Amazon DynamoDB による Repository 実装)
//! ```
//!
use async_trait::async_trait;
use url::Url;
use uuid::{Uuid, Variant};

/// 作品の公開データ欄。
///
/// DynamoDB の `payload` マップ属性から復元される公開項目、または新規投稿時の検証済み作品データを表す。
///
/// ## 新規投稿時の入力規則と既存行復元の違い
///
/// | フィールド | 新規投稿時の制約（PR C で検証） | 既存行復元時の扱い |
/// |---|---|---|
/// | `title` | `trim` 後非空、加工前 80 UTF-16 単位以内 | 制約を遡及適用せずそのまま復元 |
/// | `source` | `https://` 必須、userinfo 禁止、WHATWG 正規化後 500 ASCII 文字以内 | 保存済み URL 文字列をそのまま復元 |
/// | `credit` | `trim` 後非空、加工前 200 UTF-16 単位以内 | 制約を遡及適用せずそのまま復元 |
/// | `note` | `trim` 後非空、加工前 800 UTF-16 単位以内 | 制約を遡及適用せずそのまま復元 |
/// | `code` | `trim` 後非空、加工前 6,000 UTF-16 単位以内（空白保持・実行禁止） | インデント・改行を含めそのまま復元 |
/// | `theme` | `ink` / `paper` / `forest` のいずれか（20 UTF-16 単位以内） | 保存済み配色名をそのまま復元 |
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    /// 作品名（一覧およびカード見出しに表示されるプレーンテキスト）。
    pub title: String,
    /// 作品の出典 URL（フロントエンドで `https://` リンクとして開かれる参照先）。
    pub source: String,
    /// 作者・出典元のクレジット表記。
    pub credit: String,
    /// 投稿者による作品の解説文（HTML は解釈せずテキストとして表示する）。
    pub note: String,
    /// 鑑賞用のソースコード本文。
    ///
    /// サーバー・ブラウザの双方でコードの評価・実行は一切行わず、エスケープした上でシンタックスハイライト表示のみに用いる。
    /// 先頭・末尾や行内のインデント空白は加工せず保持する。
    pub code: String,
    /// コード表示時の配色テーマ名（新規投稿時は `"ink"`・`"paper"`・`"forest"` のいずれか）。
    pub theme: String,
}

/// 作品に対するコメントの公開データ欄。
///
/// DynamoDB の `payload` マップ属性から復元される公開項目、または新規投稿時の検証済みコメント本文を表す。
/// [`Work`] と同様、既存行の読み出し時には新規投稿時の文字数制限（加工前 800 UTF-16 単位以内）を遡及適用しない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Comment {
    /// コメント本文（HTML を許可しないプレーンテキスト。改行・空白は保持される）。
    pub text: String,
}

/// 公開一覧 API（作品一覧・コメント一覧）で返却される 1 件分の公開レコード。
///
/// DynamoDB の `ProjectionExpression = "id, payload"` で取得した項目に対応する。
/// 投稿者の内部識別子（`author` / Cognito `sub`）やパーティションキー（`pk`）を構造体フィールドから排除することで、
/// 公開 GET レスポンスへの個人情報の混入を防ぐ。
///
/// HTTP レスポンス JSON へのシリアライズ時（PR C）には、`id` と `payload` 内の各公開フィールドが同一階層にフラット化される。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Published<T> {
    /// 発行済みの項目 ID（ソートキー。新規発行時は `{13桁UNIXミリ秒}-{小文字UUIDv4}` 形式）。
    pub id: String,
    /// 公開対象のデータ本体（[`Work`] または [`Comment`]）。
    pub payload: T,
}

/// 入力検証を通過した新規保存対象のコマンドデータ。
///
/// [`Repository::save`] に渡される保存種別を表す。
/// - [`Publication::Work`]: 作品一覧パーティション（`pk = "works"`）への作品保存。
/// - [`Publication::Comment`]: 指定された親作品パーティション（`pk = work_id`）へのコメント保存。
///   コメント保存時に親作品 ID の指定が漏れることを型レベルで防止する。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Publication {
    /// 新規作品の投稿データ。
    Work(Work),
    /// 既存作品に対する新規コメントの投稿データ。
    Comment {
        /// コメント対象となる親作品の ID（事前に形式検証および [`Repository::work_exists`] による存在確認を行う）。
        work_id: String,
        /// 検証済みのコメント公開欄。
        payload: Comment,
    },
}

/// 永続化ストレージの読み書き障害を表すドメインエラー。
///
/// DynamoDB への通信失敗、タイムアウト、スロットリング、または必須属性欠落などのストレージ異常を一括して表現する。
/// インフラストラクチャ層（AWS SDK 等）の内部エラーメッセージやテーブル名を外部レスポンスへ漏洩させないため詳細情報を保持せず、
/// API 層では一律に HTTP `503 Service Unavailable`（本文 `{}`、`Cache-Control: no-store`）へ変換する。
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("gallery unavailable")]
pub struct Unavailable;

/// ギャラリーの作品・コメントを永続化・参照するリポジトリトレイト。
///
/// ## 整合性と件数・順序の契約（Issue #6）
///
/// - **強い整合性（Strongly Consistent Read）**: 「古い情報の表示は最大 1 時間まで」という一次要件を
///   キャッシュ有効期限（読取開始時刻 `R + 3540秒`）と合わせて保証するため、一覧取得（[`list_works`](Self::list_works)・
///   [`list_comments`](Self::list_comments)）および親作品の存在確認（[`work_exists`](Self::work_exists)）はすべて
///   DynamoDB 基表に対する強整合読み取り（`ConsistentRead = true`）で実行する。
/// - **並び順と取得上限**: 一覧取得はソートキー `id`（先頭がミリ秒時刻）の降順（`ScanIndexForward = false`）で最大 30 件まで返す。
/// - **投影属性の制限**: 一覧取得では `id` と `payload` のみを読み出し、`author` 等の内部属性を取得しない。
#[async_trait]
pub trait Repository: Send + Sync {
    /// 公開作品の新着一覧を取得する。
    ///
    /// ## 戻り値
    ///
    /// - `Ok(Vec<Published<Work>>)`: `pk = "works"` の項目を `id` 降順（新しい順）で最大 30 件返す（0 件時は空ベクタ）。
    /// - `Err(Unavailable)`: ストレージ読み取りに失敗した場合。
    async fn list_works(&self) -> Result<Vec<Published<Work>>, Unavailable>;

    /// 指定された作品に対する公開コメントの新着一覧を取得する。
    ///
    /// 本メソッドは親作品の存在確認（`GetItem`）を伴わず、対象パーティション（`pk = work_id`）を直接強整合 `Query` する。
    /// 親作品が未登録の場合やコメントが 0 件の場合もエラーとせず `Ok(Vec::new())`（HTTP `200 []`）を返す契約とする。
    ///
    /// ## 引数
    ///
    /// - `work_id`: 形式検証済みの親作品 ID。
    ///
    /// ## 戻り値
    ///
    /// - `Ok(Vec<Published<Comment>>)`: 対象作品のコメントを `id` 降順（新しい順）で最大 30 件返す。
    /// - `Err(Unavailable)`: ストレージ読み取りに失敗した場合。
    async fn list_comments(&self, work_id: &str) -> Result<Vec<Published<Comment>>, Unavailable>;

    /// 指定された ID の作品が存在するかを強整合読み取りで確認する。
    ///
    /// コメント投稿（`POST /api/works/{id}/comments`）において、[`save`](Self::save) を呼ぶ前に親作品の有無を判定するために使用する。
    /// `false` の場合、API 層はコメントを保存せず HTTP `404 Not Found` を返す。
    ///
    /// ## 引数
    ///
    /// - `work_id`: 形式検証済みの親作品 ID（`pk = "works", id = work_id` を検索）。
    ///
    /// ## 戻り値
    ///
    /// - `Ok(true)`: 対象作品が存在する場合。
    /// - `Ok(false)`: 対象作品が存在しない場合。
    /// - `Err(Unavailable)`: ストレージ読み取りに失敗した場合。
    async fn work_exists(&self, work_id: &str) -> Result<bool, Unavailable>;

    /// 検証済みの作品またはコメントをストレージへ保存する。
    ///
    /// ## 引数
    ///
    /// - `id`: API 層が時計と UUID v4 生成器から発行した新しい項目 ID（ソートキー）。
    /// - `author`: 検証済み JWT アクセストークンから抽出した投稿者の `sub`（内部属性として保存し、公開一覧には含めない）。
    /// - `publication`: 保存対象のデータ（[`Publication::Work`] なら `pk = "works"`、[`Publication::Comment`] なら `pk = work_id`）。
    ///
    /// ## 戻り値
    ///
    /// - `Ok(())`: 保存に成功した場合（API 層は HTTP `201 Created` と `{"id": id}` を返す）。
    /// - `Err(Unavailable)`: ストレージ書き込みに失敗した場合。
    async fn save(
        &self,
        id: &str,
        author: &str,
        publication: Publication,
    ) -> Result<(), Unavailable>;
}

/// 作品とコメントの共通 ID。UUID の寛容なパース結果だけでは受理しない。
pub fn valid_id(id: &str) -> bool {
    let Some((ms, tail)) = id.split_once('-') else {
        return false;
    };
    ms.len() == 13
        && ms.bytes().all(|c| c.is_ascii_digit())
        && Uuid::parse_str(tail).is_ok_and(|u| {
            u.get_version_num() == 4 && u.get_variant() == Variant::RFC4122 && u.to_string() == tail
        })
}

pub fn issue_id(ms: u64) -> Option<String> {
    (ms < 10_000_000_000_000).then(|| format!("{ms:013}-{}", Uuid::new_v4()))
}

/// ECMAScript String.prototype.trim の WhiteSpace と LineTerminator。
/// Rust の str::trim と異なり U+0085 を残し、U+FEFF を取り除く。
fn trim_submission(value: &str) -> &str {
    value.trim_matches(|c| {
        matches!(c,
            '\u{0009}'..='\u{000d}' | ' ' | '\u{00a0}' | '\u{1680}' |
            '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' |
            '\u{205f}' | '\u{3000}' | '\u{feff}'
        )
    })
}

fn field(value: &str, max: usize) -> bool {
    !trim_submission(value).is_empty() && value.encode_utf16().count() <= max
}

fn source(input: &str) -> Option<String> {
    let input = trim_submission(input);
    if !input.get(..8)?.eq_ignore_ascii_case("https://") {
        return None;
    }
    // パーサーが空の userinfo を消す前に authority を確認する。
    let authority = input[8..].split(['/', '?', '#', '\\']).next()?;
    if authority.is_empty() || authority.contains('@') {
        return None;
    }
    let url = Url::parse(input).ok()?;
    (url.has_host()
        && url.username().is_empty()
        && url.password().is_none()
        && url.as_str().is_ascii()
        && url.as_str().len() <= 500)
        .then(|| url.into())
}

impl Work {
    pub fn validated(mut self) -> Option<Self> {
        self.source = source(&self.source)?;
        (field(&self.title, 80)
            && field(&self.credit, 200)
            && field(&self.note, 800)
            && field(&self.code, 6000)
            && matches!(self.theme.as_str(), "ink" | "paper" | "forest"))
        .then_some(self)
    }
}
impl Comment {
    pub fn validated(self) -> Option<Self> {
        field(&self.text, 800).then_some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ecmascript_trim_boundaries() {
        let spaces = "\t\n\u{b}\u{c}\r \u{a0}\u{1680}\u{2000}\u{2001}\u{2002}\u{2003}\u{2004}\u{2005}\u{2006}\u{2007}\u{2008}\u{2009}\u{200a}\u{2028}\u{2029}\u{202f}\u{205f}\u{3000}\u{feff}";
        for c in spaces.chars() {
            assert!(!field(&c.to_string(), 1));
            assert_eq!(trim_submission(&format!("{c}a{c}b{c}")), format!("a{c}b"));
            assert_eq!(
                source(&format!("{c}HTTPS://EXAMPLE.ORG/{c}")).as_deref(),
                Some("https://example.org/")
            );
        }
        for c in [
            '\u{8}', '\u{e}', '\u{85}', '\u{180e}', '\u{1fff}', '\u{200b}', '\u{2027}', '\u{202a}',
            '\u{2060}', '\u{fefe}', '\u{ff00}',
        ] {
            assert!(field(&c.to_string(), 1));
        }
        assert!(source("\u{85}https://example.org/").is_none());
        assert_eq!(
            source("https://example.org/\u{85}").as_deref(),
            Some("https://example.org/%C2%85")
        );
        assert!(!field("\u{feff}a", 1));
    }

    #[test]
    fn normalized_length() {
        assert_eq!(
            source(" HTTPS://EXAMPLE.ORG ").as_deref(),
            Some("https://example.org/")
        );
        for suffix in [479, 480, 481] {
            assert_eq!(
                source(&format!("https://example.org/{}", "a".repeat(suffix))).is_some(),
                suffix <= 480
            );
        }
        for invalid in [
            "https:example.org",
            "https://@example.org",
            "https://a@example.org",
            "http://example.org",
            "https:///",
            "https:///example.org",
            &format!("https://example.org/{}", "和".repeat(480)),
        ] {
            assert!(source(invalid).is_none())
        }
    }
    #[test]
    fn utf16_limits() {
        for max in [80, 200, 800, 6000] {
            let mixed = format!("漢😀𠮷{}", "a".repeat(max - 5));
            assert!(field(&mixed, max));
            assert!(!field(&(mixed + "a"), max));
            assert!(field(&"𠮷".repeat(max / 2), max));
            assert!(!field(&"𠮷".repeat(max / 2 + 1), max));
        }
        assert!(valid_id(&issue_id(1798700400000).unwrap()));
    }
}
