---
name: carinsight-pid
description: "Discover supported Mode 01 PIDs and investigate named OEM signals such as TPMS using OBDb or local traces. Dò PID, tìm tín hiệu hãng và xác minh công thức."
---

# Find a reading and grade the evidence

Start with the requested physical quantity, unit and vehicle variant. Search `docs/obd2-pids.md`, relevant OEM notes and the matching OBDb signalset by name, synonyms, unit and signal ID. Separate a generic reading from an OEM equivalent. For tire pressure distinguish wheel position, sensor ID and pressure unit.

## Standard support

Use existing captures first. The bundled adapter helper only reports the first 32 bits. For deeper discovery, adapt a small local reader to the actual transport if needed. Use `crates/car-core/src/elm.rs` for framing. On a parked vehicle with authorized read access, start at 0100. Parse each ECU separately. After 41 and the requested base, interpret the next four bytes as a big-endian bitmap. The top bit represents base + 1. The bottom bit advertises the next support page. Continue by 0x20 only when that bit is set, stopping at E0, a malformed response or a timeout. Do not combine masks across responders.

Example: `41 00 00 18 00 01` advertises 0C, 0D and the 20 continuation. It does not contain measured RPM or speed. Check requested readings individually before batching. Record unsupported, missing and real zero separately.

## Manufacturer data

Use `carinsight-obdb` and documented ECU headers for the exact variant. Prefer passive capture analysis. A named, documented read-only DID may be checked individually within the approved scope. Never enumerate unknown DIDs, unlock ECUs, change sessions, write settings, clear faults or exercise actuators. Stop on negative responses. Avoid repeated traffic.

Return a table of signal, ECU, service and identifier, unit, source, decode rule and confidence. Separate catalog candidate, advertised, replied and physically corroborated. Check offset, signedness, scale and plausible ranges against a trusted reference. Only verified signals belong in an active polling plan.
