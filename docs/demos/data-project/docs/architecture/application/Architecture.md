---
title: "architecture/application/Architecture.md"
order: 50
ekos_generated: true
doc_id: SA-C4-3
purpose: "The components of the platform and the application code, and their responsibilities."
owner: "Solution Architect"
status: generated
version: 1.51a87b
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---
# Architecture

## Architecture Summary

_Executive Overview (RFC 0068 §14) — only fields EKOS can back with real compiled evidence are populated; fields the standard names but nothing here computes yet say so explicitly rather than being silently omitted or guessed at._

**Components:** 670 compiled object(s) across 19 kind(s)

**Containers (crates):** 0

**Primary technologies:** _none compiled_

**Open questions:** 0

**Purpose:** _not yet computed — no real EKOS source for a project's stated purpose today (RFC 0068 §14)_

**Architecture style:** _not yet computed — requires reasoning EKOS doesn't perform yet_

**Major risks:** _No concentration risk detected — no object has 3 or more real compiled dependents yet (RFC 0094)_

**Architecture confidence:** _not meaningfully computed — no Crate/Claim/ArchitectureGap objects exist for this project (this dimension is Rust-workspace-specific today, RFC 0065 Phase 3 v1 scope)_

## System Context

_C4 System Context (RFC 0068 §15) — the compiled workspace as one system, and the real external technologies it depends on. One level broader than the Container view below; only technologies with a real compiled dependency edge are shown, not every `Technology` object that happens to exist._

_No external technology dependencies compiled._


## System Decomposition

_C4 Container-level decomposition (RFC 0068 §16/§68), one level inside System Context above — real Backend/Frontend/Database layers, grouped from each compiled `File`/`Table` object's own path or `source_system` (RFC 0056/0083), never guessed. A path can be routed to a specific layer via `[[architecture.system-decomposition.overrides]]` in `ekos.toml` when the convention gets a project's layout wrong._

```mermaid
graph TD
    layer_backend["Backend (1 file)"]
    layer_sql["SQL Database (118 tables)"]
    %% No real compiled relationship yet connects these layers to each other.
```
[System Decomposition diagram (SVG)](../../architecture/application/system-decomposition.svg)

## Components

- **Document**: 4
- **File**: 123
- **LakehouseMart**: 2
- **LakehouseMetric**: 71
- **LakehouseRun**: 66
- **Person**: 2
- **PostgresCatalog**: 1
- **Procedure**: 9
- **ProcedureStatement**: 30
- **PythonModule**: 13 — see [API.md](../../architecture/application/API.md)
- **PythonSymbol**: 17 — see [API.md](../../architecture/application/API.md)
- **Rollup**: 4 — see below, `## Subsystems`
- **Section**: 12
- **SourceCapabilities**: 1
- **Table**: 118
- **TransformNode**: 102
- **Trigger**: 16
- **View**: 8
- **WriteBehaviour**: 71

## Subsystems

_Deterministic rollups (RFC 0044) — one per directory/project group with ≥2 member files, zero LLM. Each links to a detail page with real member counts and boundary relationships, so a subsystem can be understood without walking every file inside it._

- pipeline/bronze/public — 57 member file(s)
- pipeline/dbt/models — 37 member file(s)
- pipeline/dbt/tests — 4 member file(s)
- pipeline/docs/_evidence — 9 member file(s)

## Crate & Workspace Topology

_C4 mapping (RFC 0065 §23): each crate below is a C4 **Container** — the natural deployable/buildable unit in a Rust workspace — and each entry under Technologies is a C4 **External System** the workspace depends on but doesn't own._

_No Cargo-based crate manifests compiled for this workspace — showing each real compiled `Rollup` (RFC 0044) as this project's Container-level topology instead, since "crate" doesn't apply outside a Rust workspace._

- **pipeline/bronze/public** — 57 member file(s)
- **pipeline/dbt/models** — 37 member file(s)
- **pipeline/dbt/tests** — 4 member file(s)
- **pipeline/docs/_evidence** — 9 member file(s)

