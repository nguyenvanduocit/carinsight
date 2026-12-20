# Multi-Vehicle Support Architecture

How OBD-II apps detect vehicles, discover supported PIDs, and use correct formulas per car.
Based on analysis of open-source projects and commercial apps.

## The Detection Flow

When an OBD app connects to a vehicle, this is the standard sequence:

```
1. ELM327 Init (AT commands)
        ↓
2. Protocol Detection (ATSP0 = auto, or ATSP6 = CAN 500k)
        ↓
3. ECU Discovery (send 0100, multiple ECUs may respond)
        ↓
4. ECU Mapping (identify which ECU is Engine, Transmission, etc.)
        ↓
5. PID Support Discovery (chained bitmask: 0100 → 0120 → 0140 → ...)
        ↓
6. VIN Read (Mode 09 PID 02 → 17-char VIN string)
        ↓
7. VIN Decode (extract manufacturer, model, year from VIN)
        ↓
8. Load Vehicle Profile (manufacturer-specific PIDs, formulas)
        ↓
9. Enhanced PID Scan (try each Mode 22 PID, save what responds)
```

## Step 1-2: Protocol Detection

ELM327 supports automatic protocol detection via `ATSP0`. It tries each protocol until one works:

| Protocol | ELM ID | Description |
|----------|--------|-------------|
| SAE J1850 PWM | 1 | Ford (older) |
| SAE J1850 VPW | 2 | GM (older) |
| ISO 9141-2 | 3 | European/Asian (older) |
| ISO 14230-4 KWP | 4,5 | European/Asian (older) |
| ISO 15765-4 CAN 11-bit 500k | 6 | **Most modern vehicles** |
| ISO 15765-4 CAN 29-bit 500k | 7 | Some trucks |
| ISO 15765-4 CAN 11-bit 250k | 8 | Rare |
| ISO 15765-4 CAN 29-bit 250k | 9 | Rare |

Ford Ranger Next-Gen uses **protocol 6** (CAN 11-bit 500kbaud).

## Step 3-4: ECU Discovery & Mapping

When you send `0100`, **multiple ECUs may respond**. Each ECU has a unique CAN address:

| ECU | TX Address | RX Address | Role |
|-----|-----------|-----------|------|
| PCM (Engine) | 7E0 | 7E8 | Powertrain control |
| TCM (Transmission) | 7E1 | 7E9 | Transmission control |
| Additional ECU | 7E2 | 7EA | Hybrid/auxiliary |

**Mapping heuristic** (used by python-OBD, SwiftOBD2, OpenVehicleDiag):
1. Try to match by known TX_IDs (0x7E0 = engine, 0x7E1 = transmission)
2. If ambiguous: the ECU that reports **the most supported PIDs** is flagged as the engine ECU

```swift
// SwiftOBD2's approach
func populateECUMap(_ messages: [Message]) -> [UInt8: ECUID]? {
    // If only one message → assume engine
    // If multiple → match by known TX_IDs
    // Fallback: most bits set = engine
}
```

## Step 5: PID Support Discovery (Bitmask Chain)

This is **the core mechanism** for knowing which PIDs a car supports. It's standard OBD-II, implemented identically across all projects.

**How it works:**

1. Send `0100` → get 4-byte bitmask for PIDs 01-20
2. If bit 0x20 is set in response, send `0120` → get bitmask for PIDs 21-40
3. If bit 0x40 is set, send `0140` → bitmask for PIDs 41-60
4. Continue through `0160`, `0180`, `01A0`, `01C0`

**Each 4-byte response is a 32-bit bitmask:**

```
Response: BE 3F A8 13
Binary:   10111110 00111111 10101000 00010011
          ↓
PIDs:     01=1 02=0 03=1 04=1 05=1 06=1 07=1 08=0
          09=0 0A=0 0B=1 0C=1 0D=1 0E=1 0F=1 10=1
          11=1 12=0 13=1 14=0 15=1 16=0 17=0 18=0
          19=0 1A=0 1B=0 1C=1 1D=0 1E=0 1F=1 20=1
                                                  ↑ bit 20 set = continue chain
```

