# Ford PID Datasheet

Reference data for Ford OBD-II PIDs collected from open-source community sources.
Target vehicle: **Ford Ranger Next-Gen (T6.2)** with 2.0L EcoBlue engine.

Applicable to most Ford vehicles 2019+ on CAN 11-bit 500kbaud platform.

## ELM327 Initialization

```
ATE0        Echo Off
ATL0        Linefeeds Off
ATH0        Headers Off
ATR1        Responses On
ATSTFF      Timeout max (let ECU respond)
ATSP6       Protocol: CAN 11-bit 500kbaud (ISO 15765-4)
ATCAF1      CAN Auto Formatting On
```

Module switching (before querying enhanced PIDs):

```
ATSH7E0     Target: PCM (Powertrain Control Module)
ATSH7E8     Response from: PCM
ATSH726     Target: BCM (Body Control Module)
ATSH760     Target: ABS Module
ATSH7A0     Target: TCM (Transmission Control Module)
```

## Protocol Reference

| Mode | Name | Description |
|------|------|-------------|
| 01 | Standard | SAE J1979 - public, all OBD-II vehicles |
| 02 | Freeze Frame | Snapshot at time of DTC |
| 03 | Read DTC | Stored diagnostic trouble codes |
| 04 | Clear DTC | Clear codes and MIL |
| 07 | Pending DTC | Pending (not yet confirmed) codes |
| 09 | Vehicle Info | VIN, calibration IDs |
| 22 | Enhanced | SAE J2190 - Ford/GM manufacturer-specific |

**Mode 22 request format:** `22` + 2-byte PID → response `62` + 2-byte PID echo + data bytes

Example: Request `22 1E 1C` → Response `62 1E 1C [A] [B]`

## Standard OBD-II PIDs (Mode 01)

These work on all OBD-II compliant vehicles. No module header switch needed.

| Name | PID | Bytes | Equation | Unit | Min | Max |
|------|-----|-------|----------|------|-----|-----|
| Supported PIDs 01-20 | 0100 | 4 | Bitmask | - | - | - |
| Engine Load | 0104 | 1 | `A*100/255` | % | 0 | 100 |
| Coolant Temp | 0105 | 1 | `A-40` | C | -40 | 215 |
| Short Term Fuel Trim B1 | 0106 | 1 | `(A-128)*100/128` | % | -100 | 99.2 |
| Long Term Fuel Trim B1 | 0107 | 1 | `(A-128)*100/128` | % | -100 | 99.2 |
| Fuel Pressure | 010A | 1 | `A*3` | kPa | 0 | 765 |
| Intake MAP | 010B | 1 | `A` | kPa | 0 | 255 |
| Engine RPM | 010C | 2 | `((A*256)+B)/4` | RPM | 0 | 16383 |
| Vehicle Speed | 010D | 1 | `A` | km/h | 0 | 255 |
| Timing Advance | 010E | 1 | `A/2-64` | deg | -64 | 63.5 |
| Intake Air Temp | 010F | 1 | `A-40` | C | -40 | 215 |
| MAF Air Flow | 0110 | 2 | `((A*256)+B)/100` | g/s | 0 | 655.35 |
| Throttle Position | 0111 | 1 | `A*100/255` | % | 0 | 100 |
| Runtime Since Start | 011F | 2 | `(A*256)+B` | sec | 0 | 65535 |
| Distance w/ MIL On | 0121 | 2 | `(A*256)+B` | km | 0 | 65535 |
| Fuel Rail Pressure | 0122 | 2 | `((A*256)+B)*0.079` | kPa | 0 | 5177 |
| Commanded EGR | 012C | 1 | `A*100/255` | % | 0 | 100 |
| Fuel Level | 012F | 1 | `A*100/255` | % | 0 | 100 |
| Barometric Pressure | 0133 | 1 | `A` | kPa | 0 | 255 |
| Catalyst Temp B1S1 | 013C | 2 | `((A*256)+B)/10-40` | C | -40 | 6513.5 |
| Battery Voltage | 0142 | 2 | `((A*256)+B)/1000` | V | 0 | 65.535 |
| Ambient Air Temp | 0146 | 1 | `A-40` | C | -40 | 215 |
| Accel Pedal Pos D | 0149 | 1 | `A*100/255` | % | 0 | 100 |
| Accel Pedal Pos E | 014A | 1 | `(A-20)*1.22` | % | 0 | 100 |
| Engine Oil Temp | 015C | 1 | `A-40` | C | -40 | 210 |

