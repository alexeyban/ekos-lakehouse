---
title: "architecture/application/SequenceDiagrams.md"
order: 50
ekos_generated: true
doc_id: SA-C4-3
purpose: "The components of the platform and the application code, and their responsibilities."
owner: "Solution Architect"
status: generated
version: 1.2cab11
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---
# Sequence Diagrams

## Data-Flow Sequences

_Rendered from Transformation IR `FeedsInto` edges — a data-flow sequence between compiled pipeline steps, not a code call sequence._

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

## pipeline/bronze/public/film/load.sql#0

```mermaid
sequenceDiagram
    participant n7d36b18fc5ce5810aa37a02e419d643f as "pipeline/bronze/public/film/load.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film/maintenance.sql#0

```mermaid
sequenceDiagram
    participant n73b04e6a83b1579999518cbb229094b7 as "pipeline/bronze/public/film/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film/maintenance.sql#1

```mermaid
sequenceDiagram
    participant ndfdf86818e7c5777a889b87f986920d6 as "pipeline/bronze/public/film/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film/maintenance.sql#2

```mermaid
sequenceDiagram
    participant nb26073d477a05f1bb9942f496e8e1030 as "pipeline/bronze/public/film/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_actor/current.sql#0

```mermaid
sequenceDiagram
    participant n4dc813094eb15089bbc14d131f200cb6 as "pipeline/bronze/public/film_actor/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_actor/maintenance.sql#0

```mermaid
sequenceDiagram
    participant n43b2d18cded656e6a0e34f4c4729313d as "pipeline/bronze/public/film_actor/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_actor/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n398891c7bafc51ffb0032bf114ca5124 as "pipeline/bronze/public/film_actor/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_actor/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n7993d4e2805c5bfd912de46bfc9c54c9 as "pipeline/bronze/public/film_actor/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_category/current.sql#0

```mermaid
sequenceDiagram
    participant n88864a87428a5ac88adb41587de1feb3 as "pipeline/bronze/public/film_category/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_category/maintenance.sql#0

```mermaid
sequenceDiagram
    participant ne75db5b6a1ec506e84433d55c792a862 as "pipeline/bronze/public/film_category/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_category/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n2a3221355bca5971a77dbfc02672594b as "pipeline/bronze/public/film_category/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_category/maintenance.sql#2

```mermaid
sequenceDiagram
    participant nd1d37a56cee05820b559e01b0f53f6e9 as "pipeline/bronze/public/film_category/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_embedding/current.sql#0

```mermaid
sequenceDiagram
    participant n9ea50efc9f2d5609ab17e3b8749141ff as "pipeline/bronze/public/film_embedding/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_embedding/maintenance.sql#0

```mermaid
sequenceDiagram
    participant n8d7f81cf4aad5531bcd79027b7a66e28 as "pipeline/bronze/public/film_embedding/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_embedding/maintenance.sql#1

```mermaid
sequenceDiagram
    participant nf7dfb80975365001800f2d2445de98b1 as "pipeline/bronze/public/film_embedding/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/film_embedding/maintenance.sql#2

```mermaid
sequenceDiagram
    participant nfb4ea43d7d9a58b08112a0cbf3c4c98d as "pipeline/bronze/public/film_embedding/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/inventory/current.sql#0

```mermaid
sequenceDiagram
    participant nb5e1141077535b19a0c28de322a62c4f as "pipeline/bronze/public/inventory/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/inventory/maintenance.sql#0

```mermaid
sequenceDiagram
    participant nb7ba37edb7c0570cb984788778a7b803 as "pipeline/bronze/public/inventory/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/inventory/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n3b8cb35ef10f5f8c9a00a3db3b52d812 as "pipeline/bronze/public/inventory/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/inventory/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n76457d6ba38c59699652a65683adf32f as "pipeline/bronze/public/inventory/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/language/current.sql#0

```mermaid
sequenceDiagram
    participant ne264bc8f6d8e5d099b702411d2a009cb as "pipeline/bronze/public/language/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/language/maintenance.sql#0

```mermaid
sequenceDiagram
    participant n7eafc1f86eb956bea2b2fb3d990d11e9 as "pipeline/bronze/public/language/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/language/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n577945c96d315369b666cd0586bf1911 as "pipeline/bronze/public/language/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/language/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n003ee49fd5e859f097812a0d1c67f62b as "pipeline/bronze/public/language/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/payment/current.sql#0

```mermaid
sequenceDiagram
    participant na53f5d63d3f45e47bbbe4671ef27db91 as "pipeline/bronze/public/payment/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/payment/maintenance.sql#0

