---
name: carinsight-diagnostics
description: "Check ELM327 communication, battery voltage, ECU replies and multi-PID requests. Kiểm tra kết nối, timeout và đọc nhiều PID."
---

# Isolate the failing layer

Prefer an existing redacted capture. `python3 toolkit.py adapter --capture FILE` expects a JSON object keyed by ATI, ATRV, 0100 and 010C0D. With no flags it only simulates success.

For an explicitly authorized parked test on the selected equipment, close competing scanners and confirm ignition is on. Use `toolkit.py adapter --probe ADDRESS` with confirmed prefix, service, notify and write flags. Keep addresses and raw replies local. These four requests are the entire built-in probe.

1. Check the ELM prompt and ATI response. A reported model alone does not prove firmware capability. ATRV measures adapter supply voltage.
2. Inspect the 0100 positive response for the ECU layer. A timeout, echo or NO DATA is inconclusive. Inspect framing with `crates/car-core/src/elm.rs` before discarding split messages.
3. For the optional batch, compare decoded RPM and speed against individual 010C and 010D reads if supported and in scope. Group by responder. Keep single reads when batching fails. Never fabricate zero for missing data.
4. Stop on repeated timeouts or unstable power. Do not reset the adapter or change the protocol without understanding the user's setup.

Return separate results for BLE, adapter, ECU, and batching, plus one focused next check. Route support discovery to `carinsight-pid`.
