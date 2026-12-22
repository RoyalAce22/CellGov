-- Rendered from cellgov_facts_archive by
--   CELLGOV_REGENERATE=1 cargo test -p cellgov_facts_archive --test facts_archive committed_archive_matches_generator
-- Do not edit by hand: committed_archive_matches_generator fails on drift.

PRAGMA user_version = 1;

CREATE TABLE firmware (
    "fw" TEXT NOT NULL,
    "order" INTEGER NOT NULL,
    "release_date" TEXT,
    "priority" INTEGER NOT NULL,
    "role" TEXT CHECK ("role" IN ('baseline', 'census_reference', 'final')),
    PRIMARY KEY ("fw")
) STRICT;

CREATE TABLE tag (
    "tag" TEXT NOT NULL,
    "description" TEXT NOT NULL,
    PRIMARY KEY ("tag")
) STRICT;

CREATE TABLE fact (
    "id" TEXT NOT NULL,
    "fw" TEXT REFERENCES firmware ("fw"),
    "image" TEXT,
    "address" TEXT,
    "evidence" TEXT NOT NULL CHECK ("evidence" IN ('disasm', 'capture', 'census', 'outside', 'image_search', 'document')),
    "status" TEXT NOT NULL CHECK ("status" IN ('current', 'stated', 'withdrawn')),
    "replaced_by" TEXT REFERENCES fact ("id"),
    "text" TEXT NOT NULL,
    PRIMARY KEY ("id")
) STRICT;

CREATE TABLE fact_citation (
    "fact_id" TEXT NOT NULL REFERENCES fact ("id"),
    "citation" TEXT NOT NULL,
    PRIMARY KEY ("fact_id", "citation")
) STRICT;

CREATE TABLE fact_tag (
    "fact_id" TEXT NOT NULL REFERENCES fact ("id"),
    "tag" TEXT NOT NULL REFERENCES tag ("tag"),
    PRIMARY KEY ("fact_id", "tag")
) STRICT;