**Implementation from python-OBD:**

```python
def __load_commands(self):
    pid_getters = commands.pid_getters()  # [0100, 0120, 0140, ...]
    for get in pid_getters:
        response = self.query(get)
        for i, bit in enumerate(response.value):
            if bit:
                mode = get.mode
                pid = get.pid + i + 1
                if commands.has_pid(mode, pid):
                    self.supported_commands.add(commands[mode][pid])
```

**Implementation from SwiftOBD2:**

```swift
func getSupportedPIDs() async -> [OBDCommand] {
    for pidGetter in OBDCommand.pidGetters {
        let response = try await sendCommand(pidGetter.properties.command)
        let supportedPidsByECU = parseResponse(response)
        let supported = OBDCommand.allCommands
            .filter { supportedPidsByECU.contains(
                String($0.properties.command.dropFirst(2))
            )}
        supportedPIDs.append(contentsOf: supported)
    }
    return Array(Set(supportedPIDs))
}
```

**This only works for standard PIDs (Mode 01).** Enhanced/manufacturer PIDs (Mode 22) require a different approach (see Step 9).

## Step 6-7: VIN Detection & Decode

**Read VIN via OBD-II:**

```
Send: 0902       (Mode 09, PID 02)
Recv: 49 02 01 57 46 30 58 58 47 43 44 ...  (ASCII encoded VIN)
```

**VIN structure (17 characters):**

```
Position:  1-3    4-8     9     10    11    12-17
Content:   WMI    VDS    Check  Year  Plant  Serial
           ↓      ↓             ↓
           World   Vehicle       Model year
           Mfg ID  Descriptor    (A=2010, B=2011, ... N=2022, P=2023, R=2024)
```

**WMI (World Manufacturer ID) - first 3 chars:**

| WMI | Manufacturer |
|-----|-------------|
| 1FA, 1FT, 1FM | Ford (USA) |
| 3FA | Ford (Mexico) |
| WF0 | Ford (Germany) |
| 6FP | Ford (Australia) |
| MNA | Ford (Thailand - Ranger) |
| PE1 | Ford (South Africa) |
| WBA, WBS | BMW |
| 1G1 | Chevrolet |
| JTD | Toyota |
| WVW | Volkswagen |
| 5YJ | Tesla |

**VIN decode gives you:**
- Manufacturer → which enhanced PID set to load
- Model year → which formula variant to use
- Plant code → sometimes affects ECU calibration

**Not all vehicles support Mode 09.** If VIN read fails, apps fall back to manual vehicle selection.

## Step 8: Vehicle Profile Loading

### How Commercial Apps Do It

**OBD Fusion:**
- Has manufacturer add-on packs ($30-75 each)
- On first connect to enhanced network, **scans for supported enhanced PIDs**
- Caches results per vehicle so subsequent connects are instant
- Database filtered by: manufacturer (from VIN WMI), model year, installed options
- User-defined PIDs have fields: Mode, PID number, Equation (using tokens A,B,C,D), min/max, unit, scale/offset

**Torque Pro:**
- Uses CSV files in `.torque/extendedpids/` folder
- Format: `Name, ShortName, ModeAndPID, Equation, MinValue, MaxValue, Units, Header`
- Community shares CSV files per vehicle model on forums
- App includes some built-in manufacturer PIDs

**Car Scanner:**
- Enhanced diagnostics for specific brands
- Automatic vehicle detection via VIN → loads brand-specific module
- Paid add-ons per manufacturer

**FORScan:**
- Ford-specific deep diagnostic tool
- Comprehensive module/PID database maintained by developers
- Scans all modules, shows supported PIDs per module
- Allows reading/writing module configuration

### How Open Source Projects Do It

**OBDb (github.com/OBDb) - Best Reference:**

