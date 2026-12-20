# OBD-II PIDs (Parameter IDs)

## Response Format

- Response bytes: A, B, C, D (thứ tự byte)
- Big-endian: MSB first
- 2-byte value: `(A × 256) + B`
- Response prefix: `4X PID [data]` (X = mode number)
  - Ví dụ: `41 0C` = response cho Mode 01, PID 0C

## Mode 01 - Current Data (Real-time)

### Engine Core

| PID | Tên | Bytes | Công thức | Range | Đơn vị |
|-----|-----|-------|-----------|-------|--------|
| `00` | PIDs Supported 01-20 | 4 | Bit-encoded | - | - |
| `01` | Monitor Status | 4 | Bit-encoded | - | - |
| `04` | Engine Load | 1 | `A × 100 / 255` | 0-100 | % |
| `05` | Coolant Temp | 1 | `A - 40` | -40 to 215 | °C |
| `0B` | Intake Manifold Pressure | 1 | `A` | 0-255 | kPa |
| `0C` | Engine RPM | 2 | `((A×256)+B) / 4` | 0-16383.75 | rpm |
| `0D` | Vehicle Speed | 1 | `A` | 0-255 | km/h |
| `0E` | Timing Advance | 1 | `(A-128) / 2` | -64 to 63.5 | ° before TDC |
| `0F` | Intake Air Temp | 1 | `A - 40` | -40 to 215 | °C |
| `10` | MAF Air Flow Rate | 2 | `((A×256)+B) / 100` | 0-655.35 | g/s |
| `11` | Throttle Position | 1 | `A × 100 / 255` | 0-100 | % |

### Fuel System

| PID | Tên | Bytes | Công thức | Range | Đơn vị |
|-----|-----|-------|-----------|-------|--------|
| `06` | Short Term Fuel Trim Bank 1 | 1 | `(A-128) × 100/128` | -100 to +99.22 | % |
| `07` | Long Term Fuel Trim Bank 1 | 1 | `(A-128) × 100/128` | -100 to +99.22 | % |
| `08` | Short Term Fuel Trim Bank 2 | 1 | `(A-128) × 100/128` | -100 to +99.22 | % |
| `09` | Long Term Fuel Trim Bank 2 | 1 | `(A-128) × 100/128` | -100 to +99.22 | % |
| `0A` | Fuel Pressure (gauge) | 1 | `A × 3` | 0-765 | kPa |
| `22` | Fuel Rail Pressure | 2 | `((A×256)+B) × 0.079` | 0-5177 | kPa |
| `23` | Fuel Rail Gauge Pressure | 2 | `((A×256)+B) × 10` | 0-655350 | kPa |
| `2F` | Fuel Tank Level | 1 | `A × 100 / 255` | 0-100 | % |

### Oxygen Sensors

| PID | Tên | Bytes | Notes |
|-----|-----|-------|-------|
| `14`-`1B` | O2 Sensor Voltage (8 sensors) | 2 | Voltage + fuel trim |
| `24`-`2B` | O2 Sensor Wide Range (8 sensors) | 4 | Lambda ratio + current |

### Catalyst

| PID | Tên | Bytes | Công thức | Đơn vị |
|-----|-----|-------|-----------|--------|
| `3C` | Catalyst Temp B1S1 | 2 | `((A×256)+B)/10 - 40` | °C |
| `3D` | Catalyst Temp B2S1 | 2 | `((A×256)+B)/10 - 40` | °C |
| `3E` | Catalyst Temp B1S2 | 2 | `((A×256)+B)/10 - 40` | °C |
| `3F` | Catalyst Temp B2S2 | 2 | `((A×256)+B)/10 - 40` | °C |

## Mode 09 - Vehicle Information

| PID | Tên | Format |
|-----|-----|--------|
| `02` | VIN | 17 ký tự ASCII |
| `04` | Calibration ID | Software version ECU |
| `06` | CVN | Checksum verify |
| `0A` | ECU Name | Identifier |

## DTC Format (Mode 03, 07, 0A)

Mỗi DTC = 2 bytes, decode thành 5 ký tự:

```
Byte 1 high nibble → Loại:
  00 = P0xxx (Powertrain, generic)
  01 = P1xxx (Powertrain, manufacturer)
  10 = P2xxx (Powertrain, generic)
  11 = P3xxx (Powertrain, manufacturer)

Byte 1 low nibble → Ký tự thứ 2
Byte 2 → 2 ký tự cuối (hex)

Ví dụ: 01 03 → P0103 (Mass Air Flow Circuit High)
```

Prefix theo system:
- `P` = Powertrain
- `B` = Body
- `C` = Chassis
- `U` = Network/Communication

## Readiness Monitors (PID 01)

### Continuous (luôn chạy)
- Misfire detection
- Fuel system
- Comprehensive component

### Non-continuous (cần drive cycle)
- Catalyst efficiency
- O2 sensor performance
- EVAP system
- EGR system
- Secondary air system

## Manufacturer-Specific PIDs

### Truy cập qua Service 22
- Dùng 2-byte Data Identifier (DID)
- Format: `22 [DID_high] [DID_low]`
- Không chuẩn hóa, mỗi hãng khác nhau

### Dữ liệu mở rộng có thể đọc được
- Nhiệt độ hộp số
- Turbo boost pressure
- Dữ liệu từng cylinder
- Battery management (hybrid/EV)
- Steering angle
- HVAC controls

### Nguồn tham khảo
- OBDb GitHub repositories
- Torque Pro custom PID database
- Car Scanner community
- Reverse engineering forums
