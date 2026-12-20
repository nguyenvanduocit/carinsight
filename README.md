# CarInsight Toolkit

Turn OBD readings into a dashboard you can try before you connect a car. Start with the interactive studio, then let your coding agent adapt the native iPhone app to your vehicle.

**[Claude Code skills](CLAUDE.md)** · [Offline studio](demo.html) · [Other agents](AGENTS.md) · [Personal server](docs/cloud.md)

## Start with Claude Code

Paste this into Claude Code from any workspace.

> Open https://github.com/nguyenvanduocit/carinsight in a fresh folder. Read CLAUDE.md and .claude/skills/carinsight/SKILL.md. Show me the interactive demo first, then help me set up my car. Do the technical work for me and keep credentials and vehicle identifiers private.

Already in the checkout? Describe your goal in your language or use `/carinsight`. The [14 project skills](.claude/skills/) live in the repo. A link alone does not install them globally. If the session started outside the checkout, Claude can read the skill files directly.

| Try asking | Claude starts with |
| --- | --- |
| “Find my adapter and check whether it can read RPM and speed together.” | BLE discovery, adapter checks and ECU evidence |
| “Tìm PID áp suất lốp cho xe của tôi.” | Vehicle variant, OBDb and a read-only verification plan |
| “Build a night dashboard and check for clipped labels on my iPhone.” | Presets, native draw functions and grid checks |
| “Deploy my own Worker, then connect Claude to it.” | Cloudflare preflight, private storage and MCP verification |

GitHub shows HTML as source. Download the raw file, then open it locally in a browser. It works offline, with simulated readings, 10 layouts, 29 instruments and 6 palettes.

![CarInsight Studio with adjustable speed, RPM and a dual trace](docs/studio.png)

## Other agents and manual setup

> Use https://github.com/nguyenvanduocit/carinsight and follow AGENTS.md. Show me an interactive dashboard first. Then help me identify my adapter, match my exact car in OBDb, design a compatible dashboard and build and install the iPhone app. Keep my VIN, credentials and logs local. Ask before hardware access, installation or cloud changes.

