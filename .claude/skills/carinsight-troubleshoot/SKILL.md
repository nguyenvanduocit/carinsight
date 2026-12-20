---
name: carinsight-troubleshoot
description: "Diagnose missing readings, stale profiles, BLE timeouts, failed Worker sync and iPhone installation issues. Sửa lỗi mất kết nối hoặc thiếu dữ liệu."
---

# Find the first broken boundary

Ask what worked last and what changed. Use the final Health page, environment checks and a short redacted sample. Keep timestamps relative and omit VIN, coordinates, device IDs and credentials. Reproduce the smallest failure before editing anything.

| Symptom | First useful comparison |
| --- | --- |
| No adapter | Check BLE transport, permission, advertised prefix and competing connections with carinsight-adapter. |
| Voltage but no engine data | Compare ignition state, supported protocol, ELM framing and 0100 response in carinsight-diagnostics. |
| One reading missing | Compare ECU bitmap, single response, batch response, enabled sampling, decoder and widget binding. Missing is distinct from zero. |
| Old dashboard | Compare published ID and version, server match, device cache and active trip. Check minimum app version. |
| No uploads | Check local trip completion, queue, HTTPS origin, app credential and vehicle grant separately. Preserve queued data. |
| Worker error | Verify deployment revision, bindings and request role. Check 401 authentication, 403 permissions, 409 assignments or 422 validation against the route's response. |
| Cannot install | Match device, bundle ID, profile, signing identity and iOS target before rebuilding. |

Change one cause at a time. Re-run the same check and summarize before and after. Do not delete trip data, revoke tokens, reset an ECU or run production write tests as a diagnostic shortcut.