## Ford Enhanced PIDs (Mode 22) - PCM (Header: 7E0)

Community reverse-engineered. May vary by model year, ECU calibration, and market region.

### Engine

| Name | PID | Equation | Unit | Min | Max | Verified |
|------|-----|----------|------|-----|-----|----------|
| Engine Oil Temp | 22F45C | `A*(9/5)-40` | F | 0 | 400 | F150, Transit |
| Oil Life Remaining | 22054B | `B4` | % | 0 | 100 | Transit |
| Oil Pressure | 220415 | `((A*256)+B)` | kPa | 0 | - | Ranger 2.3 only |
| Knock Count | 220404 | `B4` | count | 0 | 255 | Transit |
| Learned Octane Ratio | 2203E8 | `(SIGNED(A)*256+B)/16384` | ratio | -1 | 1 | Fusion, Transit |
| Ambient Air Temp | 22F446 | `A-40` | C | 0 | 100 | 6.7L, F150 |
| Fuel Tank Level | 22F42F | `A*0.39216` | % | 0 | 100 | 6.7L |
| Fuel Rate | 22F49D | `((A*256)+B)*2/100` | g/s | 0 | 255 | Transit |
| DTC Counter | 22D137 | `A` | count | 0 | - | Fusion |

### Turbo / Boost

| Name | PID | Equation | Unit | Min | Max | Verified |
|------|-----|----------|------|-----|-----|----------|
| Desired Boost Pressure | 224466 | `((256*A)+B)/128` | kPa | 0 | 1000 | Transit |
| Turbo Boost (via MAP) | 0187 | `(((B*256)+C)*0.00393+2.25)-Baro()` | psi | 0 | 40 | 6.7L |
| Turbo Wastegate % | 220462 | `A/128*100` | % | 0 | 100 | Fusion, Transit |
| Intercooler Temp | 220461 | `((((256*A)+B)*0.011404134)+9.26087)*1.8+32` | F | -40 | 260 | Fusion |
| Exhaust Back Pressure | 0173 | `((B*256)+C)*0.03625` | psi | 0 | - | 6.7L |

### Transmission

| Name | PID | Equation | Unit | Min | Max | Verified |
|------|-----|----------|------|-----|-----|----------|
| Transmission Temp | 221E1C | `((SIGNED(A)*256)+B)*(9/80)+32` | F | -40 | 260 | Confirmed Ranger |
| Transmission Temp (alt) | 221E1C | `(((SIGNED(A)*256)+B)*(9/8)+320)/10` | F | -40 | 260 | Fusion |
| Gear Selection | 221E12 | `A` | gear | 0 | 10 | Fusion, Transit |
| Accelerator Pedal Use | 22032B | `A/256*100` | % | 0 | 100 | Fusion |

### DPF / Emissions (Diesel)

| Name | PID | Equation | Unit | Min | Max | Verified |
|------|-----|----------|------|-----|-----|----------|
| DPF Regen Status | 22F48B | `{B:0}` | ON/OFF | 0 | 1 | 6.7L |
| DPF Soot Mass | 22042C | `((A*256)+B)*(100/65535)-1` | g/L | 1 | 3 | 6.7L |
| DPF Soot Mass % | 22042C | `((((A*256)+B)*(100/65535))-1)/1.75*100` | % | 0 | 100 | 6.7L |
| Distance Since Regen | 220434 | `((A<<16)+(B<<8)+C)*0.24` | mi | 0 | - | 6.7L |
| DPF Pressure | 22116C | raw | psi | 0 | - | 6.7L |

### EGT (Exhaust Gas Temp - Diesel)

| Name | PID | Equation | Unit | Verified |
|------|-----|----------|------|----------|
| EGT Post Turbo (11) | 22F478 | `(((B*256)+C)*0.18)-40` | F | 6.7L |
| EGT Post SCR/Pre DPF (12) | 22F478 | `(((D*256)+E)*0.18)-40` | F | 6.7L |
| EGT Pre DPF (13) | 22F478 | `(((F*256)+G)*0.18)-40` | F | 6.7L |
| EGT Post DPF (14) | 22F478 | `(((H*256)+I)*0.18)-40` | F | 6.7L |