## Component View

_C4 Component (RFC 0068 §18) — one level inside a Container. Each `Crate` below whose manifest directory matches a compiled `Rollup` (RFC 0044) links through to that subsystem's real member-file breakdown; a crate with no matching rollup either has too few member files to summarize (RFC 0044's own ≥2-member threshold) or none were compiled — not fabricated either way._

_No Cargo-based crate manifests compiled for this workspace — showing each real compiled `Rollup` (RFC 0044) as this project's Container-level decomposition instead, since "crate" doesn't apply outside a Rust workspace._

- **pipeline/bronze/public** — 57 member file(s)
- **pipeline/dbt/models** — 37 member file(s)
- **pipeline/dbt/tests** — 4 member file(s)
- **pipeline/docs/_evidence** — 9 member file(s)

## Technology Inventory

_C4 External System-level dependencies (RFC 0068 §61's Technology Inventory), each linked to its own detail page where one was compiled._

_No technology dependencies compiled._

## Runtime View

_Basic Runtime View (RFC 0068 §20) — real behavior, not structure. `SequenceDiagrams.md` (generated alongside this page) already renders every real compiled call/data-flow sequence (RFC 0041's `Calls` graph, RFC 0027's Transformation IR); this section links through rather than duplicating it. Naming *which* of those are the system's important business scenarios (RFC 0068's own examples: "Create Order", "Process Payment") needs either an LLM read of real intent or human curation — neither happens in this deterministic view, so no scenario names are invented here._

See [SequenceDiagrams.md](../../architecture/application/SequenceDiagrams.md) for the real compiled sequences.

## Data Architecture

_RFC 0068 §22 ("A major EKOS capability") — real compiled data stores and real compiled transformations/lineage; domain grouping, ownership, lifecycle, and data quality each say explicitly why they're not computed yet rather than being guessed at._

### Data Stores

126 compiled data store(s). Listed individually — no domain/system grouping is extracted from source data today (see Data Domains below).

