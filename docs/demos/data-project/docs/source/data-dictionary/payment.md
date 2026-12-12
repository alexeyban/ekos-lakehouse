---
title: "Data dictionary — PAYMENT"
order: 1
ekos_generated: true
ekos_estate_version: 5
doc_id: DM-SRC-DICT
purpose: "Every source column with its business name, meaning and allowed values."
owner: "Data Steward"
status: generated
version: 1.c5181a
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# Data dictionary — PAYMENT

Every column of area **PAYMENT**. Allowed values come from code lists, the application model's yes/no columns, check constraints and references; no value is ever read from a row.

| table | column | type | nullable | logical type | business name | description | allowed values |
|---|---|---|---|---|---|---|---|
| [PAYMENT_P2022_01](../../source/data-model/payment/payment_p2022_01.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_01](../../source/data-model/payment/payment_p2022_01.md) | `customer_id` | integer | no | identifier |  |  | → [CUSTOMER](../../source/data-model/other/customer.md) |
| [PAYMENT_P2022_01](../../source/data-model/payment/payment_p2022_01.md) | `staff_id` | integer | no | identifier |  |  | → [STAFF](../../source/data-model/other/staff.md) |
| [PAYMENT_P2022_01](../../source/data-model/payment/payment_p2022_01.md) | `rental_id` | integer | no | identifier |  |  | → [RENTAL](../../source/data-model/other/rental.md) |
| [PAYMENT_P2022_01](../../source/data-model/payment/payment_p2022_01.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_01](../../source/data-model/payment/payment_p2022_01.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_01](../../source/data-model/payment/payment_p2022_01.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_02](../../source/data-model/payment/payment_p2022_02.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_02](../../source/data-model/payment/payment_p2022_02.md) | `customer_id` | integer | no | identifier |  |  | → [CUSTOMER](../../source/data-model/other/customer.md) |
| [PAYMENT_P2022_02](../../source/data-model/payment/payment_p2022_02.md) | `staff_id` | integer | no | identifier |  |  | → [STAFF](../../source/data-model/other/staff.md) |
| [PAYMENT_P2022_02](../../source/data-model/payment/payment_p2022_02.md) | `rental_id` | integer | no | identifier |  |  | → [RENTAL](../../source/data-model/other/rental.md) |
| [PAYMENT_P2022_02](../../source/data-model/payment/payment_p2022_02.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_02](../../source/data-model/payment/payment_p2022_02.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_02](../../source/data-model/payment/payment_p2022_02.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_03](../../source/data-model/payment/payment_p2022_03.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_03](../../source/data-model/payment/payment_p2022_03.md) | `customer_id` | integer | no | identifier |  |  | → [CUSTOMER](../../source/data-model/other/customer.md) |
| [PAYMENT_P2022_03](../../source/data-model/payment/payment_p2022_03.md) | `staff_id` | integer | no | identifier |  |  | → [STAFF](../../source/data-model/other/staff.md) |
| [PAYMENT_P2022_03](../../source/data-model/payment/payment_p2022_03.md) | `rental_id` | integer | no | identifier |  |  | → [RENTAL](../../source/data-model/other/rental.md) |
| [PAYMENT_P2022_03](../../source/data-model/payment/payment_p2022_03.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_03](../../source/data-model/payment/payment_p2022_03.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_03](../../source/data-model/payment/payment_p2022_03.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_04](../../source/data-model/payment/payment_p2022_04.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_04](../../source/data-model/payment/payment_p2022_04.md) | `customer_id` | integer | no | identifier |  |  | → [CUSTOMER](../../source/data-model/other/customer.md) |
| [PAYMENT_P2022_04](../../source/data-model/payment/payment_p2022_04.md) | `staff_id` | integer | no | identifier |  |  | → [STAFF](../../source/data-model/other/staff.md) |
| [PAYMENT_P2022_04](../../source/data-model/payment/payment_p2022_04.md) | `rental_id` | integer | no | identifier |  |  | → [RENTAL](../../source/data-model/other/rental.md) |
| [PAYMENT_P2022_04](../../source/data-model/payment/payment_p2022_04.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_04](../../source/data-model/payment/payment_p2022_04.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_04](../../source/data-model/payment/payment_p2022_04.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_05](../../source/data-model/payment/payment_p2022_05.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_05](../../source/data-model/payment/payment_p2022_05.md) | `customer_id` | integer | no | identifier |  |  | → [CUSTOMER](../../source/data-model/other/customer.md) |
| [PAYMENT_P2022_05](../../source/data-model/payment/payment_p2022_05.md) | `staff_id` | integer | no | identifier |  |  | → [STAFF](../../source/data-model/other/staff.md) |
| [PAYMENT_P2022_05](../../source/data-model/payment/payment_p2022_05.md) | `rental_id` | integer | no | identifier |  |  | → [RENTAL](../../source/data-model/other/rental.md) |
| [PAYMENT_P2022_05](../../source/data-model/payment/payment_p2022_05.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_05](../../source/data-model/payment/payment_p2022_05.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_05](../../source/data-model/payment/payment_p2022_05.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_06](../../source/data-model/payment/payment_p2022_06.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_06](../../source/data-model/payment/payment_p2022_06.md) | `customer_id` | integer | no | identifier |  |  | → [CUSTOMER](../../source/data-model/other/customer.md) |
| [PAYMENT_P2022_06](../../source/data-model/payment/payment_p2022_06.md) | `staff_id` | integer | no | identifier |  |  | → [STAFF](../../source/data-model/other/staff.md) |
| [PAYMENT_P2022_06](../../source/data-model/payment/payment_p2022_06.md) | `rental_id` | integer | no | identifier |  |  | → [RENTAL](../../source/data-model/other/rental.md) |
| [PAYMENT_P2022_06](../../source/data-model/payment/payment_p2022_06.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_06](../../source/data-model/payment/payment_p2022_06.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_06](../../source/data-model/payment/payment_p2022_06.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_07](../../source/data-model/payment/payment_p2022_07.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_07](../../source/data-model/payment/payment_p2022_07.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_07](../../source/data-model/payment/payment_p2022_07.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_07](../../source/data-model/payment/payment_p2022_07.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_07](../../source/data-model/payment/payment_p2022_07.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_07](../../source/data-model/payment/payment_p2022_07.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_07](../../source/data-model/payment/payment_p2022_07.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_08](../../source/data-model/payment/payment_p2022_08.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_08](../../source/data-model/payment/payment_p2022_08.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_08](../../source/data-model/payment/payment_p2022_08.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_08](../../source/data-model/payment/payment_p2022_08.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_08](../../source/data-model/payment/payment_p2022_08.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_08](../../source/data-model/payment/payment_p2022_08.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_08](../../source/data-model/payment/payment_p2022_08.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_09](../../source/data-model/payment/payment_p2022_09.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_09](../../source/data-model/payment/payment_p2022_09.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_09](../../source/data-model/payment/payment_p2022_09.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_09](../../source/data-model/payment/payment_p2022_09.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_09](../../source/data-model/payment/payment_p2022_09.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_09](../../source/data-model/payment/payment_p2022_09.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_09](../../source/data-model/payment/payment_p2022_09.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_10](../../source/data-model/payment/payment_p2022_10.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_10](../../source/data-model/payment/payment_p2022_10.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_10](../../source/data-model/payment/payment_p2022_10.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_10](../../source/data-model/payment/payment_p2022_10.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_10](../../source/data-model/payment/payment_p2022_10.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_10](../../source/data-model/payment/payment_p2022_10.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_10](../../source/data-model/payment/payment_p2022_10.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_11](../../source/data-model/payment/payment_p2022_11.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_11](../../source/data-model/payment/payment_p2022_11.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_11](../../source/data-model/payment/payment_p2022_11.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_11](../../source/data-model/payment/payment_p2022_11.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_11](../../source/data-model/payment/payment_p2022_11.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_11](../../source/data-model/payment/payment_p2022_11.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_11](../../source/data-model/payment/payment_p2022_11.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2022_12](../../source/data-model/payment/payment_p2022_12.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_12](../../source/data-model/payment/payment_p2022_12.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_12](../../source/data-model/payment/payment_p2022_12.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_12](../../source/data-model/payment/payment_p2022_12.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2022_12](../../source/data-model/payment/payment_p2022_12.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2022_12](../../source/data-model/payment/payment_p2022_12.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2022_12](../../source/data-model/payment/payment_p2022_12.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_01](../../source/data-model/payment/payment_p2023_01.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_01](../../source/data-model/payment/payment_p2023_01.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_01](../../source/data-model/payment/payment_p2023_01.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_01](../../source/data-model/payment/payment_p2023_01.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_01](../../source/data-model/payment/payment_p2023_01.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_01](../../source/data-model/payment/payment_p2023_01.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_01](../../source/data-model/payment/payment_p2023_01.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_02](../../source/data-model/payment/payment_p2023_02.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_02](../../source/data-model/payment/payment_p2023_02.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_02](../../source/data-model/payment/payment_p2023_02.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_02](../../source/data-model/payment/payment_p2023_02.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_02](../../source/data-model/payment/payment_p2023_02.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_02](../../source/data-model/payment/payment_p2023_02.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_02](../../source/data-model/payment/payment_p2023_02.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_03](../../source/data-model/payment/payment_p2023_03.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_03](../../source/data-model/payment/payment_p2023_03.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_03](../../source/data-model/payment/payment_p2023_03.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_03](../../source/data-model/payment/payment_p2023_03.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_03](../../source/data-model/payment/payment_p2023_03.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_03](../../source/data-model/payment/payment_p2023_03.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_03](../../source/data-model/payment/payment_p2023_03.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_04](../../source/data-model/payment/payment_p2023_04.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_04](../../source/data-model/payment/payment_p2023_04.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_04](../../source/data-model/payment/payment_p2023_04.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_04](../../source/data-model/payment/payment_p2023_04.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_04](../../source/data-model/payment/payment_p2023_04.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_04](../../source/data-model/payment/payment_p2023_04.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_04](../../source/data-model/payment/payment_p2023_04.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_05](../../source/data-model/payment/payment_p2023_05.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_05](../../source/data-model/payment/payment_p2023_05.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_05](../../source/data-model/payment/payment_p2023_05.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_05](../../source/data-model/payment/payment_p2023_05.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_05](../../source/data-model/payment/payment_p2023_05.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_05](../../source/data-model/payment/payment_p2023_05.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_05](../../source/data-model/payment/payment_p2023_05.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_06](../../source/data-model/payment/payment_p2023_06.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_06](../../source/data-model/payment/payment_p2023_06.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_06](../../source/data-model/payment/payment_p2023_06.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_06](../../source/data-model/payment/payment_p2023_06.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_06](../../source/data-model/payment/payment_p2023_06.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_06](../../source/data-model/payment/payment_p2023_06.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_06](../../source/data-model/payment/payment_p2023_06.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_07](../../source/data-model/payment/payment_p2023_07.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_07](../../source/data-model/payment/payment_p2023_07.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_07](../../source/data-model/payment/payment_p2023_07.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_07](../../source/data-model/payment/payment_p2023_07.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_07](../../source/data-model/payment/payment_p2023_07.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_07](../../source/data-model/payment/payment_p2023_07.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_07](../../source/data-model/payment/payment_p2023_07.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_08](../../source/data-model/payment/payment_p2023_08.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_08](../../source/data-model/payment/payment_p2023_08.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_08](../../source/data-model/payment/payment_p2023_08.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_08](../../source/data-model/payment/payment_p2023_08.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_08](../../source/data-model/payment/payment_p2023_08.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_08](../../source/data-model/payment/payment_p2023_08.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_08](../../source/data-model/payment/payment_p2023_08.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_09](../../source/data-model/payment/payment_p2023_09.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_09](../../source/data-model/payment/payment_p2023_09.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_09](../../source/data-model/payment/payment_p2023_09.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_09](../../source/data-model/payment/payment_p2023_09.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_09](../../source/data-model/payment/payment_p2023_09.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_09](../../source/data-model/payment/payment_p2023_09.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_09](../../source/data-model/payment/payment_p2023_09.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_10](../../source/data-model/payment/payment_p2023_10.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_10](../../source/data-model/payment/payment_p2023_10.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_10](../../source/data-model/payment/payment_p2023_10.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_10](../../source/data-model/payment/payment_p2023_10.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_10](../../source/data-model/payment/payment_p2023_10.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_10](../../source/data-model/payment/payment_p2023_10.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_10](../../source/data-model/payment/payment_p2023_10.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_11](../../source/data-model/payment/payment_p2023_11.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_11](../../source/data-model/payment/payment_p2023_11.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_11](../../source/data-model/payment/payment_p2023_11.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_11](../../source/data-model/payment/payment_p2023_11.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_11](../../source/data-model/payment/payment_p2023_11.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_11](../../source/data-model/payment/payment_p2023_11.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_11](../../source/data-model/payment/payment_p2023_11.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2023_12](../../source/data-model/payment/payment_p2023_12.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_12](../../source/data-model/payment/payment_p2023_12.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_12](../../source/data-model/payment/payment_p2023_12.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_12](../../source/data-model/payment/payment_p2023_12.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2023_12](../../source/data-model/payment/payment_p2023_12.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2023_12](../../source/data-model/payment/payment_p2023_12.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2023_12](../../source/data-model/payment/payment_p2023_12.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_01](../../source/data-model/payment/payment_p2024_01.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_01](../../source/data-model/payment/payment_p2024_01.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_01](../../source/data-model/payment/payment_p2024_01.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_01](../../source/data-model/payment/payment_p2024_01.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_01](../../source/data-model/payment/payment_p2024_01.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_01](../../source/data-model/payment/payment_p2024_01.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_01](../../source/data-model/payment/payment_p2024_01.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_02](../../source/data-model/payment/payment_p2024_02.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_02](../../source/data-model/payment/payment_p2024_02.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_02](../../source/data-model/payment/payment_p2024_02.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_02](../../source/data-model/payment/payment_p2024_02.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_02](../../source/data-model/payment/payment_p2024_02.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_02](../../source/data-model/payment/payment_p2024_02.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_02](../../source/data-model/payment/payment_p2024_02.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_03](../../source/data-model/payment/payment_p2024_03.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_03](../../source/data-model/payment/payment_p2024_03.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_03](../../source/data-model/payment/payment_p2024_03.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_03](../../source/data-model/payment/payment_p2024_03.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_03](../../source/data-model/payment/payment_p2024_03.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_03](../../source/data-model/payment/payment_p2024_03.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_03](../../source/data-model/payment/payment_p2024_03.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_04](../../source/data-model/payment/payment_p2024_04.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_04](../../source/data-model/payment/payment_p2024_04.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_04](../../source/data-model/payment/payment_p2024_04.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_04](../../source/data-model/payment/payment_p2024_04.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_04](../../source/data-model/payment/payment_p2024_04.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_04](../../source/data-model/payment/payment_p2024_04.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_04](../../source/data-model/payment/payment_p2024_04.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_05](../../source/data-model/payment/payment_p2024_05.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_05](../../source/data-model/payment/payment_p2024_05.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_05](../../source/data-model/payment/payment_p2024_05.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_05](../../source/data-model/payment/payment_p2024_05.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_05](../../source/data-model/payment/payment_p2024_05.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_05](../../source/data-model/payment/payment_p2024_05.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_05](../../source/data-model/payment/payment_p2024_05.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_06](../../source/data-model/payment/payment_p2024_06.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_06](../../source/data-model/payment/payment_p2024_06.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_06](../../source/data-model/payment/payment_p2024_06.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_06](../../source/data-model/payment/payment_p2024_06.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_06](../../source/data-model/payment/payment_p2024_06.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_06](../../source/data-model/payment/payment_p2024_06.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_06](../../source/data-model/payment/payment_p2024_06.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_07](../../source/data-model/payment/payment_p2024_07.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_07](../../source/data-model/payment/payment_p2024_07.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_07](../../source/data-model/payment/payment_p2024_07.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_07](../../source/data-model/payment/payment_p2024_07.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_07](../../source/data-model/payment/payment_p2024_07.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_07](../../source/data-model/payment/payment_p2024_07.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_07](../../source/data-model/payment/payment_p2024_07.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_08](../../source/data-model/payment/payment_p2024_08.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_08](../../source/data-model/payment/payment_p2024_08.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_08](../../source/data-model/payment/payment_p2024_08.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_08](../../source/data-model/payment/payment_p2024_08.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_08](../../source/data-model/payment/payment_p2024_08.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_08](../../source/data-model/payment/payment_p2024_08.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_08](../../source/data-model/payment/payment_p2024_08.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_09](../../source/data-model/payment/payment_p2024_09.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_09](../../source/data-model/payment/payment_p2024_09.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_09](../../source/data-model/payment/payment_p2024_09.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_09](../../source/data-model/payment/payment_p2024_09.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_09](../../source/data-model/payment/payment_p2024_09.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_09](../../source/data-model/payment/payment_p2024_09.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_09](../../source/data-model/payment/payment_p2024_09.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_10](../../source/data-model/payment/payment_p2024_10.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_10](../../source/data-model/payment/payment_p2024_10.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_10](../../source/data-model/payment/payment_p2024_10.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_10](../../source/data-model/payment/payment_p2024_10.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_10](../../source/data-model/payment/payment_p2024_10.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_10](../../source/data-model/payment/payment_p2024_10.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_10](../../source/data-model/payment/payment_p2024_10.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_11](../../source/data-model/payment/payment_p2024_11.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_11](../../source/data-model/payment/payment_p2024_11.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_11](../../source/data-model/payment/payment_p2024_11.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_11](../../source/data-model/payment/payment_p2024_11.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_11](../../source/data-model/payment/payment_p2024_11.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_11](../../source/data-model/payment/payment_p2024_11.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_11](../../source/data-model/payment/payment_p2024_11.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2024_12](../../source/data-model/payment/payment_p2024_12.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_12](../../source/data-model/payment/payment_p2024_12.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_12](../../source/data-model/payment/payment_p2024_12.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_12](../../source/data-model/payment/payment_p2024_12.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2024_12](../../source/data-model/payment/payment_p2024_12.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2024_12](../../source/data-model/payment/payment_p2024_12.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2024_12](../../source/data-model/payment/payment_p2024_12.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_01](../../source/data-model/payment/payment_p2025_01.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_01](../../source/data-model/payment/payment_p2025_01.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_01](../../source/data-model/payment/payment_p2025_01.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_01](../../source/data-model/payment/payment_p2025_01.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_01](../../source/data-model/payment/payment_p2025_01.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_01](../../source/data-model/payment/payment_p2025_01.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_01](../../source/data-model/payment/payment_p2025_01.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_02](../../source/data-model/payment/payment_p2025_02.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_02](../../source/data-model/payment/payment_p2025_02.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_02](../../source/data-model/payment/payment_p2025_02.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_02](../../source/data-model/payment/payment_p2025_02.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_02](../../source/data-model/payment/payment_p2025_02.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_02](../../source/data-model/payment/payment_p2025_02.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_02](../../source/data-model/payment/payment_p2025_02.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_03](../../source/data-model/payment/payment_p2025_03.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_03](../../source/data-model/payment/payment_p2025_03.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_03](../../source/data-model/payment/payment_p2025_03.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_03](../../source/data-model/payment/payment_p2025_03.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_03](../../source/data-model/payment/payment_p2025_03.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_03](../../source/data-model/payment/payment_p2025_03.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_03](../../source/data-model/payment/payment_p2025_03.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_04](../../source/data-model/payment/payment_p2025_04.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_04](../../source/data-model/payment/payment_p2025_04.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_04](../../source/data-model/payment/payment_p2025_04.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_04](../../source/data-model/payment/payment_p2025_04.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_04](../../source/data-model/payment/payment_p2025_04.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_04](../../source/data-model/payment/payment_p2025_04.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_04](../../source/data-model/payment/payment_p2025_04.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_05](../../source/data-model/payment/payment_p2025_05.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_05](../../source/data-model/payment/payment_p2025_05.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_05](../../source/data-model/payment/payment_p2025_05.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_05](../../source/data-model/payment/payment_p2025_05.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_05](../../source/data-model/payment/payment_p2025_05.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_05](../../source/data-model/payment/payment_p2025_05.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_05](../../source/data-model/payment/payment_p2025_05.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_06](../../source/data-model/payment/payment_p2025_06.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_06](../../source/data-model/payment/payment_p2025_06.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_06](../../source/data-model/payment/payment_p2025_06.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_06](../../source/data-model/payment/payment_p2025_06.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_06](../../source/data-model/payment/payment_p2025_06.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_06](../../source/data-model/payment/payment_p2025_06.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_06](../../source/data-model/payment/payment_p2025_06.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_07](../../source/data-model/payment/payment_p2025_07.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_07](../../source/data-model/payment/payment_p2025_07.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_07](../../source/data-model/payment/payment_p2025_07.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_07](../../source/data-model/payment/payment_p2025_07.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_07](../../source/data-model/payment/payment_p2025_07.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_07](../../source/data-model/payment/payment_p2025_07.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_07](../../source/data-model/payment/payment_p2025_07.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_08](../../source/data-model/payment/payment_p2025_08.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_08](../../source/data-model/payment/payment_p2025_08.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_08](../../source/data-model/payment/payment_p2025_08.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_08](../../source/data-model/payment/payment_p2025_08.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_08](../../source/data-model/payment/payment_p2025_08.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_08](../../source/data-model/payment/payment_p2025_08.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_08](../../source/data-model/payment/payment_p2025_08.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_09](../../source/data-model/payment/payment_p2025_09.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_09](../../source/data-model/payment/payment_p2025_09.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_09](../../source/data-model/payment/payment_p2025_09.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_09](../../source/data-model/payment/payment_p2025_09.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_09](../../source/data-model/payment/payment_p2025_09.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_09](../../source/data-model/payment/payment_p2025_09.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_09](../../source/data-model/payment/payment_p2025_09.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_10](../../source/data-model/payment/payment_p2025_10.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_10](../../source/data-model/payment/payment_p2025_10.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_10](../../source/data-model/payment/payment_p2025_10.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_10](../../source/data-model/payment/payment_p2025_10.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_10](../../source/data-model/payment/payment_p2025_10.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_10](../../source/data-model/payment/payment_p2025_10.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_10](../../source/data-model/payment/payment_p2025_10.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_11](../../source/data-model/payment/payment_p2025_11.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_11](../../source/data-model/payment/payment_p2025_11.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_11](../../source/data-model/payment/payment_p2025_11.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_11](../../source/data-model/payment/payment_p2025_11.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_11](../../source/data-model/payment/payment_p2025_11.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_11](../../source/data-model/payment/payment_p2025_11.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_11](../../source/data-model/payment/payment_p2025_11.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2025_12](../../source/data-model/payment/payment_p2025_12.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_12](../../source/data-model/payment/payment_p2025_12.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_12](../../source/data-model/payment/payment_p2025_12.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_12](../../source/data-model/payment/payment_p2025_12.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2025_12](../../source/data-model/payment/payment_p2025_12.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2025_12](../../source/data-model/payment/payment_p2025_12.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2025_12](../../source/data-model/payment/payment_p2025_12.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2026_01](../../source/data-model/payment/payment_p2026_01.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_01](../../source/data-model/payment/payment_p2026_01.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_01](../../source/data-model/payment/payment_p2026_01.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_01](../../source/data-model/payment/payment_p2026_01.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_01](../../source/data-model/payment/payment_p2026_01.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2026_01](../../source/data-model/payment/payment_p2026_01.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2026_01](../../source/data-model/payment/payment_p2026_01.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2026_02](../../source/data-model/payment/payment_p2026_02.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_02](../../source/data-model/payment/payment_p2026_02.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_02](../../source/data-model/payment/payment_p2026_02.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_02](../../source/data-model/payment/payment_p2026_02.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_02](../../source/data-model/payment/payment_p2026_02.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2026_02](../../source/data-model/payment/payment_p2026_02.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2026_02](../../source/data-model/payment/payment_p2026_02.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2026_03](../../source/data-model/payment/payment_p2026_03.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_03](../../source/data-model/payment/payment_p2026_03.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_03](../../source/data-model/payment/payment_p2026_03.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_03](../../source/data-model/payment/payment_p2026_03.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_03](../../source/data-model/payment/payment_p2026_03.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2026_03](../../source/data-model/payment/payment_p2026_03.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2026_03](../../source/data-model/payment/payment_p2026_03.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2026_04](../../source/data-model/payment/payment_p2026_04.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_04](../../source/data-model/payment/payment_p2026_04.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_04](../../source/data-model/payment/payment_p2026_04.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_04](../../source/data-model/payment/payment_p2026_04.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_04](../../source/data-model/payment/payment_p2026_04.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2026_04](../../source/data-model/payment/payment_p2026_04.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2026_04](../../source/data-model/payment/payment_p2026_04.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2026_05](../../source/data-model/payment/payment_p2026_05.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_05](../../source/data-model/payment/payment_p2026_05.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_05](../../source/data-model/payment/payment_p2026_05.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_05](../../source/data-model/payment/payment_p2026_05.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_05](../../source/data-model/payment/payment_p2026_05.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2026_05](../../source/data-model/payment/payment_p2026_05.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2026_05](../../source/data-model/payment/payment_p2026_05.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2026_06](../../source/data-model/payment/payment_p2026_06.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_06](../../source/data-model/payment/payment_p2026_06.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_06](../../source/data-model/payment/payment_p2026_06.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_06](../../source/data-model/payment/payment_p2026_06.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_06](../../source/data-model/payment/payment_p2026_06.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2026_06](../../source/data-model/payment/payment_p2026_06.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2026_06](../../source/data-model/payment/payment_p2026_06.md) | `uuid` | uuid | no | other |  |  |  |
| [PAYMENT_P2026_07](../../source/data-model/payment/payment_p2026_07.md) | `payment_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_07](../../source/data-model/payment/payment_p2026_07.md) | `customer_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_07](../../source/data-model/payment/payment_p2026_07.md) | `staff_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_07](../../source/data-model/payment/payment_p2026_07.md) | `rental_id` | integer | no | identifier |  |  |  |
| [PAYMENT_P2026_07](../../source/data-model/payment/payment_p2026_07.md) | `amount` | numeric(5,2) | no | amount |  |  |  |
| [PAYMENT_P2026_07](../../source/data-model/payment/payment_p2026_07.md) | `payment_date` | timestamp with time zone | no | identifier |  |  |  |
| [PAYMENT_P2026_07](../../source/data-model/payment/payment_p2026_07.md) | `uuid` | uuid | no | other |  |  |  |
