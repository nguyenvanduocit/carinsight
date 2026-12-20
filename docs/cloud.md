# Optional personal Worker and MCP

Keep the app local until the user wants remote sync. The app and Worker use a shared owner trust boundary. Do not share one deployment or app token among unrelated customers. The app token is embedded in the iPhone binary. A read token can read all trips on its deployment, including location.

1. Use your own Cloudflare account. Install Wrangler and worker-build, then add the Rust target with `rustup target add wasm32-unknown-unknown`. Set a unique Worker name and R2 bucket in `crates/car-worker/wrangler.toml`. Create the bucket in your account. Keep both Durable Object bindings and migrations.
2. Test locally from the root with `scripts/worker-smoke.sh local`. This runs on a temporary store. Never point smoke checks at a live deployment.
3. From `crates/car-worker`, deploy with `wrangler deploy` and add independent random secrets via `wrangler secret put APP_TOKEN`, `wrangler secret put READ_TOKEN` and `wrangler secret put PROFILE_TOKEN`. Leave legacy settings unset for a new installation. Keep the management token on the trusted machine.
4. Set `CARINSIGHT_SERVER` to the HTTPS Worker origin without a trailing slash and `CARINSIGHT_APP_TOKEN` to the matching app secret in the local ignored .env. Rebuild the app once after changing these settings. Do not place a READ_TOKEN or PROFILE_TOKEN in the mobile binary.
5. With explicit permission, send a validated profile to `POST /v1/profiles` using a bearer PROFILE_TOKEN. The Worker increments the version. Check the returned assignment and read `GET /v1/profiles/match?vin=…` with the app token. Handle a conflicting assignment separately. Never retry a publish blindly after a timeout. Check the current version first.
6. Upload authorization is separate. Use the profile token on `PUT /v1/grants/{vin}` only for the owner's verified VIN, revoke with DELETE. Profile updates activate when idle. An active trip retains its original profile.

## Connect an agent

Use streamable HTTP at the Worker origin plus `/mcp` with `Authorization: Bearer <READ_TOKEN>` from the agent's local secret store. Use explicit VIN for telemetry on a new deployment. The MCP tools cannot publish or grant access.

- `dashboard_skill` returns the guide, also available as `carinsight://skills/carinsight-dashboard/SKILL.md` and the `carinsight-dashboard` prompt.
- `dashboard_library` finds pages, widgets or themes. `widget_library` lists raw native types and draw functions.
- `check_layout` checks whole profiles. `check_draw` resolves one widget with sample data.
- `list_cars`, `list_trips`, `get_trip_summary`, `get_trip_csv` and `live` expose authorized telemetry.

To explore the design catalog without any server, run the following from the repository root.

```sh
scripts/cargo run -q -p car-core --example dashboard-library -- '{"kind":"page","signals":["speed","rpm"]}'
scripts/cargo run -q -p car-core --example dashboard-library -- '{"id":"cruise","theme":"ember"}'
```
