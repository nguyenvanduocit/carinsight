# ELM327 Protocol & AT Commands

## ELM327 là gì?

Microcontroller dịch OBD-II protocols thành UART serial interface đơn giản.
Hỗ trợ mọi OBD-II protocol (CAN, KWP2000, ISO9141, J1850).

## Initialization Sequence

Gửi theo thứ tự:

```
ATZ          → Reset adapter (response: "ELM327 v1.5")
ATE0         → Echo OFF (dễ parse hơn)
ATL0         → Linefeeds OFF
ATS0         → Spaces OFF (optional, giảm data size)
ATH1         → Headers ON (optional, xem full response)
ATSP0        → Auto-detect protocol xe
```

## AT Commands Reference

### General

| Command | Mô tả | Response ví dụ |
|---------|--------|----------------|
| `ATZ` | Reset device | `ELM327 v1.5` |
| `ATI` | Device ID | `ELM327 v1.5` |
| `AT@1` | Device description | `OBDII to RS232` |
| `ATRV` | Read voltage | `12.5V` |

### Display Settings

| Command | Mô tả |
|---------|--------|
| `ATE0` / `ATE1` | Echo OFF/ON |
| `ATL0` / `ATL1` | Linefeeds OFF/ON |
| `ATS0` / `ATS1` | Spaces OFF/ON |
| `ATH0` / `ATH1` | Headers OFF/ON |

### Protocol

| Command | Mô tả |
|---------|--------|
| `ATSP0` | Auto-detect protocol |
| `ATSP6` | Set CAN 11-bit / 500kbps |
| `ATSP7` | Set CAN 29-bit / 500kbps |
| `ATDP` | Display current protocol name |
| `ATDPN` | Display protocol number |

### CAN-Specific

| Command | Mô tả | Ví dụ |
|---------|--------|-------|
| `ATSH xxx` | Set CAN header | `ATSH 7DF` |
| `ATCF xxx` | Set CAN filter | `ATCF 7E8` |
| `ATCM xxxx` | Set CAN mask | `ATCM FFFFF00` |
| `ATCRA xxx` | Set CAN receive address | `ATCRA 7E8` |

### Timing

| Command | Mô tả |
|---------|--------|
| `ATST xx` | Set timeout (hex × 4ms) |
| `ATAT0` | Adaptive timing OFF |
| `ATAT1` | Adaptive timing AUTO1 |
| `ATAT2` | Adaptive timing AUTO2 |

## Gửi OBD-II Request

Format: `[Mode][PID]`

```
01 0C        → Engine RPM
01 0D        → Vehicle Speed
01 05        → Coolant Temp
01 11        → Throttle Position
01 2F        → Fuel Tank Level
03           → Read DTCs
04           → Clear DTCs
09 02        → Read VIN
```

## Parse Response

### Format
```
[Header (if ATH1)] [Mode+0x40] [PID] [Data Bytes]
```

### Ví dụ 1: Engine RPM
```
Request:  01 0C
Response: 41 0C 0F A0

41   = 0x40 + 0x01 (confirm Mode 01)
0C   = PID 0C (confirm RPM)
0F   = A = 15
A0   = B = 160

RPM = ((15 × 256) + 160) / 4 = 1000 rpm
```

### Ví dụ 2: Coolant Temp
```
Request:  01 05
Response: 41 05 5A

5A = 90 decimal
Temp = 90 - 40 = 50°C
```

### Ví dụ 3: Vehicle Speed
```
Request:  01 0D
Response: 41 0D 3C

3C = 60 decimal
Speed = 60 km/h
```

### Ví dụ 4: Read VIN
```
Request:  09 02
Response: 49 02 01 57 42 41 ...
          (multi-frame, 17 ASCII chars)

Decode hex → ASCII: W B A ...
```

## Error Responses

| Response | Nguyên nhân |
|----------|-------------|
| `NO DATA` | ECU không response (PID không supported hoặc timeout) |
| `?` | Command không hợp lệ |
| `UNABLE TO CONNECT` | Không tìm thấy OBD-II protocol |
| `BUS INIT: ...ERROR` | Protocol init fail |
| `CAN ERROR` | Lỗi CAN bus |
| `BUFFER FULL` | Buffer adapter đầy |
| `ACT ALERT` | Activity timeout warning |

## Data Polling Strategy

### Chia PID theo tần suất

**High frequency (5-10 Hz):**
- RPM (`0C`), Speed (`0D`), Throttle (`11`)

**Medium frequency (1-2 Hz):**
- Coolant Temp (`05`), Intake Temp (`0F`), Engine Load (`04`)

**Low frequency (0.1 Hz hoặc on-demand):**
- Fuel Level (`2F`), VIN (`09 02`), DTCs (`03`)

### Best Practices
- Không flood ECU - đợi response trước khi gửi request mới
- Cache static data (VIN, supported PIDs)
- Group request theo priority
- Implement timeout + retry logic
- Default timeout: 200ms, CAN thường < 50ms
