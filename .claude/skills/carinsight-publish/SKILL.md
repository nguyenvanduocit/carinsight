---
name: carinsight-publish
description: "Publish a validated dashboard or vehicle profile, verify server assignment and manage upload grants. Publish profile và cấp quyền đồng bộ."
---

# Publish and verify an assignment

Review `docs/cloud.md`, `crates/car-worker/src/profiles.rs` and the API examples in `scripts/worker-smoke.sh`. Do not run that test suite on a live service.

1. Confirm the intended trusted HTTPS origin, vehicle alias, profile ID and scope. Use the owner's local credentials without printing them, putting them in command arguments, or forwarding them through redirects. Keep VIN-bearing URLs out of logs. Reject synthetic assignments for production.
2. Run the local profile and layout checks. Compare the previous assignment and the entire new VIN list. Removing a VIN can affect other cars. Save a private rollback copy and surface conflicts. Distinguish user authorization to publish from authorization to grant uploads.
3. When authorized, send the validated JSON once to `POST /v1/profiles` with PROFILE_TOKEN. Expect 201 and the server-assigned version. On a timeout read back first. On conflict inspect the other assignment. Do not overwrite or automatically retry.
4. With APP_TOKEN verify `GET /v1/profiles/match?vin=…` locally for each intended car. Compare ID, version and content. Distinguish a server match from activation on the phone. Active trips retain the previous profile until idle.
5. Only for an explicitly requested grant or revocation, use PROFILE_TOKEN with PUT or DELETE on `/v1/grants/{vin}` and check `GET /v1/grants` privately. Never list unrelated vehicles in chat.

Report the redacted assignment, version, grant state if checked and activation evidence. If rollback is requested review the previous content as a new publication.
