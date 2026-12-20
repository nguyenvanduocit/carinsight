# CarInsight agent entry point

For Claude Code, start with [CLAUDE.md](CLAUDE.md). Other agents can read the same project skills directly for task-specific guidance.

Use this branch's root. Start with an observable result before asking for hardware details. Respond in the user's language. If the checkout lacks `toolkit.py`, use the `main` branch in a fresh directory or the provided toolkit archive. Do not switch a user's dirty checkout.

## First interaction

1. Read the local README. Offer the ready-to-open `demo.html` or run `python3 toolkit.py demo` and return the resulting file link. A chat-only agent can show `docs/studio.png` and explain how to download the one-file demo. Identify data as simulated.
2. If execution is available, run `python3 toolkit.py doctor`, `python3 toolkit.py adapter` and `python3 toolkit.py design --page cruise --theme ember` in a fresh checkout. Avoid replacing existing .local results. Show what changed and what the environment supports. The default adapter test is a fixture.
3. Ask only for missing context relevant to the goal, such as car make/model/year/engine/market, adapter model and the user's phone or development machine. Do not ask for tokens, full VIN, signing certificates, Bluetooth identifiers or trip history in chat.

## From design to a working app

- A browser-only demo needs no packages. Keep demo data and hardware observations distinct. For an adapter test, start with a redacted capture or request permission to scan and connect to the selected adapter while parked. See README for the four fixed queries. Never infer support from a similar vehicle or try arbitrary ECU commands.
- Resolve the OBDb repository and review its compatibility notes before conversion. The converter skips some unsupported encodings and vehicle filters. Inspect the report. Use the actual signal ID and unit, verify sources, and keep unavailable manufacturer signals disabled. Never publish a demo VIN.
- Read [the dashboard skill](crates/car-worker/skills/carinsight-dashboard/SKILL.md). Use the preset library first when it fits. Preserve user overrides and logging. The design CLI replaces the visual pages in a separate draft. For an existing multi-page profile, merge the selected fragment by unique ID and recheck the whole result.
- Run `python3 toolkit.py check PATH` on the draft. Render the selected pages with `profile-preview` when available. Test missing data and long readings. Use actual usable screen dimensions. Apply safe areas once and inspect spacing on all four edges.
- To edit the app, work from the typed Rust modules. To add a visual using existing drawing calls, edit the dashboard JSON. The browser editor is generated from `toolkit/studio.html` and `crates/car-core/src/presets.json`. Regenerate with `python3 toolkit.py demo` and copy the resulting `.local/studio.html` to `demo.html` if either changes.
- Respect existing permissions. Before connecting hardware, installing on a device, deploying or publishing, obtain authorization for that action and confirm the target. Use the user's local environment. Never print secrets. Keep uploads off unless requested. Keep secrets outside the repository and inspect the staged diff for private artifacts.
- Verify the result at the level achieved. Distinguish a compiled binary, installed build, active profile, adapter response and live vehicle test. If installation is blocked, provide the working demo and the precise missing prerequisite.