```mermaid
sequenceDiagram
    participant n7f9306b096715191a98a197cac4c1d99 as "pipeline/bronze/public/payment/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/payment/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n3ffbafa217815f07bf2536cd2b8b89b3 as "pipeline/bronze/public/payment/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/payment/maintenance.sql#2

```mermaid
sequenceDiagram
    participant n5901d5dc45ea5f9bbbe434036629d88b as "pipeline/bronze/public/payment/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/rental/create.sql#0

```mermaid
sequenceDiagram
    participant n7fa7ece2834a521c99f8d7cac28602e0 as "pipeline/bronze/public/rental/create.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/rental/current.sql#0

```mermaid
sequenceDiagram
    participant n2647f85c85ed553fa45c58e0d8c43b07 as "pipeline/bronze/public/rental/current.sql#0:1"
    participant nba0573f37a6455d38295736ff50d11f7 as "pipeline/bronze/public/rental/current.sql#0:0"
    nba0573f37a6455d38295736ff50d11f7->>n2647f85c85ed553fa45c58e0d8c43b07: Filter
```

## pipeline/bronze/public/rental/load.sql#0

```mermaid
sequenceDiagram
    participant n8764ac39331158e7aecd176957aafcc8 as "pipeline/bronze/public/rental/load.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/rental/maintenance.sql#0

```mermaid
sequenceDiagram
    participant nd1e692b917ff586db328919da997bc92 as "pipeline/bronze/public/rental/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/rental/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n434c16e5f58e5e6882a71aed08e838fd as "pipeline/bronze/public/rental/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/rental/maintenance.sql#2

```mermaid
sequenceDiagram
    participant nd2731a1aa0cb5db6a16b7658ae197a18 as "pipeline/bronze/public/rental/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/rental/watermark.sql#0

```mermaid
sequenceDiagram
    participant n466574ece3de51e1a9482c5612ec386c as "pipeline/bronze/public/rental/watermark.sql#0:2"
    participant n47c82868f3ab522aa09a356ef209b5bf as "pipeline/bronze/public/rental/watermark.sql#0:0"
    participant nb0702214455f5a5798bf9b714036722f as "pipeline/bronze/public/rental/watermark.sql#0:1"
    n47c82868f3ab522aa09a356ef209b5bf->>nb0702214455f5a5798bf9b714036722f: Filter
    nb0702214455f5a5798bf9b714036722f->>n466574ece3de51e1a9482c5612ec386c: Calculate
```

## pipeline/bronze/public/staff/current.sql#0

```mermaid
sequenceDiagram
    participant nbaa9dd8da0fa5a54bf82dad59eefd763 as "pipeline/bronze/public/staff/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/staff/maintenance.sql#0

```mermaid
sequenceDiagram
    participant ncd4af08221035f48a38948444fbe72d0 as "pipeline/bronze/public/staff/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/staff/maintenance.sql#1

```mermaid
sequenceDiagram
    participant nbf89eb22388459739e30a60f0326c354 as "pipeline/bronze/public/staff/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/staff/maintenance.sql#2

```mermaid
sequenceDiagram
    participant na48a8a5a50655e77a9b945f4153a3157 as "pipeline/bronze/public/staff/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/store/current.sql#0

```mermaid
sequenceDiagram
    participant n96f4f07691b05712aa613ba43ce0dbbe as "pipeline/bronze/public/store/current.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/store/maintenance.sql#0

```mermaid
sequenceDiagram
    participant n51d660db0dfc50ef96f1ab99d20f28a9 as "pipeline/bronze/public/store/maintenance.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/store/maintenance.sql#1

```mermaid
sequenceDiagram
    participant n99961c06d3dc5f6d871f245d0fa4d8bd as "pipeline/bronze/public/store/maintenance.sql#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/bronze/public/store/maintenance.sql#2

```mermaid
sequenceDiagram
    participant ndae50139b5ad580fa8f2186da0e094c2 as "pipeline/bronze/public/store/maintenance.sql#2:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/macros/generate_schema_name.sql#0

```mermaid
sequenceDiagram
    participant naa7d0d458725522093136980ec836dde as "pipeline/dbt/macros/generate_schema_name.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/gold/gold__rentals_by_customer_month.sql#0

```mermaid
sequenceDiagram
    participant na7a8c14f8b485dbb8b661ef38adcfc57 as "pipeline/dbt/models/gold/gold__rentals_by_customer_month.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/gold/gold__revenue_by_customer_month.sql#0

