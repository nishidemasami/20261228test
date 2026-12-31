//! # ギャラリー STG 登録制限 PreSignUp Lambda（`gallery-signup`）
//!
//! AWS SAM（`template.yaml` の `Signup` 関数、`Stage=stg` 条件付き、`provided.al2023` ランタイム）で動作する
//! Amazon Cognito User Pool の PreSignUp トリガー専用エントリーポイント（配備時は `bootstrap` として配置）。
//!
//! ## 認可・正規化仕様（設計 003 / PR D）
//!
//! - **STG 限定配備**: 本関数および Cognito `PreSignUp` トリガー・呼び出し権限（`InvokeSignup`）は `Stage=stg` のみ作成し、
//!   本番環境（`Stage=prod`）では一切作成しない。
//! - **許可リストの解釈**: 環境変数 `ALLOWED`（CloudFormation `NoEcho` の `AllowedEmails`）をカンマ（`,`）で分割し、
//!   旧 Node.js 実装（ECMAScript `String.prototype.trim`）互換の前後空白（BOM `U+FEFF` を含む）除去と小文字化を行った
//!   非空要素のみを保持する。`ALLOWED` が未設定・非 UTF-8・空文字・空白とカンマのみの場合は空リストとなり全件を拒否する。
//! - **メール比較と無変更返却**: 入力イベントの `/request/userAttributes/email` 文字列も同様に前後空白除去・小文字化して比較する。
//!   完全一致した場合のみ、元の表記・未知フィールド・自動確認フラグ（`autoConfirmUser: false` 等）を一切書き換えずに
//!   入力 JSON ペイロードをそのまま返却する（自動確認・自動検証は行わない）。
//! - **秘密・個人情報の保護**: 不一致・属性欠落・型違い時は設定値や入力値を含まない固定エラー `"Sign-up denied"` を返し、
//!   標準出力・標準エラー出力へのログ記録も行わない。

use lambda_runtime::{Error, LambdaEvent, service_fn};
use serde_json::Value;

/// 旧 Node.js 実装（ECMAScript `String.prototype.trim`）互換の前後空白文字（BOM `U+FEFF` を含む）を除去する。
fn trim_ecmascript(value: &str) -> &str {
    value.trim_matches(|c: char| {
        matches!(
            c,
            '\u{0009}'..='\u{000d}'
                | ' '
                | '\u{00a0}'
                | '\u{1680}'
                | '\u{2000}'..='\u{200a}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202f}'
                | '\u{205f}'
                | '\u{3000}'
                | '\u{feff}'
        )
    })
}

/// カンマ区切りの設定文字列から空要素を除き、比較用に正規化（前後空白除去・小文字化）したメールアドレス一覧を生成する。
fn allowed_emails(config: &str) -> Vec<String> {
    config
        .split(',')
        .map(trim_ecmascript)
        .filter(|s: &&str| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Cognito PreSignUp イベントを検証し、許可リストと完全一致した場合のみ元の JSON ペイロードを無変更で返す。
///
/// 比較のための正規化結果は入力イベントへ書き戻さず、未知の属性や `response` フラグもそのまま保持する。
/// Cognito に返す拒否理由にはイベントや設定の内容を一切含めない。
async fn pre_signup(event: LambdaEvent<Value>, allowed: &[String]) -> Result<Value, &'static str> {
    const DENIED: &str = "Sign-up denied";
    let email: String = event
        .payload
        .pointer("/request/userAttributes/email")
        .and_then(Value::as_str)
        .map(trim_ecmascript)
        .filter(|s: &&str| !s.is_empty())
        .ok_or(DENIED)?
        .to_lowercase();
    if allowed.contains(&email) {
        Ok(event.payload)
    } else {
        Err(DENIED)
    }
}

/// 環境変数 `ALLOWED` を読み込み、PreSignUp ハンドラをシングルスレッド Tokio ランタイム上で起動する。
///
/// 設定の欠落や読み取り失敗（非 UTF-8 を含む）は空リストとして扱い、全件を拒否（fail-closed）する。
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let raw_allowed: String = std::env::var("ALLOWED").unwrap_or_default();
    let allowed: Vec<String> = allowed_emails(&raw_allowed);
    lambda_runtime::run(service_fn(|event: LambdaEvent<Value>| {
        pre_signup(event, &allowed)
    }))
    .await
}

#[cfg(test)]
mod tests {
    use super::{allowed_emails, pre_signup};
    use lambda_runtime::LambdaEvent;
    use serde_json::{Value, json};

