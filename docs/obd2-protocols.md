# OBD-II Protocols

## 5 Protocol chuẩn

### ISO 15765-4 (CAN Bus) - Quan trọng nhất
- **Bắt buộc mọi xe US từ 2008**
- 2 variant: CAN 11/500 (11-bit, phổ biến) và CAN 29/500 (29-bit, truck/van)
- Tốc độ: 500 kbps
- Functional addressing: `0x7DF` (11-bit), `0x18DB33F1` (29-bit)

### ISO 9141-2
- Xe châu Á (Toyota, Honda, Nissan) trước 2008
- Tốc độ: 10.4 kbps
- K-LINE / L-LINE

### ISO 14230-4 (KWP2000)
- Xe châu Âu trước 2008
- Tương tự ISO 9141-2, message tối đa 255 bytes
- Tốc độ: 10.4 kbps

### SAE J1850 PWM
- Ford trước 2008
- 2 dây, 41.6 kbps

### SAE J1850 VPW
- GM trước 2008
- 1 dây, 10.4 kbps

## Diagnostic Modes (Services)

| Mode | Tên | Mô tả |
|------|-----|--------|
| `01` | Current Data | Dữ liệu sensor real-time |
| `02` | Freeze Frame | Snapshot khi DTC được set |
| `03` | Stored DTCs | Mã lỗi đã xác nhận |
| `04` | Clear DTCs | Xóa mã lỗi + freeze frame |
| `05` | O2 Sensor Monitoring | Kết quả test O2 sensor |
| `06` | Test Results | Monitoring các component khác |
| `07` | Pending DTCs | Mã lỗi phát hiện nhưng chưa xác nhận |
| `08` | Control Operations | Điều khiển on-board components |
| `09` | Vehicle Info | VIN, calibration ID, ECU name |
| `0A` | Permanent DTCs | Không thể xóa bằng scan tool |

## Tương thích theo hãng xe

### 2008+ (Mọi hãng): CAN protocol → tương thích tuyệt vời

### Pre-2008

| Hãng | Protocol | Tương thích |
|------|----------|-------------|
| Toyota, Honda, Nissan, Mazda, Subaru | ISO 9141-2 / KWP2000 | Tốt |
| Ford, Lincoln, Mercury | J1850 PWM | Tốt |
| GM, Chevrolet | J1850 VPW | Tốt |
| Chrysler, Dodge, Jeep | ISO 9141-2 / J1850 VPW | Trung bình |
| VW, Audi, BMW, Mercedes, Porsche | KWP2000 | Cần adapter tốt |
