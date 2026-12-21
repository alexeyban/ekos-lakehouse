-- Dashboard-style queries over silver, in SQL both Trino and the PostgreSQL protocol endpoint read. {c} is the catalog
-- prefix (`iceberg.` for Trino, nothing for the endpoint), {s} the estate's silver schema, {b} the 5,000,000-row table's.
-- orders by month
SELECT date_trunc('month', dateordered) AS m, count(*) AS n, sum(grandtotal) AS total FROM {c}{s}.c_order GROUP BY 1 ORDER BY 1;
-- top customers
SELECT b.name, sum(o.grandtotal) AS total FROM {c}{s}.c_order o JOIN {c}{s}.c_bpartner b ON o.c_bpartner_id = b.c_bpartner_id GROUP BY b.name ORDER BY total DESC LIMIT 10;
-- columns per table
SELECT ad_table_id, count(*) AS n FROM {c}{s}.ad_column GROUP BY ad_table_id ORDER BY n DESC LIMIT 20;
-- distinct values
SELECT count(DISTINCT ad_reference_id) FROM {c}{s}.ad_column;
-- tables and their columns
SELECT t.tablename, count(*) AS n FROM {c}{s}.ad_table t JOIN {c}{s}.ad_column c ON c.ad_table_id = t.ad_table_id GROUP BY t.tablename ORDER BY n DESC LIMIT 20;
-- a window
SELECT ad_table_id, columnname, row_number() OVER (PARTITION BY ad_table_id ORDER BY ad_column_id) AS r FROM {c}{s}.ad_column ORDER BY ad_table_id, r LIMIT 100;
-- one row by key
SELECT * FROM {c}{s}.c_bpartner WHERE c_bpartner_id = 114;
-- 5,000,000 rows: by day
SELECT date_trunc('day', created) AS d, sum(amount) AS total, count(*) AS n FROM {c}{b}.big GROUP BY 1 ORDER BY 1 LIMIT 100;
-- 5,000,000 rows: top groups
SELECT customer, sum(amount) AS total FROM {c}{b}.big GROUP BY customer ORDER BY total DESC LIMIT 10;
-- 5,000,000 rows: a filter on text
SELECT count(*) FROM {c}{b}.big WHERE note LIKE 'row a%';
-- 5,000,000 rows: distinct
SELECT count(DISTINCT customer) FROM {c}{b}.big;
-- 5,000,000 rows: one row by key
SELECT * FROM {c}{b}.big WHERE id = 4242;
-- 5,000,000 rows: a join
SELECT b.customer, count(*) AS n FROM {c}{b}.big b JOIN (SELECT DISTINCT customer FROM {c}{b}.big WHERE id < 100) s ON s.customer = b.customer GROUP BY b.customer ORDER BY n DESC LIMIT 5;