- **"iceberg"."bronze_public"."actor"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."address"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."category"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."city"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."country"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."film_actor"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."film_category"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."film_embedding"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."inventory"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."language"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."payment"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."staff"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **"iceberg"."bronze_public"."store"** — 0 real foreign-key edge(s), read by 1 transformation(s), written by 0 transformation(s)
- **actor** — 1 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: actor_id (integer), first_name (text), last_name (text), last_update (timestamp with time zone)
- **actor** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 3 routine(s)/view(s)
- **actor_info** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **address** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 3 routine(s)/view(s)
- **address** — 4 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: address_id (integer), address (text), address2 (text), district (text), city_id (integer), postal_code (text), phone (text), last_update (timestamp with time zone)
- **category** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 5 routine(s)/view(s)
- **category** — 1 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: category_id (integer), name (text), last_update (timestamp with time zone)
- **city** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 3 routine(s)/view(s)
- **city** — 2 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: city_id (integer), city (text), country_id (integer), last_update (timestamp with time zone)
- **country** — 1 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: country_id (integer), country (text), last_update (timestamp with time zone)
- **country** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 3 routine(s)/view(s)
- **customer** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 1 routine(s)/view(s)
- **customer** — 9 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: customer_id (integer), store_id (integer), first_name (text), last_name (text), email (text), address_id (integer), activebool (boolean), create_date (date), last_update (timestamp with time zone), active (integer), uuid (uuid)
- **customer_list** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **film** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 6 routine(s)/view(s)
- **film** — 6 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: film_id (integer), title (text), description (text), release_year (year), language_id (integer), original_language_id (integer), rental_duration (smallint), rental_rate (numeric(4,2)), length (smallint), replacement_cost (numeric(5,2)), rating (mpaa_rating), last_update (timestamp with time zone), special_features (text[]), fulltext (tsvector), length_hours (numeric(4,2))
- **film_actor** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 3 routine(s)/view(s)
- **film_actor** — 2 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: actor_id (integer), film_id (integer), last_update (timestamp with time zone)
- **film_category** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 5 routine(s)/view(s)
- **film_category** — 2 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: film_id (integer), category_id (integer), last_update (timestamp with time zone)
- **film_embedding** — 1 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: film_id (integer), embedding (vector(20)), last_update (timestamp with time zone)
- **film_embedding** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **film_list** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **gold__rentals_by_customer_month** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: customer, customer_email, month, rentals
- **gold__revenue_by_customer_month** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: customer, month, payments, revenue
- **inventory** — 3 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: inventory_id (integer), film_id (integer), store_id (integer), last_update (timestamp with time zone)
- **inventory** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 7 routine(s)/view(s)
- **language** — 2 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: language_id (integer), name (text), last_update (timestamp with time zone)
- **language** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **nicer_but_slower_film_list** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **payment** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 4 routine(s)/view(s)
- **payment_p2022_01** — 3 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_02** — 3 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_03** — 3 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_04** — 3 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_05** — 3 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_06** — 3 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_07** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_08** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_09** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_10** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_11** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2022_12** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_01** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_02** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_03** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_04** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_05** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_06** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_07** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_08** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_09** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_10** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_11** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2023_12** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_01** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_02** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_03** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_04** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_05** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_06** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_07** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_08** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_09** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_10** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_11** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2024_12** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_01** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_02** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_03** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_04** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_05** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_06** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_07** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_08** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_09** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_10** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_11** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2025_12** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2026_01** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2026_02** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2026_03** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2026_04** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2026_05** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2026_06** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **payment_p2026_07** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (numeric(5,2)), payment_date (timestamp with time zone), uuid (uuid)
- **public__actor** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: actor_id (integer), first_name (varchar), last_name (varchar), last_update (timestamp(6) with time zone)
- **public__address** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: address_id (integer), address (varchar), address2 (varchar), district (varchar), city_id (integer), postal_code (varchar), phone (varchar), last_update (timestamp(6) with time zone)
- **public__category** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: category_id (integer), name (varchar), last_update (timestamp(6) with time zone)
- **public__city** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: city_id (integer), city (varchar), country_id (integer), last_update (timestamp(6) with time zone)
- **public__country** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: country_id (integer), country (varchar), last_update (timestamp(6) with time zone)
- **public__customer** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: customer_id (integer), store_id (integer), first_name (varchar), last_name (varchar), email (varchar), address_id (integer), activebool (boolean), create_date (date), last_update (timestamp(6) with time zone), active (integer), uuid (uuid)
- **public__film** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: film_id (integer), title (varchar), description (varchar), release_year (integer), language_id (integer), original_language_id (integer), rental_duration (integer), rental_rate (decimal(4,2)), length (integer), replacement_cost (decimal(5,2)), rating (varchar), last_update (timestamp(6) with time zone), special_features (array(varchar)), fulltext (varchar), length_hours (decimal(4,2))
- **public__film_actor** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: actor_id (integer), film_id (integer), last_update (timestamp(6) with time zone)
- **public__film_category** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: film_id (integer), category_id (integer), last_update (timestamp(6) with time zone)
- **public__film_embedding** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: film_id (integer), embedding (array(real)), last_update (timestamp(6) with time zone)
- **public__inventory** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: inventory_id (integer), film_id (integer), store_id (integer), last_update (timestamp(6) with time zone)
- **public__language** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: language_id (integer), name (varchar), last_update (timestamp(6) with time zone)
- **public__payment** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: payment_id (integer), customer_id (integer), staff_id (integer), rental_id (integer), amount (decimal(5,2)), payment_date (timestamp(6) with time zone), uuid (uuid)
- **public__rental** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: rental_id (integer), rental_date (timestamp(6) with time zone), inventory_id (integer), customer_id (integer), return_date (timestamp(6) with time zone), staff_id (integer), last_update (timestamp(6) with time zone), uuid (uuid)
- **public__staff** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: staff_id (integer), first_name (varchar), last_name (varchar), address_id (integer), email (varchar), store_id (integer), active (boolean), username (varchar), password (varchar), last_update (timestamp(6) with time zone), picture (varbinary)
- **public__store** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: store_id (integer), manager_staff_id (integer), address_id (integer), last_update (timestamp(6) with time zone)
- **rental** — 9 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: rental_id (integer), rental_date (timestamp with time zone), inventory_id (integer), customer_id (integer), return_date (timestamp with time zone), staff_id (integer), last_update (timestamp with time zone), uuid (uuid)
- **rental** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 6 routine(s)/view(s)
- **rental_by_category** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **sales_by_film_category** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **sales_by_store** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **staff** — 9 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: staff_id (integer), first_name (text), last_name (text), address_id (integer), email (text), store_id (integer), active (boolean), username (text), password (text), last_update (timestamp with time zone), picture (bytea)
- **staff** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 2 routine(s)/view(s)
- **staff_list** (view) — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
- **store** — 4 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s)
  - Columns: store_id (integer), manager_staff_id (integer), address_id (integer), last_update (timestamp with time zone)
