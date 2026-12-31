//! STG の Cognito PreSignUp 専用 Lambda。許可時も自動確認は行わない。

use lambda_runtime::{Error, LambdaEvent, service_fn};
use serde_json::Value;

/// 空要素を除き、比較用のメールアドレスだけを保持する。
fn allowed_emails(config: &str) -> Vec<String> {
    config
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// 比較のための正規化は入力に書き戻さず、未知の属性も保持する。
/// Cognito に返す拒否理由にはイベントや設定の内容を含めない。
async fn pre_signup(event: LambdaEvent<Value>, allowed: &[String]) -> Result<Value, &'static str> {
    const DENIED: &str = "Sign-up denied";
    let email = event
        .payload
        .pointer("/request/userAttributes/email")
        .and_then(Value::as_str)
        .ok_or(DENIED)?
        .trim()
        .to_lowercase();
    if allowed.contains(&email) {
        Ok(event.payload)
    } else {
        Err(DENIED)
    }
}

/// 設定の欠落や読み取り失敗は空リストとして全件拒否する。
#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Error> {
    let allowed = allowed_emails(&std::env::var("ALLOWED").unwrap_or_default());
    lambda_runtime::run(service_fn(|event| pre_signup(event, &allowed))).await
}

#[cfg(test)]
mod tests {
    use super::{allowed_emails, pre_signup};
    use lambda_runtime::LambdaEvent;
    use serde_json::Value;
    use serde_json::json;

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

    /// 本番と同じイベント入口にフィクスチャを渡す。
    async fn invoke(payload: Value, config: &str) -> Result<Value, &'static str> {
        pre_signup(
            LambdaEvent::new(payload, Default::default()),
            &allowed_emails(config),
        )
        .await
    }

    /// 未知の欄、元の表記、自動確認・検証フラグを含め、イベント全体を保持する。
    #[tokio::test]
    async fn exact_match_preserves_event() {
        let mut event: Value = serde_json::from_str(PRE_SIGNUP_EVENT).unwrap();
        event["request"]["userAttributes"]["email"] = json!(" FiXTure@Example.invalid ");
        event["request"]["userAttributes"]["custom:extra"] = json!("extra");
        event["response"]["future"] = json!(null);
        event["unknown"] = json!([1, {"nested": true}]);
        let result = invoke(
            event.clone(),
            ", other@example.invalid, , fixture@EXAMPLE.INVALID ,",
        )
        .await
        .unwrap();
        assert_eq!(result, event);
    }

    /// 部分一致、未登録、空リストは同一の固定エラーで拒否する。
    #[tokio::test]
    async fn rejects_non_matches() {
        for config in [
            "",
            " , ,\t",
            "other@example.invalid",
            "fixture",
            "@example.invalid",
            "xfixture@example.invalid",
            "fixture@example.invalid.extra",
        ] {
            let event = serde_json::from_str(PRE_SIGNUP_EVENT).unwrap();
            assert_eq!(invoke(event, config).await.unwrap_err(), "Sign-up denied");
        }
    }

    /// メール欠落・型違い・空文字を空の許可要素と一致させない。
    #[tokio::test]
    async fn rejects_missing_or_invalid_email() {
        let mut event: Value = serde_json::from_str(PRE_SIGNUP_EVENT).unwrap();
        let config = ", ,fixture@example.invalid,";
        for value in [json!(null), json!(123), json!(""), json!(" \t")] {
            event["request"]["userAttributes"]["email"] = value;
            assert!(invoke(event.clone(), config).await.is_err());
        }
        event["request"]["userAttributes"] = json!({});
        assert!(invoke(event, config).await.is_err());
        assert!(invoke(json!({}), config).await.is_err());
    }
}
