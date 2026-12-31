#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
export PATH="$PWD/target/pages/tools:$PWD/target/pages/tools/liquibase:$PATH"
export STORYBOOK_DISABLE_TELEMETRY=1

# Never mix previous builds, raw test results or the book sources into the upload.
rm -rf _site target/pages/book
cargo clean --doc
cargo doc --workspace --locked --no-deps
mkdir _site
cp -R target/doc _site/rust
npm --prefix frontend run build-storybook -- --output-dir ../_site/storybook
node scripts/pages/book.mjs
bash scripts/pages/test.sh
node scripts/pages/site.mjs
