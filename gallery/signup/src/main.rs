//! # ギャラリー STG 登録制限 PreSignUp Lambda バイナリ（`gallery-signup`）
//!
//! AWS SAM（`template.yaml` の `Signup` 関数、`Stage=stg` 条件付き、`provided.al2023` ランタイム）向けに
//! バイナリ名 `gallery-signup`（配備時は `bootstrap` として配置）を予約するエントリーポイント。
//!
//! ## 現時点（PR A）でのフェイルセーフ動作
//!
//! PR A ではバイナリ名・依存関係（`Cargo.lock`）・テスト用イベント例（`gallery/events/pre-signup.json`）のみを固定する。
//! 後続の PR D で Cognito PreSignUp トリガーハンドラが実装される前に誤って配備・実行された場合、
//! 無条件の登録許可などが生じないよう即座に [`std::process::ExitCode::FAILURE`] で異常終了する。
//!
//! ## 後続 PR D での実装仕様（設計 003）
//!
//! - 環境変数 `ALLOWED`（CloudFormation `NoEcho` の `AllowedEmails`）をカンマ分割し、`trim`・小文字化した非空要素のみを許可リストとする（空リストなら全拒否）。
//! - イベントの `request.userAttributes.email` も同様に `trim`・小文字化し、完全一致した場合のみ、未知フィールドを含め元の JSON イベントを **無変更** で返却する（自動確認フラグ等は変更しない）。
//! - メールアドレス・イベント本文・許可リストをログに出力しない。本番環境（`prod`）では関数および Cognito トリガー自体を作成しない。

// 後続の PR D（Cognito PreSignUp Lambda ハンドラ）で使用するため、
// PR A（共通基盤）で依存関係と Cargo.lock を先行固定している。
use lambda_runtime as _;
use serde_json as _;
use tokio as _;

/// ハンドラ接続前の配備・誤許可を防ぐための予約用エントリーポイント（常に失敗終了コードを返す）。
fn main() -> std::process::ExitCode {
    std::process::ExitCode::FAILURE
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    /// PR D と共有する Cognito PreSignUp イベントフィクスチャ。
    const PRE_SIGNUP_EVENT: &str = include_str!("../../events/pre-signup.json");

    /// `gallery/events/pre-signup.json` が設計 003 の PreSignUp 契約（必須属性・自動確認無効・予約ドメイン・JSON 往復同一性）を満たすことを検証する。
    #[test]
    fn pre_signup_event_fixture_matches_contract() {
        let parsed: Value = serde_json::from_str(PRE_SIGNUP_EVENT).unwrap();
        assert!(parsed.is_object());
        assert_eq!(parsed.get("version").and_then(Value::as_str), Some("1"));
        assert_eq!(
            parsed.get("triggerSource").and_then(Value::as_str),
            Some("PreSignUp_SignUp")
        );

        let email: &str = parsed
            .pointer("/request/userAttributes/email")
            .and_then(Value::as_str)
            .unwrap();
        assert!(!email.trim().is_empty());
        assert!(
            email.ends_with(".invalid"),
            "フィクスチャには RFC 2606 予約ドメイン（.invalid）を使用し実在メールアドレスを含めない"
        );

        for flag in ["autoConfirmUser", "autoVerifyEmail", "autoVerifyPhone"] {
            let path: String = format!("/response/{flag}");
            assert_eq!(
                parsed.pointer(&path).and_then(Value::as_bool),
                Some(false),
                "{flag} は既定で false（自動確認なし）でなければならない"
            );
        }

        // PR D の「元イベントを無変更で返却」の検証基盤として、Value 再シリアライズ後も同値であることを確認する。
        let round_tripped: Value =
            serde_json::from_str(&serde_json::to_string(&parsed).unwrap()).unwrap();
        assert_eq!(round_tripped, parsed);
    }
}
