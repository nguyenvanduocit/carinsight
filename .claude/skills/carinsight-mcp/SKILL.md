---
name: carinsight-mcp
description: "Connect Claude Code or another MCP client to the CarInsight Worker and verify dashboard tools. Kết nối MCP và kiểm tra quyền đọc."
---

# Connect a read-only agent

Inspect `docs/cloud.md` and `crates/car-worker/src/mcp.rs`. Verify the owner's HTTPS Worker origin. A read credential can expose trips and locations for every vehicle on that deployment. Explain this scope before enabling access. For design alone prefer local presets without a telemetry credential.

Use the installed client's supported configuration for streamable HTTP at `/mcp` with a bearer READ_TOKEN. For Claude Code check local MCP help. Prefer user-local secret references or a protected client store. Do not write the value into a tracked .mcp.json, command history or a URL. Never substitute APP_TOKEN or PROFILE_TOKEN. Confirm scope before making persistent client changes.

Reconnect and check initialization and tool listing. Call `dashboard_library` for a page with speed and rpm or retrieve `carinsight://skills/carinsight-dashboard/SKILL.md`. Report server reachability, authentication and the observed capabilities. Avoid using live location or trip history for a smoke test. For requested telemetry select the explicit vehicle locally. If authentication fails check the origin, credential role and transport before suggesting rotation. Publishing and grants require the separate owner workflow.
