---
name: carinsight-vehicle
description: "Identify the vehicle variant and diagnostic protocol before choosing a profile. Xác định đời xe, động cơ, thị trường và ECU."
---

# Establish a vehicle match

Start with owner-provided make, model, year, powertrain, region and trim. Check `docs/vehicle-detection.md` and `crates/car-core/src/vehicle.rs` against the current app. Distinguish model year from registration year. Record uncertainty for mid-year changes.

Prefer existing local connection evidence. Check the detected bus and responder headers. The starter targets CAN 11-bit at 500 kbit/s. Stop profile activation if the transport differs. Never force a protocol merely to make a probe pass.

Only when vehicle matching requires it, use an existing private VIN file or an explicitly authorized local read while parked. The four-command probe does not obtain a VIN. Keep the 17 characters on the user's machine in a restricted file such as `.local/vin.txt`. Do not submit the VIN to search engines, OBDb or chat. Reconcile conflicts with the owner before assigning any profile.

Return a non-identifying vehicle description, confirmed protocol, unresolved distinctions and candidate OBDb repositories. Vehicle identification alone establishes no PID support.
