---
Status: aprove
---
# 003 ギャラリー API を Rust で再実装する

## 背景と解決したい課題

[一次要件](../Requirements/プログラ魅.md) は公開閲覧、ログイン後の投稿、STG 登録制限、古い表示の上限1時間、費用対策を求める。main 13bc79e の [SAM](../../template.yaml) は削除済みの service/ を参照し、新規構築できない。既存環境の有無は未確認。問い合わせ API は別の経路と DB を使う。

## 選択肢・推奨案・費用とリスク

Rust 採用は決定済み。問い合わせ Lambda への統合は配備と DB 権限が結合するため、同じ Cargo workspace に専用 API と登録関数を置き、既存 SAM の関数を差し替える案を推奨する。別スタックへの一括移行はテーブルや利用者の切替を伴うため対象外。新設 STG は空の状態で別途検証する。

結果整合読み取りと固定1時間キャッシュでは保存後の遅れを制限できない。強い読み取りと読取開始からの有効期限を推奨する。同量の一覧読み取り単価相当は約2倍、短い TTL でミスも増え得る。時計や配信障害時には表示を止める影響がある。URL と文字数は既存投稿の可否に影響するため判断を分ける。

## 関連 Issue・Workspace・Architecture

- [現行基本設計](../Architecture/README.md)・[承認済み設計](../Architecture/003-gallery-rust.md)・[費用方針](001-cost.md)
- [#6 鮮度](https://github.com/nishidemasami/20261228test/issues/6)・[#8 ID](https://github.com/nishidemasami/20261228test/issues/8) は承認設計に沿って試験する。
- [#7 URL](https://github.com/nishidemasami/20261228test/issues/7)・[#9 文字単位](https://github.com/nishidemasami/20261228test/issues/9) は推奨案を実装前提とする（判断履歴参照）。共有 Workspace の個別決定記録は未確認。

## 完了条件と証跡

1. 提案の採否を記録し、採用時は Proposal 運用の表記 aprove にする。先行添付した設計を再確認し、設計承認を別に記録してから製造する。
2. 設計の各試験について対象コミット、コマンド、期待値と実測差、回帰結果を実装 PR に残す。既存資産の保持確認と新設 STG 試験を区別し、未確認を成功扱いしない。
3. 別途許可された環境で鮮度・費用・認証の証跡を確認してから done を判断する。

## 判断履歴（日付・判断者・理由・Status）

- 2026-12-31 15:35 JST 所有者が削除済み機能の再実装言語として Rust を選択。提案全体と設計の承認は未了のため draft。
- 2026-12-31 所有者が [PR #27](https://github.com/nishidemasami/20261228test/pull/27) の承認・マージを明言。提案を採用（aprove）。同梱設計の承認と追加指示（ルート判定後の Repository 生成）は設計003に記録。強整合読み取りと3540秒期限で進める。URL と文字数は個別回答がないため、正規化後500 ASCII 文字以内の HTTPS と他欄の UTF-16 単位を推奨案に基づく解釈とする。実装・運用試験は未完。
