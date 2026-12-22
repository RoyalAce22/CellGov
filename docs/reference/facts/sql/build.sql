-- Rendered from cellgov_facts_archive by
--   CELLGOV_REGENERATE=1 cargo test -p cellgov_facts_archive --test facts_archive committed_archive_matches_generator
-- Do not edit by hand: committed_archive_matches_generator fails on drift.
-- Run in docs/reference/facts/: sqlite3 facts.db < sql/build.sql

.bail on
PRAGMA foreign_keys = ON;
.read sql/schema.sql

CREATE TEMP TABLE staging_firmware ("fw" TEXT, "order" TEXT, "release_date" TEXT, "priority" TEXT, "role" TEXT);
.import --ascii --colsep "\t" --rowsep "\n" --skip 1 ../lv2/tables/firmware.tsv staging_firmware
INSERT INTO firmware ("fw", "order", "release_date", "priority", "role")
SELECT "fw", CAST("order" AS INTEGER), NULLIF("release_date", 'none'), CAST("priority" AS INTEGER), NULLIF("role", 'none')
FROM staging_firmware;
DROP TABLE staging_firmware;

CREATE TEMP TABLE staging_tag ("tag" TEXT, "description" TEXT);
.import --ascii --colsep "\t" --rowsep "\n" --skip 1 tables/tag.tsv staging_tag
INSERT INTO tag ("tag", "description")
SELECT "tag", "description"
FROM staging_tag;
DROP TABLE staging_tag;

CREATE TEMP TABLE staging_fact ("id" TEXT, "fw" TEXT, "image" TEXT, "address" TEXT, "evidence" TEXT, "status" TEXT, "replaced_by" TEXT, "text" TEXT);
.import --ascii --colsep "\t" --rowsep "\n" --skip 1 tables/fact.tsv staging_fact
INSERT INTO fact ("id", "fw", "image", "address", "evidence", "status", "replaced_by", "text")
SELECT "id", NULLIF("fw", 'none'), NULLIF("image", 'none'), NULLIF("address", 'none'), "evidence", "status", NULLIF("replaced_by", 'none'), "text"
FROM staging_fact;
DROP TABLE staging_fact;

CREATE TEMP TABLE staging_fact_citation ("fact_id" TEXT, "citation" TEXT);
.import --ascii --colsep "\t" --rowsep "\n" --skip 1 tables/fact_citation.tsv staging_fact_citation
INSERT INTO fact_citation ("fact_id", "citation")
SELECT "fact_id", "citation"
FROM staging_fact_citation;
DROP TABLE staging_fact_citation;

CREATE TEMP TABLE staging_fact_tag ("fact_id" TEXT, "tag" TEXT);
.import --ascii --colsep "\t" --rowsep "\n" --skip 1 tables/fact_tag.tsv staging_fact_tag
INSERT INTO fact_tag ("fact_id", "tag")
SELECT "fact_id", "tag"
FROM staging_fact_tag;
DROP TABLE staging_fact_tag;
