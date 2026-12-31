"""Create a private Cost Explorer breakdown and a public monthly notice."""
import json
import os
import re
import subprocess
import tempfile
from datetime import datetime, timedelta, timezone
from decimal import Decimal
from pathlib import Path

STAGES = ("develop", "release", "stg", "prod")


def previous_month(today):
    end = today.replace(day=1)
    start = (end - timedelta(days=1)).replace(day=1)
    return {"Start": start.isoformat(), "End": end.isoformat()}


def aggregate(period, project):
    request = {
        "TimePeriod": period,
        "Granularity": "MONTHLY",
        "Metrics": ["UnblendedCost"],
        "Filter": {"Tags": {"Key": "Project", "Values": [project]}},
        "GroupBy": [{"Type": "TAG", "Key": "Environment"}],
    }
    totals = {}
    estimated = False
    while True:
        output = subprocess.check_output([
            "aws", "ce", "get-cost-and-usage", "--region", "us-east-1",
            "--no-paginate", "--output", "json", "--cli-input-json", json.dumps(request),
        ])
        page = json.loads(output)
        result, = page["ResultsByTime"]
        if result["TimePeriod"] != period:
            raise ValueError("Unexpected billing period")
        estimated |= result["Estimated"]
        for group in result["Groups"]:
            metric = group["Metrics"]["UnblendedCost"]
            if metric["Unit"] != "USD":
                raise ValueError("Unexpected currency")
            tag, = group["Keys"]
            stage = tag.removeprefix("Environment$")
            if stage not in STAGES:
                stage = "未分類"
            totals[stage] = totals.get(stage, Decimal(0)) + Decimal(metric["Amount"])
        if not page.get("NextPageToken"):
            break
        request["NextPageToken"] = page["NextPageToken"]
    if not totals.keys() & set(STAGES):
        raise ValueError("No recognized environment data. Check billing tags.")
    return totals, estimated


def main():
    period = previous_month(datetime.now(timezone.utc).date())
    month = period["Start"][:7]
    bucket = os.environ["COST_BUCKET"]
    project = os.environ["COST_PROJECT"]
    region = os.environ["AWS_REGION"]
    if (
        not project
        or project != project.strip()
        or not re.fullmatch(r"[a-z0-9][a-z0-9-]{1,61}[a-z0-9]", bucket)
        or not re.fullmatch(r"[a-z]{2}(?:-[a-z]+)+-[0-9]", region)
    ):
        raise ValueError("Configure COST_PROJECT, AWS_REGION, and a DNS-safe COST_BUCKET")
    totals, estimated = aggregate(period, project)
    status = "暫定" if estimated else "集計済み"
    rows = [f"# {month} AWS 費用（{status}）", "", "環境 | UnblendedCost (USD)", "---|---:"]
    for stage in (*STAGES, "未分類"):
        rows.append(f"{stage} | {totals.get(stage, 'データなし')}")
    rows.append(f"合計 | {sum(totals.values())}")
    key = f"monthly/{month}.md"
    with tempfile.TemporaryDirectory() as folder:
        report = Path(folder) / "report.md"
        report.write_text("\n".join(rows) + "\n")
        subprocess.run([
            "aws", "s3api", "put-object", "--bucket", bucket, "--key", key,
            "--body", str(report), "--content-type", "text/markdown; charset=utf-8",
        ], check=True, stdout=subprocess.DEVNULL)
    notice = Path(f"docs/cost/{month}.md")
    notice.parent.mkdir(exist_ok=True)
    notice.write_text(
        f"# {month} AWS 月次費用\n\n"
        f"全環境の[費用明細（AWS ログイン必須）](https://{region}.console.aws.amazon.com/s3/object/{bucket}?region={region}&prefix={key})"
        "を確認してください。環境別の欠損、未分類費用と前月からの増減を確認し、"
        "異常時は[対応手順](../Architecture/monthly-cost.md)に従ってください。\n"
    )
    github_output = os.environ.get("GITHUB_OUTPUT")
    if github_output:
        with open(github_output, "a", encoding="utf-8") as fh:
            fh.write(f"month={month}\n")


if __name__ == "__main__":
    main()
