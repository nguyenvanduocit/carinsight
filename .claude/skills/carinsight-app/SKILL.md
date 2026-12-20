---
name: carinsight-app
description: "Extend the native Rust iPhone app, add supported widgets or change BLE and logging behavior. Viết app, sửa giao diện hoặc thêm tính năng native."
---

# Change the smallest owning layer

First decide whether the requested behavior fits a profile. For a new combination of existing chart types and draw calls, use `carinsight-dashboard`. For a new native capability inspect the implementation before designing the change.

- `crates/car-core/src` owns ELM parsing, adapter scheduling, profile schema, draw operations, layout feedback and trip summaries. Keep the schema, validation, layout estimates and renderer consistent. Preserve old profiles or gate new features by minimum app version.
- `crates/car-app/src` owns BLE, logger, profiles, upload, native views and rendering. Avoid blocking the UI on BLE or network operations. Retain cached profiles and in-flight trip compatibility. Keep connection state beside the title and Health at the end. Apply insets once and inspect all four screen edges.
- `crates/car-worker/src` owns server contracts and MCP. When exposing a new draw feature update the catalog, native renderer, layout feedback and dashboard guide together. Regenerate the offline demo per AGENTS.md when presets or studio templates change.

Demonstrate the affected behavior with synthetic inputs or a focused native preview. Verify the appropriate Rust target. Identify whether the change requires a new binary, a Worker deploy or only a profile. Do not initiate unrelated releases.
