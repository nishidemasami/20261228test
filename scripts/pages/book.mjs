import { execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { renderMermaidSVG } from "beautiful-mermaid";

// Stage only the current book. HonKit otherwise copies unlisted files as assets.
const book = "target/pages/book";
const repo = "https://github.com/nishidemasami/20261228test";
const summary = readFileSync("docs/SUMMARY.md", "utf8");
const chapters = new Set(["SUMMARY.md"]);
for (const [, file] of summary.matchAll(/\]\(([^)]+\.md)\)/g)) {
  if (!file.includes("..") && !file.includes(":") && !file.startsWith("Architecture/000000")) {
    chapters.add(file);
  }
}

for (const file of chapters) {
  mkdirSync(join(book, dirname(file)), { recursive: true });
  let diagram = 0;
  const md = readFileSync(join("docs", file), "utf8").replace(
    /^```mermaid\n([\s\S]*?)^```/gm,
    (_, source) => {
      if (source.startsWith("TODO:")) return source.trim();
      const name = `${file.split("/").pop()}-${++diagram}.svg`;
      writeFileSync(join(book, dirname(file), name), renderMermaidSVG(source));
      return `![構成図](${name})`;
    },
  );
  const content = md.replace(/\]\(([^)]+)\)/g, (link, href) => {
    if (/^(?:[a-z]+:|#)/i.test(href) || href.endsWith(".svg")) return link;
    const path = join(dirname(file), href.split("#")[0]);
    if (path === "SUMMARY.md") return `](${repo}/blob/main/docs/SUMMARY.md)`;
    if (chapters.has(path)) return link;
    const kind = href.endsWith("/") ? "tree" : "blob";
    return `](${repo}/${kind}/main/${join("docs", dirname(file), href)})`;
  });
  writeFileSync(join(book, file), content);
}
writeFileSync(join(book, "book.json"), JSON.stringify({
  title: "プログラ魅の資料",
  language: "ja",
  links: { sidebar: { "GitHub": repo } },
}));
execFileSync("scripts/pages/node_modules/.bin/honkit", ["build", book, resolve("_site/docs")], { stdio: "inherit" });
