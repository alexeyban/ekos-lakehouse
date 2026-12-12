---
title: "architecture/application/SequenceDiagrams.md"
order: 50
ekos_generated: true
doc_id: SA-C4-3
purpose: "The components of the platform and the application code, and their responsibilities."
owner: "Solution Architect"
status: generated
version: 2.584d0c
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---
# Sequence Diagrams

## Data-Flow Sequences

_Rendered from Transformation IR `FeedsInto` edges — a data-flow sequence between compiled pipeline steps, not a code call sequence._

96 data-flow sequence(s) are compiled; the 30 with the most steps (at most 25 each) are drawn here. The other 66 are in the ledger: `ekos transformation graph --object <name>` draws any one of them.

## pipeline/bronze/public/actor/current.sql#0

```mermaid
sequenceDiagram
    participant n8bb3e1bb7a17546492b33aed7e9a6fac as "pipeline/bronze/public/actor/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/actor/maintenance.sql#0

```mermaid
sequenceDiagram
    participant nf0262f91cb16504f910ec7acfcf27afc as "pipeline/bronze/public/actor/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/actor/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n34409812fcd05668b4aa13208f9debde as "pipeline/bronze/public/actor/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/actor/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n578c36842fca5ce9a06e280e7383e772 as "pipeline/bronze/public/actor/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/address/current.sql#0

```mermaid
sequenceDiagram
    participant n25b6d04ff0125bfca3b70b8c80193cc4 as "pipeline/bronze/public/address/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/address/maintenance.sql#0

```mermaid
sequenceDiagram
    participant nc02d040d5e3c5460a0a96eba657cb5ab as "pipeline/bronze/public/address/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/address/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n076e7494f6ce5e2f9170747403008efd as "pipeline/bronze/public/address/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/address/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n430c69a2ec9159dba85f19e91eaead1d as "pipeline/bronze/public/address/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/category/current.sql#0

```mermaid
sequenceDiagram
    participant n862f7fb2defc535a8940ef015f10ab85 as "pipeline/bronze/public/category/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/category/maintenance.sql#0

```mermaid
sequenceDiagram
    participant n9d95103a221954ac81e46c014ab4f87d as "pipeline/bronze/public/category/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/category/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n548d51225c55583c950691710cb856f2 as "pipeline/bronze/public/category/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/category/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n2e5e9c2ac2bc59c69f6bbf68559364be as "pipeline/bronze/public/category/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/city/current.sql#0

```mermaid
sequenceDiagram
    participant n61aadad020125d108cf69a637e58c38d as "pipeline/bronze/public/city/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/city/maintenance.sql#0

```mermaid
sequenceDiagram
    participant ne24da7eb841f5e7ab6cacd570c945ea3 as "pipeline/bronze/public/city/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/city/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n08d398c58c635f3f81cdd8d9de8f6c11 as "pipeline/bronze/public/city/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/city/maintenance.sql#2

```mermaid
sequenceDiagram
    participant ncb0c751942a25b469fcd1fbdb4818036 as "pipeline/bronze/public/city/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/country/current.sql#0

```mermaid
sequenceDiagram
    participant n907a3008f13a516483e811c674c36a12 as "pipeline/bronze/public/country/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/country/maintenance.sql#0

```mermaid
sequenceDiagram
    participant nc70b3ca439db50f08016ca6196780734 as "pipeline/bronze/public/country/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/country/maintenance.sql#1

```mermaid
sequenceDiagram
    participant nd7c2e0d1298f5d119a22b9fc8fdfd153 as "pipeline/bronze/public/country/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/country/maintenance.sql#2

```mermaid
sequenceDiagram
    participant ndcc7332e96425b60b52a0c1edd826825 as "pipeline/bronze/public/country/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/customer/create.sql#0

```mermaid
sequenceDiagram
    participant n0bb53b19c2de5283aca29bf1d47bcce0 as "pipeline/bronze/public/customer/create.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/customer/current.sql#0

```mermaid
sequenceDiagram
    participant n47a71871098951609301e70ba93d9393 as "pipeline/bronze/public/customer/current.sql#0:0"
    participant n7283423836d15c05b80f60cd9cca9b34 as "pipeline/bronze/public/customer/current.sql#0:1"
    n47a71871098951609301e70ba93d9393->>n7283423836d15c05b80f60cd9cca9b34: Filter
```

## pipeline/bronze/public/customer/load.sql#0

```mermaid
sequenceDiagram
    participant nf696a633932d52948f366e51fd20f0d4 as "pipeline/bronze/public/customer/load.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/customer/maintenance.sql#0

```mermaid
sequenceDiagram
    participant nb17657e30424581aba045f465bb6c1f9 as "pipeline/bronze/public/customer/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/customer/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n0161dd8514de5425b098bab67706e600 as "pipeline/bronze/public/customer/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/customer/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n03a8bad378055ff6a32df774993e89c5 as "pipeline/bronze/public/customer/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/customer/watermark.sql#0

```mermaid
sequenceDiagram
    participant n3c013bc01f615293b9cf07d8687efdfb as "pipeline/bronze/public/customer/watermark.sql#0:0"
    participant n7dee0ef3e2c55ab48da9a2f494981ceb as "pipeline/bronze/public/customer/watermark.sql#0:1"
    participant nd50b8d99aec85725a878d49628065e99 as "pipeline/bronze/public/customer/watermark.sql#0:2"
    n7dee0ef3e2c55ab48da9a2f494981ceb->>nd50b8d99aec85725a878d49628065e99: Calculate
    n3c013bc01f615293b9cf07d8687efdfb->>n7dee0ef3e2c55ab48da9a2f494981ceb: Filter
```

