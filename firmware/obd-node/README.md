# Node OBD

Thiết bị cắm cổng OBD-II, tự ghi hoạt động của xe xuống thẻ nhớ.

## Trạng thái

Chuỗi lõi đã chạy được mà chưa cần adapter OBD nào: theo dõi điện áp ắc-quy → tự mở phiên ghi khi máy nổ → ghi JSONL xuống thẻ → đóng phiên khi máy tắt.

Chính điện áp ắc-quy là bản ghi đầu tiên, nên toàn bộ đường đi dữ liệu kiểm chứng được ngay trên bàn bằng một nguồn điện chỉnh được — không cần ra xe, không cần adapter.

Chưa có: nguồn ELM327 qua BLE, đồng bộ WiFi, GPS.

## Phần cứng

| | |
|---|---|
| Board | ESP32-S3-DevKitC-1 **N16R8** (16MB flash, 8MB PSRAM octal) |
| Thẻ nhớ | Module micro SD giao tiếp SPI |
| Đo điện áp | Cầu phân áp 100kΩ / 22kΩ từ 12V |

### Chân cắm

| Chức năng | GPIO |
|---|---|
| Đo điện áp ắc-quy | 4 (ADC1_CH3) |
| SD — CS | 10 |
| SD — MOSI | 11 |
| SD — CLK | 12 |
| SD — MISO | 13 |

**Tránh GPIO 33–37** — bản N16R8 đã dùng chúng cho PSRAM octal.

### Cầu phân áp

```
12V ─── 100kΩ ───┬─── 22kΩ ─── GND
                 │
              GPIO4
```

Hệ số 22/122 = 0.180. Ở 14.4V (máy phát đang chạy) chân đo thấy 2.60V, nằm gọn trong dải ADC với mức suy giảm 12dB.

Kiểm chứng công thức trên toàn dải làm việc:

| Điện áp ắc-quy | Chân GPIO4 | Trong dải ADC |
|---|---|---|
| 12.70V (nghỉ) | 2290 mV | ok |
| 13.30V (ngưỡng tắt) | 2398 mV | ok |
| 13.60V (ngưỡng nổ) | 2452 mV | ok |
| 14.40V (đang sạc) | 2597 mV | ok |
| 16.00V (bất thường) | 2885 mV | sát trần |

### Hiệu chuẩn ADC là bắt buộc

Hai ngưỡng cách nhau 300mV phía ắc-quy, nhưng qua cầu phân áp chỉ còn **54mV tại chân ADC** — sai số cho phép **±27mV**. ADC chưa hiệu chuẩn lệch xa hơn thế, và sẽ đọc "vừa tắt máy" thành "đang nổ".

Vì vậy `power_init()` **trả lỗi và dừng hẳn** nếu chip không có dữ liệu hiệu chuẩn trong eFuse, thay vì chạy tiếp bằng công thức xấp xỉ. Chạy với số đo không đáng tin còn tệ hơn dừng: thiết bị sẽ ghi sai và rút cạn ắc-quy lúc xe đỗ mà không ai biết.

Chip ESP32-S3 chính hãng đều được nạp hiệu chuẩn từ nhà máy. Nếu gặp lỗi này, gần như chắc chắn là hàng giả.

### Bắt buộc: bảo vệ chân đo

Hệ điện ô tô có xung *load dump* — khi ngắt tải đột ngột, điện áp có thể vọt lên **40V trở lên** trong vài chục mili giây. Qua cầu phân áp, 40V thành **7.2V** đưa thẳng vào GPIO4 và giết con ESP32.

Mắc thêm, ngay tại chân đo:

```
12V ─── 100kΩ ───┬─── 22kΩ ─── GND
                 │
                 ├─── zener 3.3V ─── GND
                 │
              GPIO4
```

Điện trở 100kΩ phía trên đã hạn dòng đủ để zener gánh được xung. Đây không phải tuỳ chọn — thiếu nó thì board hỏng ngay lần xe có xung đầu tiên.

## Build và nạp

Đặt biến môi trường `IDF_PATH` trỏ đến thư mục cài ESP-IDF trước khi chạy các lệnh sau.

```bash
. "$IDF_PATH/export.sh"
idf.py set-target esp32s3
idf.py build
idf.py -p /dev/cu.usbmodem* flash monitor
```