## Ford Enhanced PIDs (Mode 22) - BCM (Header: 726)

### TPMS (Tire Pressure Monitoring)

| Name | PID | Equation | Unit | Max | Verified |
|------|-----|----------|------|-----|----------|
| Tire Pressure - Front Left | 222813 | `(((256*A)+B)/3+22/3)*0.145` | psi | 70 | F150, Fusion |
| Tire Pressure - Front Right | 222814 | `(((256*A)+B)/3+22/3)*0.145` | psi | 70 | F150, Fusion |
| Tire Pressure - Rear Right | 222815 | `(((256*A)+B)/3+22/3)*0.145` | psi | 70 | F150, Fusion |
| Tire Pressure - Rear Left | 222816 | `(((256*A)+B)/3+22/3)*0.145` | psi | 70 | F150, Fusion |

## Ford Ranger Next-Gen Specific Notes

### Known Modules (2023 Ranger Wildtrak 2.0L Diesel)

| Module | Description | Part Number |
|--------|-------------|-------------|
| TCU | Telematic Control Unit | NU5T-14H074-GRB |
| GWM | Gateway Module A | MU5T-14G650-KAE |
| APIM | Accessory Protocol Interface (Sync) | PU5T-14G670-EUN |
| PCM | Powertrain Control Module | varies by engine |
| BCM | Body Control Module | varies |
| ABS | Anti-lock Brake System | varies |
| IPC | Instrument Panel Cluster | varies |

### Ranger Constraints

- **No oil pressure sensor** on most Ranger models - only a pressure switch (on/off at ~6 psi). PID `220415` may return data on 2.3L EcoBoost only.
- Community scan of all 50,000+ `22xxxx` PIDs on Ranger found **~24 responding PIDs**.
- **Transmission temp** (`221E1C`) and **boost** confirmed working on Ranger 5th/6th gen.
- Ford Ranger uses **CAN 11-bit 500kbaud** (ELM327 protocol 6).
- Enhanced PIDs require the correct **module header** set first (`ATSH` command).
- Some PIDs have **multiple formula variants** - the correct one depends on ECU calibration. Test both and compare with known values.

### Recommended Verification Strategy

1. Connect ELM327 BLE adapter to Ranger
2. Use FORScan (free trial) to scan all modules → get list of supported PIDs
3. For each PID in this datasheet, verify response on your specific vehicle
4. Record which PIDs respond and validate formulas against dashboard readings
5. Build verified PID set specific to Ranger Next-Gen 2.0 EcoBlue

## JSON Config Format (WiCAN compatible)

```json
{
  "car_model": "Ford-Ranger-NextGen-2.0-EcoBlue",
  "init": "ATE0;ATL0;ATH0;ATR1;ATSTFF;ATSP6;ATCAF1;",
  "pids": [
    {
      "pid": "221E1C",
      "pid_init": "ATSH7E0",
      "parameters": [{
        "name": "Transmission-Temp",
        "expression": "((SIGNED(B4)*256)+B5)*(9/80)+32",
        "unit": "F",
        "min": "-40",
        "max": "260"
      }]
    },
    {
      "pid": "220462",
      "pid_init": "ATSH7E0",
      "parameters": [{
        "name": "Turbo-Wastegate",
        "expression": "B4/128*100",
        "unit": "%",
        "min": "0",
        "max": "100"
      }]
    },
    {
      "pid": "22F45C",
      "pid_init": "ATSH7E0",
      "parameters": [{
        "name": "Engine-Oil-Temp",
        "expression": "B4*(9/5)-40",
        "unit": "F",
        "min": "0",
        "max": "400"
      }]
    },
    {
      "pid": "222813",
      "pid_init": "ATSH726",
      "parameters": [{
        "name": "Tire-Pressure-FL",
        "expression": "(((256*B4)+B5)/3+22/3)*0.145",
        "unit": "psi",
        "min": "0",
        "max": "70"
      }]
    }
  ]
}
```

## Response Byte Mapping

For Mode 22 responses via ELM327:

```
Position:  B0    B1    B2    B3    B4    B5    B6 ...
Content:   LEN   0x62  PID1  PID2  DATA  DATA  DATA ...
           ^     ^     ^           ^
           PCI   Svc   PID echo    Actual sensor data starts here
```

In Torque Pro CSV format, `A` = first data byte (B4), `B` = second data byte (B5), etc.

In WiCAN format, `B4` = first data byte, `B5` = second, etc.

## Latest Research Findings (2026-05-02)

Additional PIDs harvested from `kotchasaan/Ford_OBD2_Smart_Gauge` (C++ reference implementation) and `saeb.net` (T6 international PIDs archive). 13 new PIDs added to `Resources/VehicleProfiles/ford_ranger_t6_2.json`.

### Market Variants

| Region | Common 2024 Engine | PID Coverage |
|--------|--------------------|---------------|
| **VN / AU / EU / SE Asia** | 2.0L Single/Bi-Turbo Diesel, 3.0L V6 Diesel, 3.0L V6 EcoBoost (Raptor) | **HIGH** — saeb.net + kotchasaan have verified data |
| **US / Canada (P703)** | 2.3L EcoBoost Gas, 2.7L EcoBoost V6, 3.0L V6 (Raptor) | **MEDIUM** — ranger6g.com spreadsheet exists but Cloudflare-blocked from automated fetch |

The bundled JSON profile targets **VN/EU/AU diesel** (T6.2 EcoBlue) by default. For NA gas variants, diesel-specific PIDs (`egrt_pre_dpf`, `egt_post_turbo`) won't respond — they're filterable by `category: "Diesel"` in the loader.

### Newly Added PIDs (in JSON, MEDIUM-HIGH confidence)

All bytes verified ≤16-bit (matches `PIDFormula.decode`):

| Name | PID | Header | Formula | Unit | Source |
|------|-----|--------|---------|------|--------|
| Coolant Temp (Enhanced) | `22F405` | 7E0 | `A-40` | °C | kotchasaan, saeb.net |
| Intake Air Temp (Enhanced) | `22F40F` | 7E0 | `A-40` | °C | kotchasaan |
| Ambient Air Temp (Enhanced) | `22F446` | 7E0 | `A-40` | °C | kotchasaan, saeb.net |
| Charge Air Temp (Intercooler) | `22051C` | 7E0 | `A-40` | °C | EcoBoost-specific |
| MAP Absolute | `221440` | 7E0 | `((A*256)+B)*0.25` | kPa | kotchasaan (`*0.03625` PSI converted) |
| Barometric Pressure | `221442` | 7E0 | `((A*256)+B)*0.25` | kPa | kotchasaan |
| Battery Voltage (PCM) | `221172` | 7E0 | `((A*256)+B)/1000` | V | T6 family verified |
| Fuel Rail Pressure (T6) | `221682` | 7E0 | `((A*256)+B)*8` | kPa | T6 EcoBoost; T5 uses `*10` |
| Accel Pedal Pos (Enhanced) | `22091A` | 7E0 | `A*100/255` | % | T6 family |
| Knock Count | `220404` | 7E0 | `A` | count | Transit |
| Oil Life Remaining | `22054B` | 7E0 | `A*100/255` | % | Transit |
| EGRT Pre-DPF | `220543` | 7E0 | `A-40` | °C | PX2/PX3 diesel only |
| EGT Post-Turbo | `220569` | 7E0 | `((A*256)+B)/32` | °C | PX3 diesel only |

### Conflict to Verify on Vehicle: ATF Temp Formula

PID `221E1C` (transmission temp) has **two competing formulas** from HIGH-confidence sources:

| Source | Formula (°C) | Equivalent (°F) | Calibration |
|--------|--------------|------------------|--------------|
| kotchasaan T6 (10R80 NA) | `((A*256)+B) / 16.0` | `(A*256+B) * 0.1125 + 32` | 10R80 in 5G/6G Ranger NA |
| saeb.net PX3 (T6 international) | `((A*256)+B) * 5/72 - 17` | `((A*256+B) * 5/72 - 17) * 9/5 + 32` | 6R80/10R80 in T6 international |

**Current JSON uses kotchasaan formula** (`multiplier: 0.1125, offset: 32, °F, signed 16-bit`). At 25°C ambient, raw should be ~400 (0x0190).

