# 全環境の月次費用

毎月5日 03:17 UTC に [GitHub Actions](../../.github/workflows/monthly-cost.yaml) が前月（UTC）の AWS Cost Explorer の UnblendedCost を集計する。月額上限は設けない。通知は月ごとの PR 作成で成立する。請求の反映遅延があり、暫定値は後日変わる。

## 初回設定

1. 全環境を参照できる請求アカウントで Cost Explorer とコスト配分タグ Project、Environment を有効にする。対象に共通の Project 値と develop、release、stg、prod のいずれかを付ける。対象外サービス、タグ付与前の期間、Project のない料金は集計から漏れるため請求内訳と照合する。Environment が不明な料金は未分類に含める。
2. 専用 S3 バケットで公開アクセスを全面的にブロックする。閲覧者に monthly/ 配下の読み取りとコンソール参照権限を付与する。バケット名は公開可能なものを使う。署名付き URL や金額を公開 PR に載せない。
3. GitHub OIDC の aud を sts.amazonaws.com、sub を repo:nishidemasami/20261228test:ref:refs/heads/main に限定する。実行ロールに ce:GetCostAndUsage と当該バケットの monthly/* への s3:PutObject を許可する。専用の暗号化キーを使う場合は必要な暗号化権限を付ける。バケットとロールの CloudFormation 構築例は[初期構築手順の 4.6](terraform-bootstrap.md#46-月次費用集計用ロールgithub-oidcと保管バケット)を参照する。
4. Actions secret に COST_ROLE_ARN、Variables に COST_PROJECT（Project の値）、COST_BUCKET（英小文字・数字・ハイフン）、COST_REGION（保管リージョン）を設定する。Actions の PR 作成と cost/* への書き込みを許可する。
5. main から手動実行し、明細の対象月・各環境・合計と請求内訳を照合する。PR のリンクを閲覧者が開けること、匿名アクセスが拒否されることを確認する。

## 月次確認と障害対応

担当者は毎月6日までに実行結果と PR を確認する。明細の「データなし」はゼロ円と扱わず、環境の稼働状況、タグと請求範囲を確認する。増加時は[負荷と費用](README.md#負荷と費用)に沿って原因と対応を記録する。

実行失敗・PR 未作成時は Actions ログ、OIDC、タグ、S3 と PR 権限を確認し、当月中に手動再実行する。明細は同じキーを更新し、既存の月次 PR は重複作成しない。閉じた PR は必要に応じて再開する。[#23](https://github.com/nishidemasami/20261228test/issues/23) に実行 URL・PR・検証結果を記録する。
