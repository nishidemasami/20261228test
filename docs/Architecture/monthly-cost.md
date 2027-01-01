# 全環境の月次費用

毎月5日 03:17 UTC に [GitHub Actions](../../.github/workflows/monthly-cost.yaml) が前月（UTC）の AWS Cost Explorer の UnblendedCost を集計する。月額上限は設けない。通知は月ごとの PR 作成で成立する。請求の反映遅延があり、暫定値は後日変わる。

## 初回設定

1. 全環境を参照できる請求アカウントで Cost Explorer とコスト配分タグ Project、Environment を有効にする。対象に共通の Project 値と develop、release、stg、prod のいずれかを付ける。対象外サービス、タグ付与前の期間、Project のない料金は集計から漏れるため請求内訳と照合する。Environment が不明な料金は未分類に含める。
2. 専用 S3 バケットで公開アクセスを全面的にブロックする。閲覧者に monthly/ 配下の読み取りとコンソール参照権限を付与する。バケット名は公開可能なものを使う。署名付き URL や金額を公開 PR に載せない。
3. 月次専用ロールの信頼条件は [CloudFormation テンプレート](../../terraform/backend/monthly-cost-role.yaml) の `MonthlyCostRole` を参照する。aud は `sts.amazonaws.com`、sub は ID を含む main の一値に限り、両方を `StringEquals` で完全一致させる。実行ロールに ce:GetCostAndUsage と当該バケットの monthly/* への s3:PutObject を許可する。専用の暗号化キーを使う場合は必要な暗号化権限を付ける。バケットとロールの CloudFormation 構築例は[初期構築手順の 4.6](terraform-bootstrap.md#46-月次費用集計用ロールgithub-oidcと保管バケット)を参照する。
4. Actions secret に COST_ROLE_ARN、Variables に COST_PROJECT（Project の値）、COST_BUCKET（英小文字・数字・ハイフン）、COST_REGION（保管リージョン）を設定する。Actions の PR 作成と cost/* への書き込みを許可する。
5. 管理者が次の順で確認する。初回予定は 2027-01-05 12:17 JST（対象は 2026-12 UTC）。

## OIDC 照合と動作確認

[GitHub の immutable subject claims](https://docs.github.com/en/actions/reference/security/oidc#immutable-subject-claims) によると、2026-12-27 作成の本リポジトリでは、environment を指定しない main の実行に owner ID 11720760 と repository ID 1514122594 を含む sub が既定で見込まれる。実際のトークン、カスタム設定、AWS の信頼条件は未確認で、認証失敗が判明したわけではない。

1. **適用前の照合**。管理者が別途承認した一時診断で、月次ジョブと同じ main・environment なしの条件を使う。定期実行に影響しないよう診断は手動実行時に限定する。既存の collect ステップでトークンファイル作成直後、集計前に停止する構成とし、通知ステップも無効にする。デバッグとシェルトレースを切り、Python でファイルをメモリに読み、JWT の中央部分だけを Base64URL 復号して JSON の `aud` と `sub` のみを取り出す。正本の `AssumeRolePolicyDocument` 内の対応する文字列と比較し、項目ごとの一致・不一致だけを記録する。終了時のファイル削除を維持し、JWT、シークレット、請求額をログ・成果物・外部デコーダーに渡さない。復号だけでは署名は検証できない。
2. **差分の判断**。不一致なら停止し、GitHub の subject カスタマイズ、所有者・リポジトリ ID、ref、environment、要求 audience を確認する。旧形式の併記やワイルドカードで回避しない。一致したら IAM で対象ロールの信頼ポリシーと Provider を確認する。既に一致すれば更新不要。信頼条件だけが異なる場合は月次スタックの既存パラメーターを維持し、CloudFormation 変更セットでロールの信頼条件以外の変更、削除、置換がないことを確認して承認後に実行する。
3. **認証確認**。更新時は UPDATE_COMPLETE を待つ。同じ診断で新しいトークンを使い、他の AWS 認証情報がない状態で `aws sts get-caller-identity` の結果をメモリ内で検査する。想定アカウントと月次ロールの assumed-role ARN への一致のみを記録する。失敗時は集計に進まない。
4. **通知確認**。診断を撤去して通常の workflow に戻し、Actions → Monthly AWS cost → Run workflow で main を選ぶか、定期実行を確認する。閲覧ロールで `monthly/YYYY-MM.md` の前月・環境別内訳・合計を請求と照合し、公開ブロック全項目が有効で、未署名のオブジェクト取得が拒否されることを確認する。公開 PR の `docs/cost/YYYY-MM.md` はログイン必須のコンソールリンクのみとし、差分・本文・ログに明細、金額、署名付き URL がないことを確認する。
5. **重複確認**。同じ UTC 月内に通常処理を再実行し、同じ S3 キーが更新され、`cost/YYYY-MM` から main への PR が終了済みを含めて同じ番号の 1 件だけであることを確認する。

## 月次確認と障害対応

担当者は毎月6日までに実行結果と PR を確認する。明細の「データなし」はゼロ円と扱わず、環境の稼働状況、タグと請求範囲を確認する。増加時は[負荷と費用](README.md#負荷と費用)に沿って原因と対応を記録する。

実行失敗・PR 未作成時は Actions ログ、OIDC、タグ、S3 と PR 権限を確認し、当月中に手動再実行する。明細は同じキーを更新し、既存の月次 PR は重複作成しない。閉じた PR は必要に応じて再開する。[#23](https://github.com/nishidemasami/20261228test/issues/23) に実行 URL・PR・検証結果を記録する。