    /// PR D と共有する Cognito PreSignUp イベントフィクスチャ。
    const PRE_SIGNUP_EVENT: &str = include_str!("../../events/pre-signup.json");

    /// `gallery/events/pre-signup.json` が有効な JSON オブジェクトであり、
    /// PreSignUp 検証に必要な `request.userAttributes.email` と自動確認無効の `response` フラグを保持し、
    /// 実在の個人メールアドレスを含まない（RFC 2606 予約ドメイン `.invalid`）ことを検証する。
    #[test]
    fn pre_signup_fixture_preserves_required_shape_and_disabled_autoconfirm() {
        let parsed: Value =
            serde_json::from_str(PRE_SIGNUP_EVENT).expect("pre-signup.json must be valid JSON");
        assert!(parsed.is_object());
        assert_eq!(parsed["triggerSource"], "PreSignUp_SignUp");

        let email: &str = parsed["request"]["userAttributes"]["email"]
            .as_str()
            .expect("email attribute must be a string");
        assert!(email.ends_with(".invalid"));

        assert_eq!(parsed["response"]["autoConfirmUser"], false);
        assert_eq!(parsed["response"]["autoVerifyEmail"], false);
        assert_eq!(parsed["response"]["autoVerifyPhone"], false);

        // 無変更返却の前提として Value の往復シリアライズで構造が一致することを確認する。
        let serialized: String = serde_json::to_string(&parsed).unwrap();
        let round_tripped: Value = serde_json::from_str(&serialized).unwrap();
        assert_eq!(round_tripped, parsed);
    }

    /// 本番と同じイベント入口にフィクスチャを渡す。
    async fn invoke(payload: Value, config: &str) -> Result<Value, &'static str> {
        let allowed: Vec<String> = allowed_emails(config);
        pre_signup(LambdaEvent::new(payload, Default::default()), &allowed).await
    }

    /// 未知の欄、元の表記（BOM `U+FEFF` や前後空白を含む）、自動確認・検証フラグを含め、イベント全体を保持する。
    #[tokio::test]
    async fn exact_match_preserves_event() {
        let mut event: Value = serde_json::from_str(PRE_SIGNUP_EVENT).unwrap();
        event["request"]["userAttributes"]["email"] = json!(" \u{feff}FiXTure@Example.invalid ");
        event["request"]["userAttributes"]["custom:extra"] = json!("extra");
        event["response"]["future"] = json!(null);
        event["unknown"] = json!([1, {"nested": true}]);
        let result: Value = invoke(
            event.clone(),
            "\u{feff}, other@example.invalid, \u{feff}, \u{feff}fixture@EXAMPLE.INVALID\u{feff} ,",
        )
        .await
        .unwrap();
        assert_eq!(result, event);
    }

    /// 部分一致、未登録、空リスト（BOM のみを含む）は同一の固定エラーで拒否する。
    #[tokio::test]
    async fn rejects_non_matches() {
        for config in [
            "",
            " , ,\t,\u{feff}",
            "other@example.invalid",
            "fixture",
            "@example.invalid",
            "xfixture@example.invalid",
            "fixture@example.invalid.extra",
        ] {
            let event: Value = serde_json::from_str(PRE_SIGNUP_EVENT).unwrap();
            assert_eq!(invoke(event, config).await.unwrap_err(), "Sign-up denied");
        }
    }

    /// メール欠落・型違い・空文字・空白（BOM を含む）のみを空の許可要素と一致させない。
    #[tokio::test]
    async fn rejects_missing_or_invalid_email() {
        let mut event: Value = serde_json::from_str(PRE_SIGNUP_EVENT).unwrap();
        let config: &str = ", ,fixture@example.invalid,";
        for value in [
            json!(null),
            json!(123),
            json!(""),
            json!(" \t"),
            json!("\u{feff}"),
        ] {
            event["request"]["userAttributes"]["email"] = value;
            assert_eq!(
                invoke(event.clone(), config).await.unwrap_err(),
                "Sign-up denied"
            );
        }
        // 仮に呼び出し側が空要素を含むスライスを直接渡した場合でも空メールは単体で拒否する。
        event["request"]["userAttributes"]["email"] = json!(" \u{feff} ");
        let malformed_allowed: [String; 1] = [String::new()];
        assert_eq!(
            pre_signup(
                LambdaEvent::new(event.clone(), Default::default()),
                &malformed_allowed
            )
            .await
            .unwrap_err(),
            "Sign-up denied"
        );
        event["request"]["userAttributes"] = json!({});
        assert!(invoke(event, config).await.is_err());
        assert!(invoke(json!({}), config).await.is_err());
    }
}
