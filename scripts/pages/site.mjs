import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { marked } from "marked";

const site = "_site";
const repo = "https://github.com/nishidemasami/20261228test";
const sha = execFileSync("git", ["rev-parse", "HEAD"], { encoding: "utf8" }).trim();
const read = (path) => readFileSync(path, "utf8");
const index = (links) => `<ul>${links.map(([href, title, note]) =>
  `<li><a href="${href}"><strong>${title}</strong> <span aria-hidden="true">→</span>
  ${note ? `<small>${note}</small>` : ""}</a></li>`).join("")}</ul>`;

function page(dir, title, body) {
  const root = "../".repeat(dir.split("/").filter(Boolean).length);
  mkdirSync(`${site}/${dir}`, { recursive: true });
  writeFileSync(`${site}/${dir}/index.html`, `<!doctype html>
<html lang="ja">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>${title} ｜ プログラ魅</title>
<link rel="stylesheet" href="${root}site.css">
<header><a href="${root || "./"}">プログラ魅</a>
<a href="${repo}/tree/${sha}">GitHub · ${sha.slice(0, 8)} ↗</a></header>
<main><h1>${title}</h1>${body}</main>
</html>\n`);
}

copyFileSync("scripts/pages/site.css", `${site}/site.css`);
const roots = ["api", "gallery", "review"];
for (const name of roots) {
  const source = execFileSync("terraform-docs", [
    "markdown", "table", "--hide", "header", "--default=false", "--anchor=false",
    "--hide-empty", `terraform/${name}`,
  ], { encoding: "utf8" });
  assert(source.includes("## Resources"), `No resources in ${name}`);
  page(`terraform/${name}`, `Terraform / ${name}`, `<a href="../">全ルートへ</a>${marked.parse(source)}`);
}
page("terraform", "Terraform", index([
  ["api/", "api", "問い合わせ API と Lambda"],
  ["gallery/", "gallery", "ギャラリーの配信"],
  ["review/", "review", "レビュー資料の配信"],
]));
page("database", "DB 定義書", `<p>PostgreSQL 16 · public スキーマ · Liquibase local</p>
${read("target/pages/schema.html")}`);

const crates = readdirSync(`${site}/rust`, { withFileTypes: true })
  .filter((item) => item.isDirectory() && existsSync(`${site}/rust/${item.name}/index.html`))
  .map((item) => item.name).sort();
assert(crates.includes("domain"));
page("rust", "Rustdoc", index(crates.map((name) => [`${name}/`, name])));

const { statistic } = JSON.parse(read(`${site}/allure/widgets/summary.json`));
const tests = read("target/nextest/pages/junit.xml").match(/<testcase\s/g)?.length;
assert(tests && statistic.passed === tests && statistic.total === tests, "Incomplete Allure report");
const sections = [
  ["docs/", "設計・運用資料", "HonKit で要件、提案、基本設計と wiki を読む"],
  ["rust/", "Rustdoc", "Rust のクレートと公開 API を調べる"],
  ["storybook/", "Storybook", "ギャラリーの配色とコード表示を試す"],
  ["terraform/", "Terraform", "ルート別にリソース、入力と出力を調べる"],
  ["database/", "DB 定義書", "問い合わせテーブルの列、制約と索引を確認する"],
  ["allure/", "Allure", `Rust テスト ${tests} 件の結果と実行時間を見る`],
];
page("", "開発資料", index(sections));

for (const path of [...sections.map(([dir]) => dir), ...crates.map((name) => `rust/${name}/`)]) {
  assert(read(`${site}/${path}index.html`).trim());
}
assert(read(`${site}/storybook/index.json`).includes("gallery-painting--ink"));
assert(read(`${site}/docs/Architecture/github-pages.html`).includes("GitHub Pages"));
for (const file of readdirSync(site, { recursive: true, withFileTypes: true })) {
  assert(!file.isSymbolicLink(), `Symlink in site: ${file.name}`);
}
