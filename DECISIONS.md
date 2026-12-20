# CarInsight — Quyết định kiến trúc

Thiết bị theo dõi hoạt động xe, chạy độc lập trên ESP32, không phụ thuộc điện thoại.

## Mục tiêu

Ghi lại **mọi hoạt động** của xe, tự động, 24/7, không cần mở app hay thao tác gì khi lên xe.

## Xe mục tiêu

| | |
|---|---|
| Model | Ford Ranger Next-Gen (T6.2) |
| Động cơ | 2.0L EcoBlue |
| Thị trường | Thái Lan (WMI `MNA`) |
| Năm | 2022–2026 |
| Giao thức chẩn đoán | ISO 15765-4, CAN 11-bit 500 kbaud (protocol 6) |
| Module | PCM `7E0` · TCM `7A0` · ABS `760` · BCM `726` |

## Quyết định đã chốt

| Quyết định | Nội dung |
|---|---|
| Nền tảng | ESP32, thiết bị độc lập cắm cổng OBD-II |
| Giao diện | Không có app di động |
| Độ sâu dữ liệu | CAN raw sniffing — mục tiêu là toàn bộ traffic trên bus, không chỉ standard PID |
| Kênh dữ liệu | Log vào SD card khi lái, tự upload qua WiFi khi xe về nhà |
| Lộ trình thu thập | Phase 1 dùng adapter BLE ELM327 sẵn có → Phase 2 chuyển sang CAN raw |
| Lưu trữ ở nhà | **File trên server, không database.** Không dựng Grafana/HA/TimescaleDB cho tới khi có nhu cầu cụ thể |
| Phạm vi | Nhiều node độc lập (OBD, rung động cơ, hành trình phuộc), mỗi node tự log, đồng bộ thời gian qua ESP-NOW |

**Vì sao rời khỏi kiến trúc app iOS**: iOS đình chỉ tiến trình sau ~30 giây ở background, và force-quit thì dừng hoàn toàn mọi hoạt động. Kiến trúc đó phải dùng GPS luôn bật để giữ tiến trình sống — vừa tốn 20–30% pin mỗi giờ, vừa là lý do Apple từ chối app. Mục tiêu "mọi hoạt động" không đạt được trên nền tảng đó.

## Phát hiện kỹ thuật

### 1. Ranger Next-Gen dùng CAN FD → không dùng TWAI của ESP32

TWAI tích hợp trong ESP32/S3 chỉ hỗ trợ CAN 2.0B classic. Gặp frame CAN FD, nó không đọc thiếu mà báo lỗi bus và mù hoàn toàn. comma.ai yêu cầu panda hỗ trợ CAN FD cho dòng Ford này.

→ Dùng **MCP2518FD** (SPI, ~$6): đọc được cả classic CAN lẫn CAN FD, nên không cần biết trước bus xe là loại nào.

*Độ tin cậy: MEDIUM-HIGH. Bản Thái 2.0L EcoBlue có thể không có gói Mobileye Q4/BlueCruise — phải đo trên xe mới chắc.*

### 2. Cổng OBD-II chỉ lộ một bus

Các bus còn lại nằm sau panel nội thất, phải tap dây trực tiếp.

| Qua cổng OBD (dễ, rút ra được) | Cần tap thêm bus (bán cố định) |
|---|---|
| RPM, tốc độ, ga, phanh, số, vô-lăng, động cơ, ADAS | cửa, khoá, đèn, xi-nhan, gạt mưa, ghế, điều hoà, cốp |

*Độ tin cậy: MEDIUM.*

### 3. DBC đã tồn tại — không phải reverse-engineer từ đầu

**Ford Ranger 2024** có trong `opendbc/docs/CARS.md` (upstream, comma.ai đã support). Phần lớn tín hiệu powertrain/ADAS decode được ngay bằng `ford_lincoln_base_pt.dbc`.

*Độ tin cậy: HIGH — đọc trực tiếp từ repo.*

### 4. Nguồn điện là rủi ro lớn nhất, không phải CAN

Pin 16 cổng OBD-II có 12V thường trực kể cả khi tắt máy.

