-- Only catalog metadata from the disposable PostgreSQL instance.
CREATE TEMP VIEW app_tables AS
SELECT oid, relname
FROM pg_catalog.pg_class
WHERE relnamespace = 'public'::regnamespace
  AND relkind IN ('r', 'p')
  AND relname NOT IN ('databasechangelog', 'databasechangeloglock');

\pset footer off
\pset title 'テーブル'
SELECT relname AS "テーブル", obj_description(oid, 'pg_class') AS "説明"
FROM app_tables ORDER BY relname;

\pset title 'カラム'
SELECT t.relname AS "テーブル", a.attname AS "列",
       format_type(a.atttypid, a.atttypmod) AS "型",
       CASE WHEN a.attnotnull THEN '不可' ELSE '可' END AS "NULL",
       pg_get_expr(d.adbin, d.adrelid) AS "既定値",
       col_description(t.oid, a.attnum) AS "説明"
FROM app_tables t JOIN pg_attribute a ON t.oid = a.attrelid
LEFT JOIN pg_attrdef d ON t.oid = d.adrelid AND a.attnum = d.adnum
WHERE a.attnum > 0 AND NOT a.attisdropped
ORDER BY t.relname, a.attnum;

\pset title '制約'
SELECT t.relname AS "テーブル", c.conname AS "制約", pg_get_constraintdef(c.oid) AS "定義"
FROM app_tables t JOIN pg_constraint c ON t.oid = c.conrelid
ORDER BY t.relname, c.conname;

\pset title 'インデックス'
SELECT t.relname AS "テーブル", pg_get_indexdef(i.indexrelid) AS "定義"
FROM app_tables t JOIN pg_index i ON t.oid = i.indrelid
ORDER BY t.relname, i.indexrelid;
