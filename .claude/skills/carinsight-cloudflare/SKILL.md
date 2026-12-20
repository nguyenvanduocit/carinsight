---
name: carinsight-cloudflare
description: "Set up or update a personal CarInsight Cloudflare Worker with R2, Durable Objects and secrets. Triển khai server riêng lên Cloudflare."
---

# Deploy a personal Worker

Read `docs/cloud.md`, `crates/car-worker/wrangler.toml` and `scripts/worker-smoke.sh`. Distinguish a new deployment from an update. Check local Wrangler authentication, intended account, Worker name, R2 bucket, Rust WASM target and worker-build. Resolve current syntax using the installed Wrangler help. Do not expose credentials or account IDs.

## Prepare and test

- Keep personal configuration ignored. A local config beside wrangler.toml can preserve relative build paths. Pass it explicitly to Wrangler for every remote operation. Retain TRIPS, CAR_STATE, PROFILES and all migration tags. Check existing bindings and deployment history before updates. Never reuse someone else's storage or change an existing bucket silently.
- Run `scripts/worker-smoke.sh local` from the root. This writes disposable test records. Never run that suite against production. From the Worker directory inspect a Wrangler dry run and bindings. Summarize the target, proposed resource creation, possible charges and rollback plan.
- Proceed only with authorization covering the account, deployment and any new resources. For advice or a dry run stop here.

## Execute and verify

Create a missing authorized R2 bucket. For a new installation generate distinct random APP_TOKEN, READ_TOKEN and PROFILE_TOKEN values in a trusted local secret store. Use Wrangler secret input without command-line values or logging. Stage secrets with the first deployment when supported. Leave legacy settings unset. On updates preserve secrets unless rotation was requested. Deploy with Wrangler and the reviewed config. If interrupted inspect current resources before retrying.

Record the resulting HTTPS origin and revision. Check that a protected read without credentials is rejected, then use an authenticated read-only MCP tool listing. Verify R2 binding and both Durable Object classes. A successful deploy alone does not prove telemetry upload. Preserve the previous revision for rollback and never delete stored trips to fix a deploy.

Only the origin and app credential belong in the mobile build. Keep admin and read credentials separate. Hand off to `carinsight-mcp` for agent access or `carinsight-publish` for assignments. Report checks performed and what still needs a real car.