- ESP32 chạy WiFi hút ~50–80mA từ 12V → ~1.7Ah/ngày. Ắc-quy 60Ah chỉ dùng được ~20% trước khi không đề nổi → **khoảng 1 tuần đỗ xe là xe chết máy**.
- DevKit ở deep sleep vẫn hút ~20mA vì USB-serial + LDO trên board. Con số 10µA trong datasheet là của SoC trần.
- Giải pháp: comparator TLV3011 so điện áp ắc-quy, >13.0V (alternator đang chạy) mới kéo chân EN của buck. Xe tắt máy → ESP32 mất điện hoàn toàn, chỉ comparator hút ~10µA.

**Gate bắt buộc: đo bằng ampe kế thật, <1mA khi xe tắt. Chưa đo được thì không lắp lên xe.**

## Kiến trúc

Lớp thu thập tách rời khỏi phần còn lại, để thay được mà không đụng gì phía sau:

```
[ Thu thập ]  →  [ Ring buffer ]  →  [ SD log ]  →  [ WiFi sync ]  →  [ File trên server ]
     ↑                        phần này giống nhau ở mọi phương án thu thập
     │
 Phase 1: BLE ELM327 (dùng adapter sẵn có)
 Phase 2: MCP2518FD CAN raw
```

Mọi node đều dùng chung chuỗi này — chỉ khác lớp thu thập. Node rung cắm ADXL345, node phuộc cắm IMU, node OBD cắm adapter hoặc CAN. Phần đệm, ghi thẻ, đồng bộ WiFi viết một lần, dùng cho tất cả.

```
        ┌─ node OBD (đồng hồ chủ) ──┐
ESP-NOW │  node rung động cơ        │ mỗi node → SD riêng → WiFi → server
timestamp─ node phuộc               │              ghép theo timestamp
        └───────────────────────────┘
```

Phase 1 chứng minh toàn bộ chuỗi chạy được — quản lý nguồn, log không hỏng khi tắt máy đột ngột, sync WiFi. Đó là phần rủi ro thật. Phase 2 thay đúng lớp thu thập, không đụng phần còn lại.

Lớp thu thập lộ ra đúng một interface: **nguồn phát ra các bản ghi `(timestamp, key, value)`**. ELM327 sinh ra chúng bằng cách poll PID; CAN raw sinh ra chúng bằng cách decode frame. Mọi thứ phía sau chỉ thấy interface này.

Ở nhà chỉ nhận và cất file — không database, không dịch vụ thường trú. ESP32 đẩy file qua HTTP POST tới một endpoint tối giản, server ghi thẳng vào thư mục theo ngày.

## Mở rộng: mạng nhiều node cảm biến

Ngoài dữ liệu OBD, hệ thống sẽ có thêm các mạch độc lập đo những thứ xe không tự báo:

| Node | Đo gì | Dùng để |
|---|---|---|
| OBD (node chính) | PID → CAN raw | Động cơ, hộp số, ADAS |
| Rung động cơ | Gia tốc 3 trục @3200Hz | Misfire, mất cân bằng, chân máy lỏng, mòn bạc |
| Hành trình phuộc | Chuyển động tương đối thân xe ↔ bánh | Tần số dao động, tỉ số giảm chấn, độ xóc mặt đường |

### Vấn đề then chốt: đồng bộ thời gian

Dữ liệu nhiều node chỉ có giá trị khi **tương quan được với nhau** — rung ở dải RPM nào, phuộc phản ứng ra sao ở tốc độ nào. Muốn vậy mọi node phải chung một trục thời gian.

Rung động cơ ở 100Hz có chu kỳ 10ms. **Lệch đồng hồ 10ms là lệch trọn một chu kỳ** — mọi phân tích pha trở nên vô nghĩa. Đây là ràng buộc cứng, không phải chi tiết tinh chỉnh.

Giải pháp: node OBD làm đồng hồ chủ, phát beacon **ESP-NOW** định kỳ mang timestamp. ESP-NOW là giao thức peer-to-peer của Espressif, độ trễ ~1–3ms, không cần WiFi AP. Khi node OBD có GPS, dùng luôn tín hiệu PPS làm nguồn thời gian chuẩn — chính xác tới micro giây.

### Mỗi node tự log, không truyền dữ liệu thô qua sóng