```mermaid
sequenceDiagram
    participant nb3aafc21d694551aa3667092d2162753 as "pipeline/dbt/models/gold/gold__revenue_by_customer_month.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__actor.sql#0

```mermaid
sequenceDiagram
    participant ncfb17fe0f9925619867bd732f4a9ce08 as "pipeline/dbt/models/silver/public/public__actor.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__address.sql#0

```mermaid
sequenceDiagram
    participant n0bce83e3ea4255fdbfbb0caf334c61db as "pipeline/dbt/models/silver/public/public__address.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__category.sql#0

```mermaid
sequenceDiagram
    participant n52e506f1958f51789f3837191d0117f6 as "pipeline/dbt/models/silver/public/public__category.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__city.sql#0

```mermaid
sequenceDiagram
    participant ne4fb27e1b3c75eceb719abcc603d733e as "pipeline/dbt/models/silver/public/public__city.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__country.sql#0

```mermaid
sequenceDiagram
    participant nf2ff8e398669532b805f4be25c0883db as "pipeline/dbt/models/silver/public/public__country.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__customer.sql#0

```mermaid
sequenceDiagram
    participant n6f8de50cd1d55ec0b785291bd3aa2705 as "pipeline/dbt/models/silver/public/public__customer.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__film.sql#0

```mermaid
sequenceDiagram
    participant n3ddb2312aa2358eeb79f36169fefa85d as "pipeline/dbt/models/silver/public/public__film.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__film_actor.sql#0

```mermaid
sequenceDiagram
    participant nbd5d2b00f70c52889592b0fef7b50f4c as "pipeline/dbt/models/silver/public/public__film_actor.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__film_category.sql#0

```mermaid
sequenceDiagram
    participant n9420f972126d5e7ea0002e178cc27921 as "pipeline/dbt/models/silver/public/public__film_category.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__film_embedding.sql#0

```mermaid
sequenceDiagram
    participant nb05c5b1bc3c5577c9e54bc47b7cd217e as "pipeline/dbt/models/silver/public/public__film_embedding.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__inventory.sql#0

```mermaid
sequenceDiagram
    participant na2442eb078e054e3b22438905533f79c as "pipeline/dbt/models/silver/public/public__inventory.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__language.sql#0

```mermaid
sequenceDiagram
    participant nf118d8096b0a519b959f60b8e4b5316b as "pipeline/dbt/models/silver/public/public__language.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__payment.sql#0

```mermaid
sequenceDiagram
    participant n5c709692e6f95dfa8acff17fe2cfdc16 as "pipeline/dbt/models/silver/public/public__payment.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__rental.sql#0

```mermaid
sequenceDiagram
    participant n2999186891aa59ac985bfce5c7459d7a as "pipeline/dbt/models/silver/public/public__rental.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__staff.sql#0

```mermaid
sequenceDiagram
    participant nd5fc3cc20cfc5f91a97b9aa936aa7261 as "pipeline/dbt/models/silver/public/public__staff.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/models/silver/public/public__store.sql#0

```mermaid
sequenceDiagram
    participant neae724744ee756d6bc1611c991a285e7 as "pipeline/dbt/models/silver/public/public__store.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/tests/generic/ekos_unique_combination.sql#0

```mermaid
sequenceDiagram
    participant n3ff656df0718575a933c29738561738c as "pipeline/dbt/tests/generic/ekos_unique_combination.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/tests/gold/gold__rentals_by_customer_month__rentals_reconciles.sql#0

```mermaid
sequenceDiagram
    participant nbe6272776e475d0fa857369b4ee234f4 as "pipeline/dbt/tests/gold/gold__rentals_by_customer_month__rentals_reconciles.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/tests/gold/gold__revenue_by_customer_month__payments_reconciles.sql#0

```mermaid
sequenceDiagram
    participant n13c0b2a642135d24842486e6fbcca301 as "pipeline/dbt/tests/gold/gold__revenue_by_customer_month__payments_reconciles.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline/dbt/tests/gold/gold__revenue_by_customer_month__revenue_reconciles.sql#0

```mermaid
sequenceDiagram
    participant na3da5b54af3c54fab63f7204e735c5a8 as "pipeline/dbt/tests/gold/gold__revenue_by_customer_month__revenue_reconciles.sql#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline:dagster/definitions.py#0

```mermaid
sequenceDiagram
    participant n74fc6ee7f3535c1b8c01f216cc066749 as "pipeline:dagster/definitions.py#0:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

## pipeline:dagster/definitions.py#1

```mermaid
sequenceDiagram
    participant naf3b1596436354c59f345337242f0db4 as "pipeline:dagster/definitions.py#1:0"
```

_(1 step — no `FeedsInto` edges compiled for this pipeline)_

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

