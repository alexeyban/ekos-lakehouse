---
title: "CI/CD"
order: 85
ekos_generated: true
doc_id: OPS-CICD
purpose: "The workflows that build, test and deploy the pipeline."
owner: "Platform Engineer"
status: generated
version: 1.153885
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@1
---

# CI/CD

How a change reaches production. ekos-lakehouse commits generated code to the pipeline repository: safe source changes directly, breaking ones on a branch `ekos/change/<table>/<id>` whose merge is the approval; a gold mart arrives the same way. The orchestrator runs what the main branch holds.

## Workflows in the pipeline repository

_None found: no workflow file in the pipeline repository._

## Promotion

<!-- ekos:manual id="cicd-promotion" -->
_How code moves from development to test to production, and who approves each step._
<!-- /ekos:manual -->
