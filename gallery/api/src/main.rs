//! # ギャラリー HTTP API Lambda バイナリ（`gallery-api`）
//!
//! AWS SAM（`template.yaml` の `Service` 関数、`provided.al2023` ランタイム）向けに
//! バイナリ名 `gallery-api`（配備時は `bootstrap` として配置）を予約するエントリーポイント。
//!
//! ## 現時点（PR A）でのフェイルセーフ動作
//!
//! PR A はパッケージ構成・依存関係（`Cargo.lock`）・共通トレイト・[`gallery_api::dispatch`] の固定のみを担当する。
//! 後続の PR C で実際の Lambda ハンドラが接続される前に誤って配備・起動された場合、正常起動と誤認されないよう
//! 即座に [`std::process::ExitCode::FAILURE`] を返して異常終了する。
//!
//! ## 後続 PR C での接続予定
//!
//! 1. 実行環境（INIT フェーズ）ごとに AWS SDK 設定（`aws_config`）、[`gallery_dynamodb::Client`]、およびテーブル名環境変数 `TABLE` を一度だけ初期化する。
//! 2. 各イベントを [`gallery_api::dispatch`] に渡し、ルート判定・JWT 認証・入力検証を通過した後にのみ `Repository` を生成して応答を構築する。

// 後続の PR C（Lambda エントリーポイント・JSON 入出力・DynamoDB 接続）で使用するため、
// PR A（共通基盤）で依存関係と Cargo.lock を先行固定している。
use aws_config as _;
use gallery_api as _;
use gallery_domain as _;
use gallery_dynamodb as _;
use lambda_runtime as _;
use serde as _;
use serde_json as _;
use tokio as _;

/// ハンドラ接続前の配備事故を防ぐための予約用エントリーポイント（常に失敗終了コードを返す）。
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}
