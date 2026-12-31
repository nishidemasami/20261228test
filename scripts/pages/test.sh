#!/usr/bin/env bash
# Run from the repository root. Tests connect to localhost:5432.
set -euo pipefail
mkdir -p target/pages
db=$(docker run --rm -d -p 127.0.0.1:5432:5432 -e POSTGRES_PASSWORD=postgres postgres:16-alpine)
trap 'docker stop "$db" >/dev/null' EXIT
for attempt in {1..30}; do
  if docker exec "$db" pg_isready -h 127.0.0.1 -U postgres; then break; fi
  if (( attempt == 30 )); then exit 1; fi
  sleep 1
done

liquibase --search-path=db/liquibase --changelog-file=changelog.xml --contexts=local \
  --url=jdbc:postgresql://127.0.0.1:5432/postgres --username=postgres --password=postgres update

docker exec -i "$db" psql -XqH -v ON_ERROR_STOP=1 -U postgres -d postgres \
  < scripts/pages/schema.sql > target/pages/schema.html
grep -q 'inquiries' target/pages/schema.html

cargo nextest run --locked --workspace --all-features --profile pages --run-ignored all
scripts/pages/node_modules/.bin/allure generate target/nextest/pages --clean -o _site/allure
