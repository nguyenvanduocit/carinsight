---
name: carinsight-dashboard
description: "Design or review a native dashboard using presets or draw functions. Thiết kế widget, biểu đồ, grid, kiểm tra pixel, overlap và safe area."
---

# Design a dashboard for the actual phone

Read `crates/car-worker/skills/carinsight-dashboard/SKILL.md` for draw semantics and limits. Identify the primary reading and usable phone dimensions. Preserve the input profile. Present a visual proposal quickly via `demo.html` or a native preview. Label simulated readings.

1. With MCP use `dashboard_library` and `widget_library`. Offline inspect `python3 toolkit.py design --profile FILE` and `crates/car-core/src/presets.json`. Match IDs and units, including bindings. Do not silently replace missing signals with an unrelated measurement.
2. Try a compatible preset, combine tiles, or compose custom native draw calls for a specific idea. Use `design --profile FILE --page cruise --theme ember --output DRAFT` through toolkit.py for a single-page example. This replaces pages. Merge selected tiles with unique IDs into a copy when preserving other pages. Keep Health as the automatic last page.
3. Run `python3 toolkit.py check DRAFT`. For actual dimensions use `scripts/cargo run --locked -q -p car-core --example profile-layout -- DRAFT WIDTH HEIGHT SCALE`. Inspect the full reports or MCP `check_layout` and `check_draw`. Distinguish points from pixels. Report collisions by page, widget, bounds, affected draw calls and proposed new cell. Apply fixes and recheck.
4. Compare compact and target screens. Preview missing values, signs, long units and extreme readings. Check all four edges, safe area applied once, title and adapter state sharing a row, and unobstructed navigation. Use `profile-preview` per README on macOS. Separate estimated text bounds from visual inspection.

Deliver the draft, preview if available and remaining warnings. Preserve logging and vehicle settings. Publishing is a separate action.