**Action when xe có sẵn**: Connect, query `221E1C` cold (~25°C), compare:
- If raw ≈ 0x0190 (400): kotchasaan formula correct
- If raw ≈ 0x0252 (594): saeb.net formula correct
- Update JSON multiplier/offset accordingly

### Unit Inconsistency Note

Existing PIDs in JSON use **°F** (`engine_oil_temp`, `transmission_temp`); newly added temp PIDs use **°C** (VN/EU metric standard). Dashboard cards displaying both will show mixed units. Recommend unifying to **°C** for VN market — only requires editing 2 existing entries:

```json
// engine_oil_temp: F45C
"formula": { "multiplier": 1.0, "offset": -40.0, ... }, "unit": "°C", "max": 215.0

// transmission_temp: 1E1C (using kotchasaan formula in °C)
"formula": { "multiplier": 0.0625, "offset": 0.0, "isSigned": true, "bitLength": 16 }, "unit": "°C", "max": 130.0
```

Held off in current commit to avoid touching existing PIDs without user sign-off.

### Modules Added to JSON

Previously only PCM (7E0) and BCM (726). Added:

- **TCM** (header `7A0`, response `7A8`) — for direct TCM queries (existing `transmission_temp` still proxies via PCM 7E0; some Ranger calibrations only respond on TCM directly).
- **ABS** (header `760`, response `768`) — placeholder for future wheel speed / brake pressure PIDs (currently LOW confidence, not bundled).

### What's NOT in JSON (and why)

| PID | Reason |
|-----|--------|
| Total Distance `22DD01` (4-byte) | `PIDFormula.decode` only supports 8/16-bit. Need to extend `bitLength: 32` support first. |
| DPF Distance Since Regen `220434` (3-byte) | Same — multi-byte formula not supported. |
| DPF Soot Mass `22042C` | Formula uncertain across sources, `(A*256+B)*100/65535 - 1` percentage scale ambiguous. |
| AdBlue Tank `220487` (header 7E6) | Pre-MY19 only; MY19+ Ranger uses different sensor architecture. |
| Brake Line Pressure `222B0D` | LOW confidence (RaceChrono semi-promising thread, no formal verification). |
| Wheel Speed (per wheel) | Hex addresses not yet public for Ranger Next-Gen. |
| Oil Pressure `220415` | Only 2.3L EcoBoost has actual sensor; 2.0L diesel has only on/off switch. |

### Recommended Next Steps

1. **On-vehicle verification** — connect xe, scan all PIDs in JSON, log responses, compare formula outputs vs FORScan/dashboard readings
2. **ranger6g.com manual scrape** — only authoritative source for NA 2024 data, blocked by Cloudflare WAF; user must download spreadsheet via browser
3. **Extend `PIDFormula`** to support 24/32-bit raw values (enables Total Distance, DPF Regen Distance)
4. **FORScan demo** (free 30 days, Windows) — connect to xe, "PID Logger" → export module-specific PID list = ground truth for actual ECU calibration
5. **Unify temperature units** to °C across all existing PIDs (per VN market convention)

## Chassis / Steering / Body Findings (2026-05-02)

Searched RaceChrono forum, FORScan SAS thread, Autosport Labs Mustang reverse-engineering, saeb.net, kotchasaan repo for steering / yaw / wheel speed / door / HVAC PIDs.

### Negative Findings (do NOT pursue OBD path)

| Domain | Why no Mode 22 PID | Recommendation |
|--------|--------------------|------------------|
| **Yaw rate** | Sensor data is raw CAN broadcast (Mustang ID 0x092 b0:b1) — not exposed via Mode 22 request-response. ELM327 BLE cannot capture raw CAN. | Use iPhone CoreMotion (`PhoneSensorProvider.swift:227` — `motion.attitude.yaw`). Already implemented. |
| **Lateral G** | Same — raw CAN only. RCM (header `737`) does not respond to Mode 22 sensor PIDs. | Use iPhone (`PhoneSensorProvider.swift:231`). Note: current `lateralG = accelY` needs vehicle-frame rotation for accuracy. |
| **Longitudinal G** | Same. | Use iPhone CoreMotion + GPS. |
| **Individual wheel speed (FL/FR/RL/RR)** | No publicly documented PID set for Ranger T6.2. Community has Mustang S550 raw CAN IDs only. | Skip v1. Use GPS speed + standard PID `010D` (single avg vehicle speed). |
| **Door ajar / window position / seatbelt / lights** | BCM (header `726`) accepts as-built configuration via UDS DID, not Mode 22 sensor poll. | Skip — not feasible via current ELM327 BLE polling architecture. |
| **HVAC (cabin temp, blend door, AC compressor)** | Header `733` namespace is as-built config only, no runtime sensor PIDs reverse-engineered. | Skip — out of reach. |