One GitHub repo per vehicle model. Signal set JSON with year filtering:

```
OBDb/
├── Ford-Mustang/
│   └── signalsets/v3/
│       ├── default.json          # Latest gen fallback
│       └── 2012-2020.json        # Specific year override
├── Ford-Ranger/
│   └── signalsets/v3/
│       └── default.json
├── Toyota-Corolla/
│   └── signalsets/v3/
│       └── default.json
└── SAEJ1979/                     # Standard PIDs (all vehicles)
    └── signalsets/v3/
        └── default.json
```

**OBDb Signal Set v3 JSON Schema:**

```json
{
  "commands": [
    {
      "hdr": "7E0",                    // CAN header (target module)
      "rax": "7E8",                    // Response address
      "cmd": {"22": "0301"},           // Service 22, PID 0301
      "freq": 0.25,                    // Query frequency (Hz)
      "dbgfilter": {                   // Year applicability
        "to": 2011,                    // Earliest year
        "from": 2025,                  // Latest year
        "years": [2013, 2015, 2017]    // Specific years (optional)
      },
      "signals": [
        {
          "id": "[ECU] MAP voltage",   // Internal identifier
          "path": "Engine",            // Category/group
          "name": "Manifold absolute pressure sensor voltage",
          "description": "1V idle, 5V WOT",
          "suggestedMetric": "map",    // For standardized dashboards
          "fmt": {
            "len": 16,                 // Bit length of data
            "max": 5,                  // Maximum scaled value
            "min": 0,                  // Minimum scaled value
            "mul": 0.0009765625,       // Multiplier (raw × mul = value)
            "add": 0,                  // Offset (raw × mul + add = value)
            "bix": 0,                  // Bit index offset
            "unit": "volts"            // Unit string
          }
        }
      ]
    }
  ],
  "signalGroups": [                    // For repeating patterns (battery cells)
    {
      "id": "HVBAT_CMU_MAXTEMP",
      "path": "Battery.Modules",
      "matchingRegex": "CMU(\\d+)_MAXTEMP",
      "name": "HV battery pack max temperature"
    }
  ]
}
```

**Key OBDb design decisions:**
- `cmd` uses `{"serviceId": "pid"}` format - extensible for any UDS service
- `dbgfilter` allows year-based filtering without separate files
- `mul` + `add` is the universal formula: `value = raw_bytes × mul + add`
- `len` in bits allows sub-byte signal extraction (common in CAN)
- Licensed CC BY-SA 4.0 - **we can use this data**

## Step 9: Enhanced PID Discovery (Mode 22)

Unlike standard PIDs, Mode 22 PIDs have **no bitmask discovery mechanism**. Apps use these approaches:

### Approach A: Try-and-Cache (OBD Fusion)

```
1. Load candidate PID list for detected manufacturer
2. For each PID, send request
3. If ECU responds with 62 XX XX (positive), mark as supported
4. If ECU responds with 7F (negative) or no response, mark as unsupported
5. Cache supported set per vehicle
```

**Pros:** Discovers exactly what the vehicle supports
**Cons:** Slow first connection (scanning hundreds of PIDs)

### Approach B: Profile-Based (OBDb, WiCAN)

```
1. Identify vehicle from VIN
2. Load exact profile (JSON) for that make/model/year
3. Only query PIDs listed in profile
```

**Pros:** Fast, no scanning needed
**Cons:** Requires pre-built profiles per vehicle

### Approach C: Brute-Force Scan (Community/Enthusiast)

```
1. Iterate all 65536 possible Mode 22 PIDs (0x0000 to 0xFFFF)
2. Record which ones respond
3. Reverse-engineer formulas by comparing with known values
```

This is how the community builds PID databases. One Ranger owner scanned all 50,000+ PIDs and found ~24 responding.

## PID Data Model Comparison (Open Source)

