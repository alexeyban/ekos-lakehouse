---
title: "CI/CD"
order: 85
ekos_generated: true
doc_id: OPS-CICD
purpose: "The workflows that build, test and deploy the pipeline."
owner: "Platform Engineer"
status: generated
version: 2.93dd10
last_updated: 2026-12-12T20:46:37Z
ledger_commit: 7543bb0b8207
ekos_docs_profile: data-project@2
---

# CI/CD

How a change reaches production. ekos-lakehouse commits generated code to the pipeline repository: safe source changes directly, breaking ones on a branch `ekos/change/<table>/<id>` whose merge is the approval; a gold mart arrives the same way. The orchestrator runs what the main branch holds.

## Workflows in the pipeline repository

_None found: no workflow file in the pipeline repository._

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="cicd-promotion" -->
<!-- How code moves from development to test to production, and who approves each step. -->
<!-- /ekos:manual -->
