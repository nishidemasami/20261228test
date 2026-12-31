# 操作ログ

- 初期構築時に依頼内容から要件・基本設計・提案を作成。対象リポジトリの Issue 検索結果は0件。共有 Workspace の決定記録は未確認。STG の稼働確認は未実施。
- 2026-12-29 CloudFront 2系統の定義を Terraform 化。モックで配信設定を確認。AWS への適用は未実施。
- 2026-12-29 Rust API のデプロイ定義を Terraform に移行し、SAM はローカル用に分離。AWS への適用は未実施。
- PR #12 レビュー対応。配信と問い合わせ API を独立した state で管理し、既存 ID と転送先を維持したまま管理を移すため、空の OAC 説明を明示し SSM パスの個別指定を追加。import だけでは出力が保存されないため、差分ゼロと refresh-only 後の出力照合を切替条件にした。レビュー配信ジョブには Referer を含む state を渡さず必要な出力のみ共有する。
- 2026-12-30 PR #12 追加レビュー・修正。`aws_lambda_function` の import 時に `filename` / `source_code_hash` が復元されない制約と SAM 自動付与タグ（`lambda:createdBy` / `httpapi:createdBy`）および既存 CloudFront の `OriginSSLProtocols`・共通タグの引き継ぎに対応。`cors_origin` の入力検証を厳密化し、ローカル SAM テンプレート・結合テストスクリプト・CI/CD およびレビュー規約の不整合を修正。
- 2026-12-30 Proposal 002 の承認を記録。IAM 権限調査と文書化を [#14](https://github.com/nishidemasami/20261228test/issues/14) で追跡する。
- 2026-12-30 Issue #14。AWS Provider 6.75.0 のソースを基に [Terraform IAM 調査案](../Architecture/terraform-iam.md) を作成し、3ルートのモックテスト7件が成功。検証用 AWS 環境の確定、実機検証とレビューは未確認。共有 Workspace の決定記録は参照できた検索範囲では見つからなかった。
- 2026-12-30 [PR #17](https://github.com/nishidemasami/20261228test/pull/17) のマージ後、Terraform IAM の権限表・ポリシー例・検証手順を検証の基礎資料として承認。AWS 実機検証と証跡のレビューは Issue #14 で追跡する。
- 2026-12-30 Issue #14。Provider 6.75.0 の Lambda バージョン取得と更新待機を確認し、[権限表](../Architecture/terraform-iam.md) を修正。Terraform 1.13.5 とローカル S3 モックで state・ロックの操作を確認。AWS の認可試験は検証環境の確定待ち。
- 2026-12-30 Issue #14。3ルートに [S3 backend](../../terraform/README.md#s3-backend-の初期化) を追加。バケットの物理名は CloudFormation で自動生成し SSM で参照する。ローカルで6通りの初期化と既存モックテスト7件に成功。AWS 上の許可・拒否試験と証跡レビューは未実施。
- 2026-12-31 Issue #14 に関連して [管理者の CloudFormation 初期構築手順案](../Architecture/terraform-bootstrap.md) を作成し、[PR #21](https://github.com/nishidemasami/20261228test/pull/21) レビュー指摘と [PR #20](https://github.com/nishidemasami/20261228test/pull/20) マージ後の `main` 反映を実施。state 基盤とルート・用途別 IAM ロールを分離し、Backend S3 の `s3:ResourceAccount` 条件、`Root` 絞り込み手順、`gallery` 初期化時の変数扱い、新規変更セットの `REVIEW_IN_PROGRESS` 扱いを追記。文書内の YAML 例は 3 ルート × 3 用途（9 通り）の構造と権限条件をローカルで確認。AWS 適用・認可検証は未実施。共有 Workspace の決定記録は未確認。
- 2026-12-31 [#10](https://github.com/nishidemasami/20261228test/issues/10)。費用監視の採否判断と、採用後の実装・運用確認をバックログで分け、[Proposal 001](../Proposal/001-cost.md) に判断履歴と証跡の参照欄を追加。承認者は NISHIDE,Masami。採否は判断待ち。
- 2026-12-31 NISHIDE,Masami が Proposal 001 を承認。全環境の月次費用 PR、静的ファイルの最小 TTL 60 秒と HTTP API 各ルートの毎秒10件・バースト100件を採用。実環境の検証は [#23](https://github.com/nishidemasami/20261228test/issues/23) で追跡する。
- 2026-12-31 #2・#4・#5。作品とコメントは送信前の期限切れと POST の 401 を同じ再ログイン処理に統一。明示ログアウトを含め、本人確認を伴う復元機能がないため下書きは破棄する。送信中は対象フォームの編集を止め、認証失敗以外のエラーでは入力を保持する。
- 2026-12-31 [PR #25](https://github.com/nishidemasami/20261228test/pull/25) レビュー対応。送信開始前に `FormData` を生成し直前のステータス表示をクリアするよう修正。無効化中の入力欄へ `:disabled` スタイルを追加し、モックブラウザテストに複数コメントフォーム・送信中のステータス消去・ログアウト後の旧応答耐性・ブラウザ検出フォールバックを追加。`lint`・`build`・`bash frontend/tests/browser.sh` の成功を確認。実 AWS・実ユーザー・他ブラウザは未検証。
- 2026-12-31 [#3](https://github.com/nishidemasami/20261228test/issues/3)。[一次要件](../Requirements/プログラ魅.md) の1時間上限に合わせ、[基本設計](../Architecture/README.md#公開一覧の表示期限) の手動更新を期限ごとの自動再取得に変更。投稿後は画面が再取得する時期を案内する。DB 更新の反映保証は #6 に残る。
- 2026-12-31 [PR #26](https://github.com/nishidemasami/20261228test/pull/26) レビュー対応。`useGallery` で失敗状態から `active` の `false -> true` 遷移時（一覧復帰・コメント再展開時）に再取得できるよう修正し、短い残存時間の連続判定を受信時点基準（`result.expires - Date.now()`）と非負タイマー遅延に統一。基本設計へ `Date` 推定時の端末時計ズレ前提と再展開時の復帰を補足し、モックブラウザテストへコメント復帰・コメント単体失敗の再取得・再展開復帰・短い残存時間の連続停止・不正 `Age`・`Date`/ヘッダ省略フォールバックを追加。`lint`・`build`・`bash frontend/tests/browser.sh` の成功を確認。実 AWS・実環境キャッシュ・他ブラウザは未検証。共有 Workspace の決定記録は未確認。
- 2026-12-31 所有者がギャラリー API に Rust を選択。[提案003](../Proposal/003-gallery-rust.md) と事前レビュー用の[設計案](../Architecture/003-gallery-rust.md)を作成。[PR #27](https://github.com/nishidemasami/20261228test/pull/27) レビュー対応として `main`（PR #26 マージ済み `13bc79e`）を取り込み、#6 の期限計算契約（`s-maxage=N` の残秒基準と画面側のヘッダ解析・欠落時扱い）、CI 合格条件、リンク表記および未確認表記を反映。承認・製造・AWS 適用は未実施。共有 Workspace の決定記録は未確認。

- 2026-12-31 Issue #14 関連。管理者が手順書から YAML を組み立てずに取得できるよう、[api](../../terraform/backend/role-api.yaml)・[gallery](../../terraform/backend/role-gallery.yaml)・[review](../../terraform/backend/role-review.yaml) の IAM Role テンプレートを追加。state 用テンプレートは既存維持。ルートを固定し、対象 ARN をパラメーター化。YAML の解析とローカル条件展開（3 ルート × 2 環境 × 3 用途、api のオプション組合せ含む）で state・ロック・更新権限の分離を確認。CloudFormation サービスによる検証・AWS 適用・認可試験は未実施。共有の開発状況ページでも検証環境・引き受け元・証跡が未確定であることを確認。
