---
name: carinsight-ios
description: "Build, sign, install or launch CarInsight on a chosen iPhone. Build app iOS, ký và cài lên iPhone."
---

# Put the app on the intended phone

Check `README.md`, `.env.example` and `scripts/install-ios.sh`. Run the local doctor. Confirm macOS, selected Xcode, iOS 17 or later, Apple signing identity, a matching provisioning profile, Rust target and device pairing. Keep signing files outside Git. Check presence of settings without printing their values.

Decide between local-only and an explicitly requested personal server. Verify the approved origin and app credential are paired. The credential is embedded in the binary. Do not distribute personalized builds. Validate the selected startup profile and its local matching rules. A demo build is not a vehicle assignment.

Use `python3 toolkit.py build` with optional `--profile FILE` for a compile-only check. For an authorized install set IOS_DEVICE locally to the chosen phone, even when the script can auto-select. Verify IOS_BUNDLE_ID, IOS_PROFILE and CARINSIGHT_IOS_TEAM refer to the same signing setup. Check whether an existing installation would be replaced. Run `python3 toolkit.py install` with the same profile selection. This builds, signs, installs and launches.

Report compilation, signing, installation and launch separately. Verify the installed bundle and visible app when available. For authorized parked tests inspect Bluetooth permission, matched profile and the last Health page. Never infer a successful drive or upload from a successful launch.
