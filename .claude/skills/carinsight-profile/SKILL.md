---
name: carinsight-profile
description: "Build, merge and validate a local vehicle profile, decoding rules, trip logging and polling. Tạo profile hoặc chỉnh tần suất đọc PID."
---

# Build a conservative local profile

Use an existing private profile as the base when available. Otherwise inspect `profiles/starter.json` or the reviewed OBDb conversion. Save a separate draft under `.local/` and keep the source intact. Read `crates/car-core/src/profile/mod.rs` and `runtime.rs` in that directory for current constraints.

- Preserve matching, trip start and stop rules, logging columns and existing dashboard overrides unless requested. Keep IDs stable. For each new signal verify request service, responder, byte order, bit range, signedness, scale, unit and dependencies against captured evidence.
- Keep candidate entries out of active pages, calculations and logs until verified. Check that every active dependency resolves, including the trip trigger. Prefer a small set of fast signals and slower updates for temperatures. Measure response time before raising sampling rates. Respect per-ECU batch support.
- For a demo keep the synthetic identifier. For a real assignment read the VIN locally and review the entire assignment list. A model family is insufficient to bind a vehicle.
- Run `scripts/cargo run --locked -q -p car-core --example profile-check -- FILE` and `python3 toolkit.py check FILE`. Inspect both layout reports. If Rust is unavailable, mark validation pending. Keep invalid drafts local.

Return the draft location, changes to polling and logging, any unverified readings, and validation results. A draft does not grant upload permission. Use `carinsight-publish` only when requested.