Một node rung sinh 3 trục × 3200Hz × 2 byte ≈ **19 KB/s (152 kbps)**. Thông lượng thực tế của ESP-NOW chỉ khoảng 100–200 kbps — một node đã lấp kín, chưa kể node phuộc.

Nên: **mỗi node ghi thẳng xuống thẻ SD của chính nó.** Sóng chỉ mang timestamp đồng bộ và tín hiệu sống. Về nhà, mỗi node đẩy file riêng lên server, ghép lại theo timestamp.

Điều này giữ nguyên nguyên tắc "file trên server, không database" — chỉ là nhiều luồng file thay vì một.

### Ràng buộc vật lý của node phụ

- **Node động cơ**: linh kiện thường chịu tới 85°C, bề mặt block máy vượt xa mức đó. Gắn ở **chân máy**, không gắn lên block — vẫn đo được rung truyền qua mà không nướng chín cảm biến.
- **Node gầm xe**: nước, bùn, đá văng. Cần hộp kín và đầu nối chống nước.
- **Nguồn điện**: gầm xe và khoang máy không có sẵn 12V tiện lấy. Phải đi dây từ khoang lái hoặc dùng pin — quyết định sau khi node OBD đã chạy ổn.

### Đo hành trình phuộc — bắt đầu bằng IMU

Ba cách, xếp theo thứ tự nên thử:

1. **Hai IMU** (một trên thân xe, một trên càng A) — không cần gá cơ khí, cho tần số dao động và tỉ số giảm chấn qua phân tích phổ. Bắt đầu ở đây.
2. **Biến trở tuyến tính** gắn song song phuộc — chuẩn motorsport, đo hành trình tuyệt đối và biểu đồ vận tốc nén/trả. Chính xác nhất, nhưng phải chế gá và đắt.
3. **Laser ToF VL53L1X** — chỉ 50Hz, trong khi vận tốc nén/trả cần ≥200Hz. **Không đủ nhanh**, ghi lại để khỏi mua nhầm.

Chi tiết linh kiện, giá và nguồn mua nằm ở [`SHOPPING.md`](SHOPPING.md).

### Giới hạn của ELM327 ở Phase 1

Là scan tool request-response, không phải bus monitor. Chỉ trả lời PID được hỏi, không thấy traffic giữa các ECU. Throughput ~10–20 query/giây tổng (chia cho số PID cần). Lệnh `ATMA` trên chip thật có nghe bus, nhưng output ASCII không kham nổi vài nghìn frame/giây và adapter clone thường hỏng lệnh này.

## Chọn vi điều khiển: ESP32-S3 N16R8

Danh sách linh kiện, giá và nguồn mua nằm ở [`SHOPPING.md`](SHOPPING.md) — file đó là nguồn chuẩn, tài liệu này chỉ ghi lý do chọn.

| Nhu cầu | ESP32-S3 N16R8 |
|---|---|
| BLE central → adapter ELM327 (Phase 1) | ✓ |
| PSRAM 8MB → đệm burst CAN (Phase 2) | ✓ |
| SPI cho CAN controller + thẻ SD | ✓ |
| TWAI sẵn có → dùng ngay nếu bus là classic CAN | ✓ |
| USB-OTG nguyên bản → nạp và gỡ lỗi thẳng qua cáp USB | ✓ |
| Lệnh vector → FFT thời gian thực cho node rung | ✓ |
| Vòng đời cung ứng còn dài | ✓ |

Thiết bị này chạy nhiều năm, nên tiêu chí là **tuổi thọ và khả năng gỡ lỗi**, không phải giá. Chênh lệch vài chục nghìn giữa các dòng là vô nghĩa so với thời gian mất vì một board khó nạp hoặc ngừng sản xuất.

Không chọn ESP32-P4 (không có radio, cần thêm chip đồng xử lý, thừa năng lực đồ hoạ không dùng đến) và không chọn ESP32-C5 (Wi-Fi 6 băng 5GHz chỉ rút ngắn thời gian đồng bộ vài chục giây trong khi xe đỗ ở nhà hàng tiếng, đổi lại hệ sinh thái non hơn).

Node phụ dùng **ESP32-C3 SuperMini** — nhỏ, đủ cho một cảm biến kèm ESP-NOW.

**Tiền nên tiêu vào đâu:** thẻ nhớ high-endurance, mạch nguồn, vỏ và đầu nối. Đó là ba thứ quyết định thiết bị sống được bao lâu — không phải vi điều khiển.