### Verified Chassis PIDs Added to JSON

Both MEDIUM confidence — formulas from RaceChrono / saeb.net, **need verification on T6.2 Ranger first**:

| Name | PID | Header | Formula | Unit | Range | Source |
|------|-----|--------|---------|------|-------|--------|
| Steering Wheel Angle | `223302` | 760 (ABS) | `((A*256)+B)*0.1 - 781` | ° | -780..780 | RaceChrono Extra-PID-Ford thread (Focus/Fiesta verified, Ranger ABS module same architecture) |
| Battery Current (BCM) | `22402B` | 726 (BCM) | `A - 126` | A (signed) | -126..129 | saeb.net OBDLink PID Calculator (PX3 verified) |

### Skipped (LOW confidence — formula unverified on Ranger)

| Name | PID | Header | Why skipped |
|------|-----|--------|--------------|
| Brake Line Pressure | `222B0D` | 760 | RaceChrono "semi-promising"; Fiesta ST origin, no T6.2 confirm |
| Wheel Speed (default) | `223987` | 760 | Mentioned in RaceChrono as "default wheel speed 1" but formula not confirmed for Ranger; would need raw response capture to reverse-engineer |
| Steering Torque | unknown | 730 (PSCM) | PSCM 730 namespace is as-built only; no runtime PID public for Ranger |

### Conflict in Steering Angle Formula

PID `223302` has 2 cited variants in RaceChrono forum:

| Variant | Formula (°) | Straight-ahead raw |
|---------|-------------|---------------------|
| A (in JSON) | `((A*256+B) - 7810) / 10` | 7810 (0x1E82) |
| B | `((A*256+B)) / 10 - 780` | 7800 (0x1E78) |

Difference: 1° offset only. **Action when on car**: turn wheel exactly straight ahead, log raw bytes, decide.

### Engineering Decision

**Phone CoreMotion is the right path for chassis dynamics**, not OBD:

- 200Hz update rate vs ~50Hz OBD polling
- Better accuracy than ABS module sensors (ECU-internal sensors often have noise/quantization)
- No bandwidth cost on OBD bus (BLE adapter shared with engine PIDs)
- iPhone-native, works without ELM327 connected
- Already implemented in `PhoneSensorProvider`

Only pursue OBD chassis PIDs for data **not derivable from phone**: steering wheel angle (no phone equivalent), battery current (BCM-only).

## Sources

All data in this document comes from open-source community sources:

- **kotchasaan/Ford_OBD2_Smart_Gauge** (GitHub, dual T5/T6 formula library): github.com/kotchasaan/Ford_OBD2_Smart_Gauge
- **saeb.net Ranger Mods** (T6 international PIDs, archived 2024): saeb.net
- WiCAN Ford PID reverse-engineering guide: github.com/meatpiHQ/wican-fw/issues/642
- WiCAN Ford Transit profile: github.com/meatpiHQ/wican-fw/issues/344
- Ford 6.7L Extended PID List: torque-bhp.com community
- Ford Fusion Extended PIDs: 2gfusions.net
- Ranger5G PID discussions: ranger5g.com (Cloudflare-protected; manual fetch only)
- Ranger6G FORScan Spreadsheet: ranger6g.com (Cloudflare-protected; manual fetch only)
- FORScan Ranger Next-Gen modules: forscan.org forum
- CyanLabs FORScan release notes (P703 PCM service from 2.3.63): community.cyanlabs.net
- OBD2-Scantool standard PIDs: github.com/AustinMurphy/OBD2-Scantool
- OBD-II PIDs Wikipedia: en.wikipedia.org/wiki/OBD-II_PIDs
- CSS Electronics OBD2 PID reference: csselectronics.com
