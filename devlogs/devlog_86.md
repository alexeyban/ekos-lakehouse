# Devlog 86 — policies enforced: row filters and masks at the SQL endpoint, Superset as the person's role, Superset roles from grants (EKOS RFC 0318 P6.17/P6.18, RFC 0320 P7.15)

**Date:** 2026-12-24
**Branch:** main

## Summary

The catalog's approved policies are now applied. EKOS compiles them with its labels (EKOS 33530560/f99721bd);
`lakehouse policies compile` names their tables as the lake serves them; the SQL endpoint applies, per role, the row
filter and the masks inside the scan, with labelled columns `null` unless granted. Superset reads the endpoint as the
signed-in person's role (ekos-superset `endpoint_user`), and `lakehouse dashboards access` keeps one Superset role per
granted group, putting back drift. On a scratch copy of the native Dolibarr estate the same masked column was a hash
for an analyst and clear for a steward, at the endpoint and in Superset alike, which is RFC 0320's exit for P7.15.

---

## What was built

| Part | Does |
| --- | --- |
| `crates/lake-endpoint/src/policy.rs` | `Policies` (the file; read at start, reloaded with the table list, a bad reload keeps the last), `GuardedNamespace` (wraps each role's schema), `GuardedTable` (scan: `FilterExec` for the row filter, `ProjectionExec` with each masked column's expression in its place, cast to the declared type; no filter pushed below) |
| `[endpoint] policies` (lake-client config) | the file; unset: nothing changes |
| `crates/lakehouse-ext/src/policies.rs` + `lakehouse policies compile` (class write) | `endpoint_name`: bronze `<ns>.<t>`, silver `<silver schema>.<model>`, gold `<gold schema>.<mart>`; a table not in the lake is listed, never guessed |
| `crates/lakehouse-ext/src/superset_access.rs` + `lakehouse dashboards access` (class external) | `ekos:<group>` roles: `database_access` on the endpoint connection, `datasource_access` on the datasets the group's grants reach; drift put back; a role no grant names emptied; `superset-endpoint-database-id`, `superset-access` |
| dependencies | `ekos-read` (the catalog), `ekos-govern` in the endpoint (`compile::resolve`, the one rule) |

## Live (scratch copy of ndemo; Lakekeeper + RustFS; Superset 6.1.0 in proxy mode)

- Policies by test persons in the scratch ledger: a domain owner wrote two, `test-ann` could not approve her own,
  `test-lee` approved both. Compiled: 2 grants, 567 labelled columns in 200 tables; 100 lake tables in the endpoint's
  file.
- Endpoint, `doli_dolibarr.llx_societe`: `u_bi` (no grant) got email and phone `null` over all 277 rows; `u_analysts`
  got only the 161 customers (`client = 1`), email hashed, phone partial; `u_stewards` got email in clear
  (`ttt@ttt.com` for row 7), phone `null`; a `WHERE email LIKE '%@%'` found 0 rows for analysts.
- Superset (`/api/v1/chart/data` on a dataset of the endpoint connection): `test-analyst` (role `ekos:analysts`)
  got the hash and 161 rows; `test-steward` got the clear address and 277 rows.
- `dashboards access`: two roles created with 2 permissions each; a second run changed nothing; a dataset
  permission removed by hand was put back.
- Cleaned up: the Superset test users, roles, connection and dataset removed; the endpoint, Superset and the
  equivalence stack stopped.

## Knowledge Captured

- A mask must keep a missing value missing: `concat(NULL, '***')` is `'***'`. Found live, fixed with a `CASE`.
- A masked column's expression type depends on the session (`VARCHAR` → `Utf8View` in a plain context): cast the
  physical expression to the type the table declares, or a filter on it fails at run time.
- DataFusion 54 `TableProvider` and `SchemaProvider` have no `as_any`.
- Flask-AppBuilder's `POST /api/v1/security/roles/<id>/permissions` sets the role's permissions to the list sent.

## Files Changed

| File | Change summary |
| --- | --- |
| `crates/lake-endpoint/src/{policy,policy_tests}.rs`, `server.rs`, `system.rs`, `lib.rs`, `Cargo.toml` | enforcement |
| `crates/lake-client/src/config.rs` | `[endpoint] policies` |
| `crates/lakehouse-ext/src/{policies,superset_access}.rs`, `lib.rs`, `dashboards.rs`, `Cargo.toml`, `Cargo.lock` | compile, access |
| `docs/sql-endpoint.md` | policies |