Board có USB-OTG nguyên bản nên nạp thẳng qua cổng USB, không cần mạch UART rời.

## Kiểm chứng trên bàn

Không cần xe, chỉ cần một nguồn điện chỉnh được:

1. Cấp **13.0V** → log báo máy tắt, không có phiên ghi nào mở. Đây chính là mức điện tích bề mặt của xe vừa tắt máy — thiết bị phải im lặng ở mức này
2. Tăng lên **14.2V** → log báo `máy nổ`, tệp `sess0001.jsonl` xuất hiện trên thẻ
3. Để vài chục giây → mỗi giây một dòng `{"t":...,"k":"batt_v","v":14.2}`
4. **Hạ xuống 13.0V rồi nâng lại 14.2V trong vòng 30 giây** → log báo chờ xác nhận rồi huỷ đếm; phiên **không** được đóng. Đây là tình huống tải nặng đóng vào lúc đang chạy
5. Hạ về **13.0V** và giữ nguyên → sau 60 giây log báo `máy tắt`, phiên đóng, báo số bản ghi bị bỏ
6. **Rút nguồn đột ngột giữa lúc đang ghi** → cắm lại, tệp cũ vẫn phải đọc được, chỉ mất vài dòng cuối

Bước 4 kiểm tra logic chống sụt áp nhất thời. Bước 6 quan trọng nhất — dù xe tắt máy có báo trước bằng điện áp, mất điện đột ngột vẫn xảy ra khi tháo cọc ắc-quy hoặc đứt cầu chì.

## Ngưỡng phát hiện máy nổ

Cổng OBD-II có 12V thường trực kể cả khi tắt máy, và các ECU còn thức thêm một lúc trước khi ngủ. "Mất điện" không bao giờ là tín hiệu dùng được — dấu hiệu đáng tin là máy phát điện đang chạy hay không.

Nhưng ngưỡng phải chọn theo thực tế ắc-quy, không theo mức nghỉ trong sách:

| Trạng thái | Điện áp |
|---|---|
| Máy nổ, máy phát chạy | 13.8 – 14.7V |
| **Vừa tắt máy** | **12.9 – 13.2V** — điện tích bề mặt, giảm dần |
| Sau 30 phút đến vài giờ | 12.6 – 12.8V |

Ắc-quy vừa được sạc giữ **điện tích bề mặt** hàng chục phút. Nếu lấy mức nghỉ 12.7V làm mốc, thiết bị sẽ tưởng máy còn nổ suốt thời gian đó — vẫn ghi, vẫn rút điện, đúng thứ mà cả thiết kế nguồn sinh ra để tránh.

Nên ngưỡng đặt cao hơn hẳn vùng điện tích bề mặt:

| | |
|---|---|
| Bật (máy nổ) | ≥ 13.6V — kết luận ngay |
| Tắt | < 13.3V **liên tục 60 giây** |

Yêu cầu 60 giây liên tục chống hai thứ: sụt áp nhất thời khi tải nặng đóng vào (quạt, đề, điều hoà), và dao động quanh ngưỡng khi điện tích bề mặt đang tan. Điện áp hồi lên trên 13.3V thì phép đếm bị huỷ.

Khi nguồn OBD hoạt động, **vòng tua bằng 0** mới là dấu hiệu trực tiếp và đáng tin nhất; điện áp lúc đó lùi về vai trò dự phòng.

## Cấu trúc

| Tệp | Trách nhiệm |
|---|---|
| `source.h` | Interface lớp thu thập. Mọi nguồn đều phát ra `(thời điểm, khoá, giá trị)` |
| `power.c` | Đo điện áp ắc-quy, suy ra trạng thái máy |
| `logger.c` | Hàng đợi + task ghi thẻ, ép xuống thẻ theo khối |
| `main.c` | Nối lại: theo dõi trạng thái máy, đóng mở phiên ghi |

Lớp thu thập tách rời phần còn lại. Đổi từ ELM327 sang CAN raw chỉ thay phần sau `source.h`, không đụng đệm, ghi thẻ hay đồng bộ.

## Việc tiếp theo

1. Mạch so sánh cắt nguồn khi xe tắt máy — **cổng đo bắt buộc: dưới 1mA**
2. Nguồn ELM327 qua BLE
3. Đồng bộ WiFi: đẩy tệp lên server khi xe về nhà
4. GPS