## pipeline/bronze/public/film/current.sql#0

```mermaid
sequenceDiagram
    participant n4bedb597e5f95f4e953c13c0d44ca68f as "pipeline/bronze/public/film/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/rental/current.sql#0

```mermaid
sequenceDiagram
    participant n2647f85c85ed553fa45c58e0d8c43b07 as "pipeline/bronze/public/rental/current.sql#0:1"
    participant nba0573f37a6455d38295736ff50d11f7 as "pipeline/bronze/public/rental/current.sql#0:0"
    nba0573f37a6455d38295736ff50d11f7->>n2647f85c85ed553fa45c58e0d8c43b07: Filter
```

## pipeline/bronze/public/rental/watermark.sql#0

```mermaid
sequenceDiagram
    participant n466574ece3de51e1a9482c5612ec386c as "pipeline/bronze/public/rental/watermark.sql#0:2"
    participant n47c82868f3ab522aa09a356ef209b5bf as "pipeline/bronze/public/rental/watermark.sql#0:0"
    participant nb0702214455f5a5798bf9b714036722f as "pipeline/bronze/public/rental/watermark.sql#0:1"
    n47c82868f3ab522aa09a356ef209b5bf->>nb0702214455f5a5798bf9b714036722f: Filter
    nb0702214455f5a5798bf9b714036722f->>n466574ece3de51e1a9482c5612ec386c: Calculate
```

## Call Sequences

_Rendered from real `Calls` edges (function/method call graph, RFC 0041) — grouped by the caller's containing module. A genuine code call sequence, distinct from the data-flow sequences above._

### (file unknown)

```mermaid
sequenceDiagram
    participant n29f7df043b3f5dd29e0ea273a323a8ba as "unknown"
    participant n016355e67063543cbbac41917d38a0f1 as "public.last_updated"
    participant n51caf3e756f55ebca125dae5bd205c8c as "unknown"
    participant n16d664ee59175190854fe48319499385 as "unknown"
    participant n1db21308ff2a566da0f9c0a00f1485b6 as "unknown"
    participant nbdaa003dcd355f39a028aecf7839251e as "unknown"
    participant n318b768cd83a5e2dbb74e11ce72d427b as "unknown"
    participant n24d9063517de50eebbd73d11f8963f7b as "unknown"
    participant n201fa6c349a05e7f9413a06007ae19a4 as "unknown"
    participant n980cd6bc7d3258f4ae568384f9f00dcd as "unknown"
    participant n0266ff79e0355befb4412f738fdbf6f1 as "unknown"
    participant n34e1c7987ae457349b744b3137675f03 as "public.film_in_stock"
    participant n8684c44d9c855e5ba0233cdaad0b341b as "public.inventory_in_stock"
    participant n5eb0297a866c517096c309e98f0fa20f as "unknown"
    participant n3315094b46265528b62a748c178e4e8a as "public.rewards_report"
    participant n16aee81b34c75e649d8343ebf6b28f92 as "public.last_day"
    participant n296d284c7fc75a2d9b45650190670132 as "unknown"
    participant nf090762d8c535760a90233448c171d00 as "unknown"
    participant n0ff70bbe8d2553e4bd41e4d63de49bd3 as "unknown"
    participant n8bb858d55cd45b8d85cc418c8c3a0d04 as "unknown"
    participant nf8b3ae45c7465e36887bde19af403fff as "public.film_not_in_stock"
    n29f7df043b3f5dd29e0ea273a323a8ba->>n016355e67063543cbbac41917d38a0f1: calls
    n51caf3e756f55ebca125dae5bd205c8c->>n016355e67063543cbbac41917d38a0f1: calls
    n16d664ee59175190854fe48319499385->>n016355e67063543cbbac41917d38a0f1: calls
    n1db21308ff2a566da0f9c0a00f1485b6->>n016355e67063543cbbac41917d38a0f1: calls
    nbdaa003dcd355f39a028aecf7839251e->>n016355e67063543cbbac41917d38a0f1: calls
    n318b768cd83a5e2dbb74e11ce72d427b->>n016355e67063543cbbac41917d38a0f1: calls
    n24d9063517de50eebbd73d11f8963f7b->>n016355e67063543cbbac41917d38a0f1: calls
    n201fa6c349a05e7f9413a06007ae19a4->>n016355e67063543cbbac41917d38a0f1: calls
    n980cd6bc7d3258f4ae568384f9f00dcd->>n016355e67063543cbbac41917d38a0f1: calls
    n0266ff79e0355befb4412f738fdbf6f1->>n016355e67063543cbbac41917d38a0f1: calls
    n34e1c7987ae457349b744b3137675f03->>n8684c44d9c855e5ba0233cdaad0b341b: calls
    n5eb0297a866c517096c309e98f0fa20f->>n016355e67063543cbbac41917d38a0f1: calls
    n3315094b46265528b62a748c178e4e8a->>n16aee81b34c75e649d8343ebf6b28f92: calls
    n296d284c7fc75a2d9b45650190670132->>n016355e67063543cbbac41917d38a0f1: calls
    nf090762d8c535760a90233448c171d00->>n016355e67063543cbbac41917d38a0f1: calls
    n0ff70bbe8d2553e4bd41e4d63de49bd3->>n016355e67063543cbbac41917d38a0f1: calls
    n8bb858d55cd45b8d85cc418c8c3a0d04->>n016355e67063543cbbac41917d38a0f1: calls
    nf8b3ae45c7465e36887bde19af403fff->>n8684c44d9c855e5ba0233cdaad0b341b: calls
```

