# dot の作業規約 — プログラ魅

作業対象は nishidemasami/20261228test。日本語で報告する。着手時と完了時に [AI PMO](.agents/skills/ai-pmo/SKILL.md) を実行する。自動実行環境でも同じ手順を使う。

1. [目次](docs/SUMMARY.md) から要件、基本設計、関連 Proposal を読む。raw は一次資料として保存し、訂正は別文書で追記する。移植元の実装例にある AWS アカウント、ロール、環境名、デプロイ設定は流用しない。
2. 対象 Issue と Workspace の決定・作業中の差分を確認し、完了条件を明文化する。依頼と既存設計が衝突したら差異と影響を記録し、独立して進められる作業を続ける。
3. 画面は frontend、HTTP と認証は service/api、入力規則は service/core、永続化は service/db、AWS は terraform/{api,gallery,review} と残存スタック（template.yaml、db/template.yaml、retained/template.yaml）。問い合わせ API のローカル実行は api/template.local.yaml。公開 GET に個人別の値を混ぜない。投稿コードは実行しない。秘密、トークン、許可メールを記録しない。
4. 変更に対応する確認方法を README と docs/Architecture から選び、実行結果と未確認事項を分けて報告する。仕様が変われば Architecture と wiki を同期し、根拠を残す。公開・デプロイは依頼範囲に従う。