## Môi trường phát triển

| | |
|---|---|
| Framework | ESP-IDF **v5.5.5** tại `$IDF_PATH` |
| Target | esp32s3 |
| Mã nguồn | [`firmware/obd-node/`](firmware/obd-node/) |

Chọn v5.5.5 thay vì v6.0.2: hệ sinh thái component và ví dụ BLE/thẻ nhớ hiện vẫn xoay quanh nhánh 5.x, ít bất ngờ khi phát triển. Nâng lên 6.x sau là việc dễ, không phải quyết định một chiều.

### Rủi ro phần cứng phát hiện khi thiết kế mạch đo

Hệ điện ô tô sinh xung *load dump* khi ngắt tải đột ngột — điện áp vọt lên 40V trở lên trong vài chục mili giây. Qua cầu phân áp 100k/22k, 40V thành 7.2V vào thẳng chân GPIO và giết vi điều khiển.

**Bắt buộc mắc diode zener 3.3V** từ chân đo xuống mát. Điện trở 100kΩ phía trên đã hạn dòng đủ để zener gánh xung.

## Ràng buộc an toàn

- **LISTEN-ONLY bắt buộc** ở giai đoạn sniff CAN (Phase 2). MCP2518FD hỗ trợ chế độ này: không ACK, không phát gì lên bus. Firmware phát frame sai lên bus xe đang chạy là chuyện nghiêm trọng.
- Ghi SD phải sống sót khi mất điện đột ngột: tụ 470µF giữ ~200ms + fsync theo block. Áp dụng cho cả hai phase.

### Định dạng log theo phase

| | Phase 1 (ELM327) | Phase 2 (CAN raw) |
|---|---|---|
| Lưu lượng | ~15–20 PID @ 1Hz ≈ vài KB/phút | 50–150 MB/giờ *(MEDIUM)* |
| Định dạng | **JSONL** — đọc được bằng mắt, debug dễ | **Binary** — text phình gấp 3–4 lần |
| Thẻ 32GB chứa được | hàng năm trời | 200–600 giờ lái |

Phase 1 dùng JSONL. Định dạng binary chỉ xuất hiện khi lưu lượng CAN raw thật sự đòi hỏi — không viết trước.

## Câu hỏi còn mở

- Bus trên cổng OBD của xe này là classic CAN hay CAN FD? Baudrate thật? Tải bao nhiêu frame/giây? → **Chỉ đo trên xe mới trả lời được.** Mọi con số trong tài liệu này phụ thuộc kết quả đó. Câu hỏi này thuộc Phase 2.
- Xe có secure gateway hạn chế truy cập không?
- Adapter ELM327 hiện tại là model nào? Cần biết GATT service/characteristic UUID để ESP32 nối BLE.
- Máy nào ở nhà đóng vai trò server nhận file?

## Tài sản mang sang

| Tệp | Nội dung |
|---|---|
| `data/ford_ranger_t6_2.json` | Enhanced PID Ford kèm công thức + header module |
| `docs/ford-pid-datasheet.md` | Datasheet PID Ford (Mode 01 + Mode 22) |
| `docs/obd2-pids.md` | Công thức PID chuẩn, định dạng DTC |
| `docs/obd2-protocols.md` | 5 giao thức OBD-II, diagnostic mode |
| `docs/elm327-protocol.md` | Lệnh AT, chuỗi khởi tạo, chiến lược polling |
| `docs/vehicle-detection.md` | Dò giao thức, ECU discovery, PID bitmask chain, VIN decode |
| `docs/references.md` | Thư viện và tài liệu tham khảo |

## Nguồn

- [opendbc — CARS.md](https://github.com/commaai/opendbc/blob/master/docs/CARS.md) — xác nhận Ford Ranger 2024 được support upstream
- [openpilot Wiki — Ford](https://github.com/commaai/openpilot/wiki/Ford) — nền tảng Mobileye Q4 dùng CAN FD
- [Ranger6G — Openpilot trên Ranger 2024](https://www.ranger6g.com/forum/threads/openpilot-on-24-ford-ranger-limited-plus.9336/) — một bus lộ ra ở cổng OBD, các bus khác sau panel