| Aspect | python-OBD | SwiftOBD2 | OBDb | OpenVehicleDiag |
|--------|-----------|-----------|------|-----------------|
| **PID Model** | Class + function decoder | Enum + computed properties | JSON command/signal | Vec of closure converters |
| **Storage** | Flat Python lists by mode | Swift enum extensions | JSON files per vehicle | Vec indexed by PID |
| **Decoder** | Function reference | Enum → decoder instance | `mul` + `add` formula | Closure `Fn(f32×4) → f32` |
| **Discovery** | Chained bitmask | Chained bitmask | Profile-based (year filter) | Chained bitmask |
| **Multi-Vehicle** | None | Garage (UserDefaults) | 1 repo per model | ECUVariantDefinition |
| **Mfg PIDs** | Custom OBDCommand | Not supported | JSON per model | JSON session files |
| **Min/Max** | Not stored | In CommandProperties | In signal `fmt` | In PidConvert.bounds |
| **Unit Convert** | External (pint) | Built-in metric/imperial | Unit string only | Hardcoded in closures |

## VIN Decoder (Simplified)

```swift
struct VINDecoder {
    static func manufacturer(from vin: String) -> String? {
        let wmi = String(vin.prefix(3))
        switch wmi {
        case "1FA", "1FT", "1FM", "3FA", "WF0", "6FP", "MNA", "PE1":
            return "Ford"
        case "1G1", "1GC", "1GT": return "Chevrolet"
        case "JTD", "JTE", "4T1": return "Toyota"
        case "WBA", "WBS": return "BMW"
        case "WVW", "WV1": return "Volkswagen"
        case "5YJ", "7SA": return "Tesla"
        // ... add more as needed
        default: return nil
        }
    }

    static func year(from vin: String) -> Int? {
        guard vin.count >= 10 else { return nil }
        let yearChar = vin[vin.index(vin.startIndex, offsetBy: 9)]
        let yearMap: [Character: Int] = [
            "A": 2010, "B": 2011, "C": 2012, "D": 2013,
            "E": 2014, "F": 2015, "G": 2016, "H": 2017,
            "J": 2018, "K": 2019, "L": 2020, "M": 2021,
            "N": 2022, "P": 2023, "R": 2024, "S": 2025,
            "T": 2026, "V": 2027, "W": 2028, "X": 2029,
            "Y": 2030,
        ]
        return yearMap[yearChar]
    }
}
```

## Key Takeaways

1. **PID discovery (bitmask) is universal** - All apps and libraries use the same chained approach for Mode 01. SwiftOBD2 already implements this correctly.

2. **Enhanced PIDs need try-and-cache** - There's no bitmask for Mode 22. Scan once, cache per vehicle.

3. **VIN is the key** - 3 characters (WMI) identify the manufacturer. This determines which enhanced PID set to load.

4. **OBDb is the best open-source PID database** - CC BY-SA licensed, JSON format, per-model repos with year filtering. We should leverage this.

5. **The formula `value = raw × multiplier + offset`** covers 90% of PIDs. Only complex multi-byte PIDs need expression strings.

6. **Profile-based loading > brute-force scanning** - Knowing the vehicle model lets us skip scanning 65k PIDs and only try known candidates.

7. **SwiftOBD2 needs enhancement** - Add Mode 22 support, VIN-based detection, and a profile loading system. The existing architecture (enums, Garage, decoders) is solid to build on.

## Sources

- python-OBD: github.com/brendan-w/python-OBD
- SwiftOBD2: github.com/kkonteh97/SwiftOBD2
- OpenVehicleDiag: github.com/rnd-ash/OpenVehicleDiag
- OBDb: github.com/OBDb (CC BY-SA 4.0)
- ELM327-emulator: github.com/Ircama/ELM327-emulator
- OBD Fusion docs: obdsoftware.net
- Sidecar extended PIDs: sidecar.clutch.engineering/scanning/extended-pids
- WiCAN firmware: github.com/meatpiHQ/wican-fw
- OBD-II PIDs Wikipedia: en.wikipedia.org/wiki/OBD-II_PIDs