Clone into a fresh folder or [download the toolkit ZIP](https://github.com/nguyenvanduocit/carinsight/archive/refs/heads/main.zip) and extract it.

```sh
git clone https://github.com/nguyenvanduocit/carinsight.git
cd carinsight
python3 toolkit.py demo --open
```

## First five minutes

Use Python 3.11+ from the repository root. The studio, doctor, offline adapter example and preset picker use only the Python standard library. Personal outputs go to the ignored `.local/` directory.

1. **Try the design.** Change the speed or RPM, switch palette, pick a different page and export its JSON. The browser approximates native typography. Exported JSON contains a visual fragment only.
2. **See what fits.** Run `python3 toolkit.py doctor` and `python3 toolkit.py design`. An empty `needs_or_wrong_unit` means the profile declares the required IDs and units. Actual vehicle support still needs to be measured.
3. **Make a first profile.** Run `python3 toolkit.py design --page cruise --theme ember`. Or import a Studio export with `python3 toolkit.py design --fragment cruise-ember.json`. This writes `.local/dashboard.json` and preserves the base profile's logging plan.
4. **Check the native layout.** With Rust installed, run `python3 toolkit.py check .local/dashboard.json`. Inspect both layout reports for warnings and clipping. On macOS, preview actual native rendering with the command below.
5. **Choose your next step.** Try a read-only adapter check, pick your vehicle, build the app locally or configure your own Worker. The demo needs none of these.

```sh
scripts/cargo run --locked -q -p car-app --example profile-preview -- .local/dashboard.json .local/preview 390 780 1
```

## Adapter check

The reference app expects an ELM-style **Bluetooth Low Energy** adapter, a notify characteristic and write with response. Its default is a NEXAS name prefix and FFF0 / FFF1 / FFF2. Confirm those against your adapter. Change the four BLE settings in your own `.env` for another compatible transport. Classic Bluetooth serial, Wi-Fi, 29-bit CAN and other bus protocols are outside this build.

```sh
python3 toolkit.py adapter
python3 toolkit.py adapter --capture .local/replies.json
```

The first command is synthetic. For the second use an object with reply strings keyed by `ATI`, `ATRV`, `0100` and `010C0D`. Example file:

```json
{"ATI":"ELM327 demo","ATRV":"13.4V","0100":"7E8 06 41 00 BE 3E B8 13","010C0D":"41 0C 20 D0 0D 32"}
```

For an actual test, park first, use your own adapter, turn on the ignition and close other scanner apps. Grant Bluetooth permission to the terminal when prompted. Use the returned device address only on this machine.

```sh
python3 -m venv .local/venv
.local/venv/bin/python -m pip install bleak
.local/venv/bin/python toolkit.py adapter --scan --prefix NEXAS
.local/venv/bin/python toolkit.py adapter --probe DEVICE_ADDRESS --prefix NEXAS
```

The probe sends only the four fixed requests above. Override `--service`, `--notify`, `--write` and `--prefix` as appropriate. A successful voltage report proves adapter communication. A supported-PID mask indicates a vehicle reply. Missing data or a failed batch is inconclusive. Check the ignition, adapter protocol and single-PID support before proceeding. The scanner reports only the first 32 Mode 01 PIDs and does not confirm manufacturer DIDs. The native app reads VIN to select the vehicle profile and remembers the first matching adapter.

## Match a car and build a dashboard

Start with make, model, model year, market and powertrain. Look for the corresponding repository under [OBDb](https://github.com/OBDb). Change the example slug to the matching one. Only the repository slug goes to GitHub. Alternatively point to a downloaded v3 signalset. Keep the generated attribution, source hash and licensing notice with converted data.

```sh
python3 toolkit.py obdb --repo Ford-Ranger
# Or use a local signalset
python3 toolkit.py obdb --file /path/to/signalsets/v3/default.json
python3 toolkit.py design --profile .local/vehicle.json
python3 toolkit.py design --profile .local/vehicle.json --page cruise --theme grove
python3 toolkit.py check .local/dashboard.json
```

Read `.local/import-report.json` before selecting signals. Imported signals are candidates. Only speed and RPM start active. Review unsupported encodings, year filters, units and response headers. Use `--bindings '{"speed":"YOUR_SPEED_ID"}'` for a verified equivalent. The importer handles CAN 11-bit at 500 kbit/s. A catalog match does not prove the ECU responds.

For real VIN matching, save the 17 characters locally in `.local/vin.txt` with restricted permissions. Pass `--vin-file .local/vin.txt` to **design**. The demo ID never selects a real vehicle. Avoid committing generated profiles or sharing builds with private configuration.

## Run the native iPhone app

Use macOS, Xcode with the iPhone SDK, Rust via rustup, a paired development iPhone on iOS 17+ and an Apple development identity. The UI toolkit is pinned to a Git revision. First builds require access to GitHub and the Rust registry.

```sh
rustup target add aarch64-apple-ios
python3 toolkit.py build
```

For installation copy `.env.example` to `.env` if it does not exist. Fill in your team, bundle ID, absolute development provisioning profile path and target device ID from `xcrun devicectl list devices`. The provisioning profile must cover that bundle, device and a certificate in your keychain. Keep the server settings blank for offline use.

```sh
python3 toolkit.py install --profile .local/dashboard.json
```

With no profile argument the app uses the synthetic starter while waiting. It checks the observed VIN before activating a matching bundled profile. A previously cached server profile takes precedence. Other vehicles fall back to supported generic signals. Check the last page, Health, for adapter replies, timeouts and logged signals. Trips and GPS are stored locally. Enabling a personal Worker allows remote profile updates and VIN-scoped uploads.

## Extend it

- [Agent workflow](AGENTS.md) covers the first conversation and what to verify.
- [Dashboard skill](crates/car-worker/skills/carinsight-dashboard/SKILL.md) describes native drawing calls, missing readings and layout review.
- [Cloudflare setup](docs/cloud.md) explains server deployment, scoped API tokens and read-only MCP.
- `crates/car-core` owns decoding, batching, validation and drawing. `crates/car-app` owns BLE, GPS, the logger and UI. `crates/car-worker` owns optional synchronization and tools.

Keep a separate private deployment per trusted owner. This toolkit is for telemetry and does not provide ECU writes, programming, fault clearing or driving instructions.

## Hardware reference

The [ESP-IDF firmware](firmware/obd-node/README.md) and [OBD-II protocol notes](docs/obd2-protocols.md) are optional. The studio and iPhone app work independently of the firmware.
