---
title: "Security"
order: 30
ekos_generated: true
doc_id: SA-SEC
purpose: "Identity and access, secrets, encryption and masking, agent write limits."
owner: "Security Architect"
status: generated
version: 2.fb6817
last_updated: 2026-12-12T06:14:56Z
ledger_commit: 913d3335960f
ekos_docs_profile: data-project@2
---

# Security

How the data product protects its data and credentials. Values are never written here: only the names of the variables that hold them.

## Identity and access

People work through the EKOS console: its sign-in (OIDC, or local sign-in on one machine) and roles (read, write, review, admin) are EKOS's. A merge of a pipeline branch is an approval, so who may merge is set in the Git host.

## Secrets

Configuration names environment variables, never values:

| Secret | Where it is read |
|---|---|
| Source password | `source-password-env` in `[extensions.lakehouse]` |
| Masking key | `EKOS_LH_PII_KEY` |
| Alert webhook (a URL with a token) | `alert-webhook-env` |
| `AWS_ACCESS_KEY_ID` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `AWS_SECRET_ACCESS_KEY` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `CLIENT_SECRET` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `EKOS_LH_PG_PASSWORD` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `EKOS_LH_PII_KEY` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `ORA_PASSWORD` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `PG_PASSWORD` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `POLARIS_BOOTSTRAP_CREDENTIALS` (deployment) | `../deploy/docker-compose.lakehouse.yml` |
| `POSTGRES_PASSWORD` (deployment) | `../deploy/docker-compose.lakehouse.yml` |

## Encryption and masking

0 column(s) are masked in silver as approved (`hmac`: a keyed hash under `EKOS_LH_PII_KEY`; `null`: kept without values). Bronze keeps source values: restrict bronze namespaces to the pipeline's service identities. Classes per column: [data classification](../governance/data-classification.md); personal data: [PII and masking](../governance/pii-and-security.md).

## Agents

AI agents read through EKOS's MCP tools. The review steps — merging a proposal, approving a mart, signing off — are for people: the tools that would do them are not offered to agents, and nothing an agent can call writes to production tables.

<!-- Sections for people to fill in: write between a pair of markers below; the next generation moves the text to its place on the page. -->
<!-- ekos:manual id="security-access" -->
<!-- Identity provider, groups per role, who can read bronze, silver and gold, how access is requested and reviewed. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="security-vault" -->
<!-- Where the secrets are stored (vault, key manager) and how they are rotated. -->
<!-- /ekos:manual -->
<!-- ekos:manual id="security-encryption" -->
<!-- Encryption at rest (object storage, catalog database) and in transit (TLS between services). -->
<!-- /ekos:manual -->