- **store** — 0 real foreign-key edge(s), read by 0 transformation(s), written by 0 transformation(s), used by 1 routine(s)/view(s)

### Transformations & Lineage

See [SequenceDiagrams.md](../../architecture/application/SequenceDiagrams.md) for real compiled data-flow sequences (RFC 0027 Transformation IR). `TransformNode` source/sink nodes are cross-referenced to the Data Stores above (RFC 0075) whenever their raw `object_name` matches exactly one compiled table — see each store's read/write counts. A name matching zero or more than one table (e.g. the same unqualified name in two different schemas) is deliberately left unlinked rather than guessed at.

### Data Domains

- **"iceberg"."bronze_public"** — "actor", "address", "category", "city", "country", "film_actor", "film_category", "film_embedding", "inventory", "language", "payment", "staff", "store"

_113 compiled table name(s) have no schema qualifier and aren't grouped above._

### Ownership

_not yet computed for data objects — `OwnedBy` edges are compiled from git history (`git_analyzer.rs`), but only from a commit event to the contributor who authored it, never onto a `File`/`Table`/`Dataset` object; there's no compiled per-file ownership signal today for a data store to link to, even setting aside that `Table`/`Dataset` objects also aren't yet linked to the `File` they were defined in. Two real gaps, not one: (1) `git_analyzer.rs` would need to derive a per-file top-contributor relationship, the way it already derives per-file `CoupledWith` coupling; (2) a data store would need the same kind of name/evidence-path linkage RFC 0075 just built for `TransformNode`s, but against `File` objects instead._

### Lifecycle

