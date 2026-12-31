# Proposal

[雛形](template.md) を連番と短い件名で複製し、目次に追加する。Status は次の4値を小文字で使う。承認の表記は仕様どおり aprove とする。

|Status|意味|次の操作|
|---|---|---|
|draft|検討中|判断者の記録を添えて reject または aprove にする|
|reject|見送り|理由を残す。条件が変われば履歴を残して draft に戻す|
|aprove|採用済み|設計と Issue に反映し、実施結果を確認する|
|done|完了|設計・成果物・完了条件の証跡を残す。後続変更は新しい提案にする|

[001 全環境の月次費用通知](001-cost.md) は採用済み。実装・運用確認は [#23](https://github.com/nishidemasami/20261228test/issues/23)。

[002 Terraform 実行ロールに必要な IAM 権限を文書化する](002-terraform-iam.md) は採用済み。実施タスクは [#14](https://github.com/nishidemasami/20261228test/issues/14)。

[003 ギャラリー API の Rust 再実装](003-gallery-rust.md) は draft。言語選択済み、提案と設計は承認待ち。

[004 開発環境の Terraform CI/CD 用 OIDC ロールと state 基盤を構築・検証する](004-terraform-dev-oidc.md) は採用済み。実施タスクは [#29](https://github.com/nishidemasami/20261228test/issues/29)。
