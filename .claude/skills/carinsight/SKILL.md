---
name: carinsight
description: "Start CarInsight, onboard a driver or set up a dashboard from a repository link. Dùng khi người dùng muốn bắt đầu, thử demo hoặc cài CarInsight cho xe."
---

# Take the driver from a demo to their own car

Work from the checkout containing `toolkit.py`. Follow `CLAUDE.md`. Speak the user's language and do the work yourself. If they named a specific task, skip unrelated onboarding.

1. Give the user a clickable local link to `demo.html`. If they requested a preview, open it. Call it simulated. Invite them to change RPM or switch layouts and export a favorite. Without file access show `docs/studio.png` and offer the raw HTML download.
2. Inspect the environment with `python3 toolkit.py doctor`. Separate what's available for offline design, Bluetooth, native builds and cloud. Do not require Xcode or Cloudflare to try the studio.
3. Ask only for missing details that change the next step. For a real dashboard, find out the vehicle model, year, market, engine and the readings they care about. For a real connection, identify the adapter and host. Offer a local-only path by default.
4. Follow the next relevant sibling skill in `.claude/skills/carinsight-<topic>/SKILL.md`. For a parked car use `adapter`, `diagnostics`, `vehicle` and `pid`. Away from the car use `obdb` and label findings as candidates. Combine evidence with `profile` and `dashboard`. Use `ios` for the phone. For requested sync use `cloudflare`, `publish` and `mcp`. For a failure use `troubleshoot`.
5. Resume from existing artifacts. Preserve work in progress. If a step is blocked, continue independent work such as a dashboard draft with simulated readings. Return the artifact, the strongest verified result and the next unresolved decision. Never present a fixture as a connected car.