_not yet computed — blocked on the same missing `Table`→`File` link Ownership above is (a real last-modified/commit-recency signal already exists per file via git history, RFC 0020's coupling analysis touches the same commit data, but nothing connects a compiled data store to the file whose history that would be)._

### Data Quality

_not yet computed — no data-quality signal (completeness, freshness, validation-rule pass/fail) is extractable from static DDL/transformation-logic recovery at all; this needs runtime data profiling (row counts, null rates, constraint violations against actual data), which is explicitly RFC 0068 §63 Phase 3 scope (runtime telemetry), not yet built._

## Open Questions

_Explicit knowledge gaps (RFC 0065 §17) — not errors, and not silently dropped: each entry below is something a deterministic pass found it could not resolve, evidence-backed like everything else on this page. Unless resolved, they stay here rather than being guessed at._

_No open architecture questions compiled._

## CI/CD Pipelines

_No CI/CD pipeline definitions compiled._

## Entity Relationships

```mermaid
erDiagram
    "rental" }o--|| "customer" : references
    "payment_p2022_05" }o--|| "staff" : references
    "inventory" }o--|| "film" : references
    "payment_p2022_02" }o--|| "customer" : references
    "customer" }o--|| "address" : references
    "staff" }o--|| "store" : references
    "film_embedding" }o--|| "film" : references
    "payment_p2022_01" }o--|| "customer" : references
    "payment_p2022_05" }o--|| "rental" : references
    "staff" }o--|| "address" : references
    "rental" }o--|| "staff" : references
    "film_actor" }o--|| "film" : references
    "rental" }o--|| "inventory" : references
    "city" }o--|| "country" : references
    "payment_p2022_02" }o--|| "rental" : references
    "payment_p2022_06" }o--|| "staff" : references
    "payment_p2022_06" }o--|| "customer" : references
    "store" }o--|| "address" : references
    "payment_p2022_04" }o--|| "customer" : references
    "film_actor" }o--|| "actor" : references
    "inventory" }o--|| "store" : references
    "payment_p2022_06" }o--|| "rental" : references
    "payment_p2022_04" }o--|| "staff" : references
    "payment_p2022_01" }o--|| "rental" : references
    "payment_p2022_03" }o--|| "staff" : references
    "film_category" }o--|| "film" : references
    "customer" }o--|| "store" : references
    "address" }o--|| "city" : references
    "film" }o--|| "language" : references
    "payment_p2022_02" }o--|| "staff" : references
    "payment_p2022_05" }o--|| "customer" : references
    "payment_p2022_03" }o--|| "customer" : references
    "film_category" }o--|| "category" : references
    "payment_p2022_04" }o--|| "rental" : references
    "payment_p2022_03" }o--|| "rental" : references
    "payment_p2022_01" }o--|| "staff" : references
```

## Dependency Graph

### Calls

```mermaid
graph TD
    n29f7df043b3f5dd29e0ea273a323a8ba["last_updated"]
    n016355e67063543cbbac41917d38a0f1["public.last_updated"]
    n29f7df043b3f5dd29e0ea273a323a8ba -->|Calls| n016355e67063543cbbac41917d38a0f1
    n51caf3e756f55ebca125dae5bd205c8c["last_updated"]
    n51caf3e756f55ebca125dae5bd205c8c -->|Calls| n016355e67063543cbbac41917d38a0f1
    n16d664ee59175190854fe48319499385["last_updated"]
    n16d664ee59175190854fe48319499385 -->|Calls| n016355e67063543cbbac41917d38a0f1
    n1db21308ff2a566da0f9c0a00f1485b6["last_updated"]
    n1db21308ff2a566da0f9c0a00f1485b6 -->|Calls| n016355e67063543cbbac41917d38a0f1
    nbdaa003dcd355f39a028aecf7839251e["last_updated"]
    nbdaa003dcd355f39a028aecf7839251e -->|Calls| n016355e67063543cbbac41917d38a0f1
    n318b768cd83a5e2dbb74e11ce72d427b["last_updated"]
    n318b768cd83a5e2dbb74e11ce72d427b -->|Calls| n016355e67063543cbbac41917d38a0f1
    n24d9063517de50eebbd73d11f8963f7b["last_updated"]
    n24d9063517de50eebbd73d11f8963f7b -->|Calls| n016355e67063543cbbac41917d38a0f1
    n201fa6c349a05e7f9413a06007ae19a4["last_updated"]
    n201fa6c349a05e7f9413a06007ae19a4 -->|Calls| n016355e67063543cbbac41917d38a0f1
    n980cd6bc7d3258f4ae568384f9f00dcd["last_updated"]
    n980cd6bc7d3258f4ae568384f9f00dcd -->|Calls| n016355e67063543cbbac41917d38a0f1
    n0266ff79e0355befb4412f738fdbf6f1["last_updated"]
    n0266ff79e0355befb4412f738fdbf6f1 -->|Calls| n016355e67063543cbbac41917d38a0f1
    n34e1c7987ae457349b744b3137675f03["public.film_in_stock"]
    n8684c44d9c855e5ba0233cdaad0b341b["public.inventory_in_stock"]
    n34e1c7987ae457349b744b3137675f03 -->|Calls| n8684c44d9c855e5ba0233cdaad0b341b
    n5eb0297a866c517096c309e98f0fa20f["last_updated"]
    n5eb0297a866c517096c309e98f0fa20f -->|Calls| n016355e67063543cbbac41917d38a0f1
    n3315094b46265528b62a748c178e4e8a["public.rewards_report"]
    n16aee81b34c75e649d8343ebf6b28f92["public.last_day"]
    n3315094b46265528b62a748c178e4e8a -->|Calls| n16aee81b34c75e649d8343ebf6b28f92
    n296d284c7fc75a2d9b45650190670132["last_updated"]
    n296d284c7fc75a2d9b45650190670132 -->|Calls| n016355e67063543cbbac41917d38a0f1
    nf090762d8c535760a90233448c171d00["last_updated"]
    nf090762d8c535760a90233448c171d00 -->|Calls| n016355e67063543cbbac41917d38a0f1
    n0ff70bbe8d2553e4bd41e4d63de49bd3["last_updated"]
    n0ff70bbe8d2553e4bd41e4d63de49bd3 -->|Calls| n016355e67063543cbbac41917d38a0f1
    n8bb858d55cd45b8d85cc418c8c3a0d04["last_updated"]
    n8bb858d55cd45b8d85cc418c8c3a0d04 -->|Calls| n016355e67063543cbbac41917d38a0f1
    nf8b3ae45c7465e36887bde19af403fff["public.film_not_in_stock"]
    nf8b3ae45c7465e36887bde19af403fff -->|Calls| n8684c44d9c855e5ba0233cdaad0b341b
```
[Calls Dependency Graph diagram (SVG)](../../architecture/application/dependency-graph-calls.svg)

### Contains

_166 `Contains` relationships compiled — diagram omitted, too large to render usefully. First 15 shown below; every object's own detail page (linked) lists its full relationship set._

- pipeline/docs/_evidence → docs/_evidence/dashboards.json
- pipeline/dbt/models → dbt/models/silver/public/public__language.sql
- dagster/definitions.py → _make_asset
- pipeline/bronze/public → bronze/public/film_embedding/load.sql
- dagster/definitions.py → _fill
- dagster/definitions.py → sync
- pipeline/dbt/models → dbt/models/silver/public/public__category.yml
- pipeline/dbt/models → dbt/models/silver/public/public__staff.yml
- pipeline/dbt/tests → dbt/tests/gold/gold__rentals_by_customer_month__rentals_reconciles.sql
- pipeline/bronze/public → bronze/public/customer/maintenance.sql
- dagster/definitions.py → _ident
- proposals/gold-revenue_by_customer_month.md → proposals/gold-revenue_by_customer_month.md § Gold mart `revenue_by_customer_month` — proposal 03e8b82c074c › Terms
- pipeline/dbt/models → dbt/models/silver/public/public__payment.yml
- pipeline/dbt/models → dbt/models/silver/public/public__address.sql
- marts/rentals_by_customer_month.md → marts/rentals_by_customer_month.md: section 1

### DependsOn

_100 `DependsOn` relationships compiled — diagram omitted, too large to render usefully. First 15 shown below; every object's own detail page (linked) lists its full relationship set._

- sales_by_store → inventory
- gold__rentals_by_customer_month → public__rental
- public__country → country
- public__customer → customer
- public.get_customer_balance → inventory
- sales_by_film_category → film
- last_updated → city
- customer_list → address
- sales_by_store → country
- sales_by_film_category → rental
- rental_by_category → payment
- film_list → actor
- last_updated → address
- dagster/definitions.py → time
- nicer_but_slower_film_list → actor

### Describes

_71 `Describes` relationships compiled — diagram omitted, too large to render usefully. First 15 shown below; every object's own detail page (linked) lists its full relationship set._

- city → city
- film_category → film_category
- payment_p2025_03 → payment_p2025_03
- payment_p2024_04 → payment_p2024_04
- rental → rental
- payment_p2022_12 → payment_p2022_12
- customer → customer
- payment_p2025_10 → payment_p2025_10
- payment_p2025_12 → payment_p2025_12
- payment_p2023_01 → payment_p2023_01
- payment_p2024_08 → payment_p2024_08
- payment_p2024_11 → payment_p2024_11
- payment_p2022_08 → payment_p2022_08
- address → address
- payment_p2023_12 → payment_p2023_12

### ForeignKey

_37 `ForeignKey` relationships compiled — diagram omitted, too large to render usefully. First 15 shown below; every object's own detail page (linked) lists its full relationship set._

- rental → customer
- payment_p2022_05 → staff
- inventory → film
- payment_p2022_02 → customer
- customer → address
- staff → store
- film_embedding → film
- payment_p2022_01 → customer
- payment_p2022_05 → rental
- staff → address
- rental → staff
- film_actor → film
- rental → inventory
- city → country
- payment_p2022_02 → rental

### OwnedBy

```mermaid
graph TD
    nd2432ec56aef53ae92805539b5d39870["unknown"]
    n57d3be131d8a5106a1c75085195e17d1["ekos-lakehouse"]
    nd2432ec56aef53ae92805539b5d39870 -->|OwnedBy| n57d3be131d8a5106a1c75085195e17d1
    necb9746efa7a5d6998723f8ae1246031["unknown"]
    necb9746efa7a5d6998723f8ae1246031 -->|OwnedBy| n57d3be131d8a5106a1c75085195e17d1
    nbfeae90c716f5f14872b5a619bfe556b["unknown"]
    nde66b87a2e375a979a0fb0ad0836610f["demo"]
    nbfeae90c716f5f14872b5a619bfe556b -->|OwnedBy| nde66b87a2e375a979a0fb0ad0836610f
    nc2923925c95053a98c1b5590a1384db6["unknown"]
    nc2923925c95053a98c1b5590a1384db6 -->|OwnedBy| n57d3be131d8a5106a1c75085195e17d1
    n020454fab5875ba0b77f48555ed077f6["unknown"]
    n020454fab5875ba0b77f48555ed077f6 -->|OwnedBy| nde66b87a2e375a979a0fb0ad0836610f
    nf3adc78240975ce7af633d9e8d5b4337["unknown"]
    nf3adc78240975ce7af633d9e8d5b4337 -->|OwnedBy| nde66b87a2e375a979a0fb0ad0836610f
```
[OwnedBy Dependency Graph diagram (SVG)](../../architecture/application/dependency-graph-ownedby.svg)

### ReadsFrom

_24 `ReadsFrom` relationships compiled — diagram omitted, too large to render usefully. First 15 shown below; every object's own detail page (linked) lists its full relationship set._

- public.get_customer_balance#0 → film
- pipeline/bronze/public/country/current.sql#0:0 → "iceberg"."bronze_public"."country"
- public.inventory_in_stock#0 → rental
- pipeline/bronze/public/store/current.sql#0:0 → "iceberg"."bronze_public"."store"
- pipeline/bronze/public/address/current.sql#0:0 → "iceberg"."bronze_public"."address"
- pipeline/bronze/public/language/current.sql#0:0 → "iceberg"."bronze_public"."language"
- public.get_customer_balance#1 → rental
- public.get_customer_balance#0 → rental
- pipeline/bronze/public/staff/current.sql#0:0 → "iceberg"."bronze_public"."staff"
- pipeline/bronze/public/city/current.sql#0:0 → "iceberg"."bronze_public"."city"
- pipeline/bronze/public/film_actor/current.sql#0:0 → "iceberg"."bronze_public"."film_actor"
- pipeline/bronze/public/payment/current.sql#0:0 → "iceberg"."bronze_public"."payment"
- public.inventory_held_by_customer#0 → rental
- pipeline/bronze/public/category/current.sql#0:0 → "iceberg"."bronze_public"."category"
- public.inventory_in_stock#3 → inventory

