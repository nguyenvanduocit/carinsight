# Linh kiện — nguồn mua và giá

Giá khảo sát ngày 2026-08-04. Nguồn chính: [Điện Tử Đức Huy](https://dientuduchuy.com) (29A Bùi Xuân Phái) — web mở, không chặn, ghi rõ thông số.

Shopee chặn truy cập tự động (`scene=crawler_item` → CAPTCHA) và listing thường ghi sai biến thể, nên không dùng làm nguồn tra cứu.

---

## Phase 1 — Logger OBD qua adapter BLE

| Món | Giá | Link | Ghi chú |
|---|---|---|---|
| ESP32-S3 N16R8 DevKitC-1 | **185.000₫** | [mua](https://dientuduchuy.com/products/esp32-s3-n16r8-esp32-s3-devkitc-1) | SKU `k12_1`, còn 26 chiếc. **Phải đúng N16R8** — `R8` = 8MB PSRAM |
| Module ghi/đọc thẻ micro SD | **16.000₫** | [mua](https://dientuduchuy.com/products/module-ghi-doc-the-nho-sd) | Giao tiếp SPI |
| MP1584EN buck 3A **có điều chỉnh** | **14.000₫** | [mua](https://dientuduchuy.com/products/mp1584en-mach-ha-ap-dc-3a) | 0.8–20VDC. Đúng link này, không phải [bản cố định 5V](https://dientuduchuy.com/products/mp1584en-mach-ha-ap-giam-ap-dc-5v-dc-3a-khong-dieu-chinh-dien-ap) |
| Hộp nhựa chống nước 83×58×33 | **22.000₫** | [mua](https://dientuduchuy.com/products/hop-nhua-chong-nuoc-83x58x33-co-tai-bat-vit) | Có tai bắt vít |
| Điện trở 100kΩ và 22kΩ (1%) | vài nghìn | chợ linh kiện | Cầu phân áp đo điện áp ắc-quy |
| **Diode zener 3.3V** | vài nghìn | chợ linh kiện | **Bắt buộc** — xem cảnh báo load dump bên dưới |

**Tổng: khoảng 240.000₫**

Hoãn sang sau khi lõi chạy được:

| Món | Giá | Link | Ghi chú |
|---|---|---|---|
| GPS NEO-8M/M8N mini + SMA | 190.000₫ | [mua](https://dientuduchuy.com/products/gps-neo-8m-m8n-mini-tich-hop-dau-ipex-sma-angten-mo-rong-angten-roi) | Không cần để chứng minh chuỗi log→SD→sync |

---

## Phase 2 — CAN raw

| Món | Giá | Link | Ghi chú |
|---|---|---|---|
| MCP2515 + TJA1050 SPI | **35.000₫** | [mua](https://dientuduchuy.com/products/mcp2515-tja1050-mach-chuyen-canbus-spi) | Dùng làm **probe** trả lời câu hỏi bus là classic CAN hay CAN FD. Xem cảnh báo điện áp bên dưới |

### SN65HVD230 — transceiver CAN 3.3V

Thay TJA1050 để khỏi phải dịch mức điện áp.

| Nguồn | Dạng | Giá | Link |
|---|---|---|---|
| **Điện Tử Tương Lai** | Module có sẵn chân | **46.725₫** | [sản phẩm](https://dientutuonglai.com/module-giao-tiep-can-230-bus-sn65hvd230.html) |
| HTPro | IC rời SN65HVD230DR (SMD) | ~15.000₫ | [sản phẩm](https://htpro.vn/CAN-BUS/sn65hvd230dr-vp230-3-3v-can-transceiver.html) |
| Thế Giới IC | Mạch giao tiếp CAN | — | [sản phẩm](https://www.thegioiic.com/sn65hvd230-mach-giao-tiep-can) |
| Thế Giới Module · IC Đây Rồi · Linh Kiện 888 · MLAB | Module | — | nhiều nguồn, dễ mua |

Mua **module**, không mua IC rời — trừ khi bạn tự làm mạch in.

### MCP2518FD — CAN FD

Chỉ cần nếu probe MCP2515 cho thấy bus xe là CAN FD.

| Nguồn | Ghi chú |
|---|---|
| Shopee | Module "SPI to CANFD" (MCP2518FD + transceiver ATA6560) — **đúng dạng cần cho ESP32** |
| [ProE](https://www.proe.vn/2-channel-can-bus-fd-shield-for-raspberry-pi-mcp2518fd) | Shield cho Raspberry Pi — chạy SPI nên vẫn dùng được với ESP32, nhưng đắt và thừa |
| [Mouser VN](https://www.mouser.vn/en/new/microchip/microchip-mcp2518fd-controllers) | Chip rời chính hãng |
| hshop.vn | Waveshare 2-CH CAN FD HAT 1.242.000₫ — cho Pi, quá đắt cho việc này |

Chưa thấy shop linh kiện Việt Nam nào có web mở bán module MCP2518FD dạng rời. Nguồn thực tế là Shopee hoặc đặt quốc tế.

### Cáp OBD-II

**Mua loại nối dài đực–cái 30cm**, đừng mua đầu đực trần. Lý do: đầu đực cắm vào xe, đầu cái vẫn trống để cắm máy chẩn đoán khi cần — không phải rút thiết bị ra. Cắt giữa để lấy dây.

| Nguồn | Ghi chú |
|---|---|
| [Tân Cửu Long](https://tancuulong.vn/san-pham/cap-noi-dai-obd-2/) | **Nên mua ở đây** — cáp nối dài OBD2 đực–cái, đúng loại cần |
| [OBD Việt Nam](https://obdvietnam.vn) | Chuyên thiết bị chẩn đoán ô tô |
| Lazada / Shopee | Tìm "cáp nối dài OBD2 16 chân đực cái 30cm". Nhiều người bán, giá dao động mạnh |

### Comparator TLV3011 / LM393

Chưa tìm thấy ở shop nào có web mở bán IC rời. LM393 là IC cực phổ biến và rẻ — chợ linh kiện (Nhật Tảo) hoặc Shopee đều có. Chỉ cần khi làm mạch cắt nguồn bản chính thức; giai đoạn thử nghiệm dùng ADC của ESP32 với cầu phân áp là đủ.

---

## Phase 3 — Node rung động cơ

Đo rung để phát hiện misfire, mất cân bằng, chân máy lỏng, mòn bạc.

| Món | Giá | Link | Ghi chú |
|---|---|---|---|
| ADXL345 GY-291 | **52.000₫** | [mua](https://dientuduchuy.com/products/adxl345-gy-291-cam-bien-gia-toc-3-truc-xyz) | **Lựa chọn đúng** — output tới 3200Hz, ±16g, SPI |
| ESP32-C3 SuperMini (chip gốc) | **98.000₫** | [mua](https://dientuduchuy.com/products/esp32-c3-supermini-wifi-bluetooth-ban-v2-0) | Hoặc [bản đã hàn chân](https://dientuduchuy.com/products/esp32c3-supermini-wifi-bluetooth-da-han-chan) 73.000₫ · [C3 PRO](https://dientuduchuy.com/products/esp32-c3-pro-mini-esp32-c3fh4-wifi-bluetooth) 85.000₫ |
| Module micro SD | 16.000₫ | [mua](https://dientuduchuy.com/products/module-ghi-doc-the-nho-sd) | Node tự log, không truyền raw qua sóng |
| Hộp chống nước | 22.000₫ | [mua](https://dientuduchuy.com/products/hop-nhua-chong-nuoc-83x58x33-co-tai-bat-vit) | |

**Tổng một node: 188.000₫**

### Vì sao ADXL345 chứ không phải MPU6050

Rung động cơ 4 xy-lanh có tần số đốt cơ bản = `RPM/60 × 2`. Ở 3000 vòng/phút là 100Hz, hài bậc cao lên tới 1–2kHz. Theo Nyquist cần lấy mẫu ≥4kHz.

| | Tốc độ lấy mẫu | Kết luận |
|---|---|---|
| ADXL345 | 3200Hz | Đủ cho hài đến ~1.6kHz |
| MPU6050 | 1000Hz | Chỉ thấy được đến 500Hz — mất phần hài quan trọng |

MPU6050 GY-521 có sẵn ở Đức Huy (chip gốc 76.000₫ / chip thường 46.000₫) nhưng không phù hợp cho phân tích rung. *(Độ tin cậy: HIGH — giới hạn tốc độ lấy mẫu là thông số datasheet)*

Nếu muốn nghiêm túc hơn nữa: **IIS3DWB** (băng thông 6.3kHz, thiết kế riêng cho giám sát rung) hoặc **ADXL355** — cả hai đều phải đặt hàng quốc tế.

---

## Phase 4 — Node hành trình phuộc

Đây là phần khó nhất, vì phép đo tốt đòi hỏi gá cơ khí.

### Ba phương án

| Cách | Chi phí | Tốc độ | Đánh giá |
|---|---|---|---|
| **2× IMU** (thân xe + càng A) | ~250.000₫/góc | 3200Hz | **Bắt đầu ở đây.** Không cần gá cơ khí, cho ride frequency, tỉ số giảm chấn, độ xóc mặt đường |
| **Biến trở tuyến tính** song song phuộc | 1–5 triệu/cái | >1kHz | Chuẩn motorsport. Đo được hành trình tuyệt đối, biểu đồ vận tốc nén/trả — thứ dân chỉnh phuộc thật sự cần. Phải chế gá |
| **Laser ToF VL53L1X** | 160.000₫ | **50Hz** | **Không đủ.** Vận tốc nén/trả cần ≥200Hz. Thêm nữa bùn, nước, đá văng làm nhiễu |

VL53L1X V2 có bán ở Đức Huy 160.000₫ ([sản phẩm](https://dientuduchuy.com/products/vl53l1x-v2-cam-bien-khoang-cach-laser-tof-do-toi-da-400cm)) nhưng 50Hz quá chậm cho động lực học phuộc. Ghi lại đây để khỏi mua nhầm.

### Nguồn biến trở tuyến tính tại Việt Nam

Thứ cần gọi là **thước điện trở tuyến tính** — loại dùng cho máy ép nhựa và xi-lanh thủy lực. Đây là hàng công nghiệp chịu rung, có sẵn trong nước, và rẻ hơn hàng motorsport nhiều. Tín hiệu là điện áp analog thuần nên tốc độ đọc chỉ phụ thuộc ADC, không bị giới hạn như cảm biến số.

| Nguồn | Sản phẩm | Ghi chú |
|---|---|---|
| [Khí Nén Công Danh](https://www.khinencongdanh.com/thuoc-dien-tro-tuyen-tinh.html) | Thước điện trở 50/100/200mm+ | **Nên bắt đầu ở đây** — hàng máy ép nhựa, bền, giá vừa phải |
| [Jon Jul Automation](https://sankho.jonjul-automation.com/product/lwh-0100-novotechnik-vietnam/) | Novotechnik LWH | Chuẩn công nghiệp Đức, bền nhất, đắt |
| [Vinasas](https://vinasas.vn/cam-bien-vi-tri-tuyen-tinh-xi-lanh-hanh-trinh-ngan-p103-positek-p103-short-stroke-linear-position-sensor) | POSITEK P103 / H130 | Đại lý chính hãng, có hỗ trợ kỹ thuật |

### Không dùng loại màng mỏng

EMIN.VN bán Spectra Symbol **SoftPot / HotPot** 100mm — nghe hợp lý và rẻ, nhưng đó là biến trở **màng mỏng** cần vật trượt tì lên bề mặt. Dưới gầm xe với rung liên tục, nước và bụi, nó mòn rất nhanh. Ghi lại đây để khỏi mua nhầm.

### Đo hành trình thật trước khi đặt

Đừng chọn theo con số trên mạng. Kích xe lên, cho phuộc duỗi hết cỡ, đo; hạ xuống nén hết cỡ, đo lại. Hiệu số cộng thêm 20% dự phòng mới là hành trình cần mua. Thước 100mm gần như chắc chắn không đủ cho bán tải.

### Còn thiếu

| Món | Ghi chú |
|---|---|
| Rotuyn / khớp cầu đầu cảm biến | Gá thước vào càng A và thân xe, cho phép xoay theo góc |
| Đầu nối chống nước IP67 | Node gầm xe |

---

## Cảnh báo khi mua

### 1. Module MCP2515+TJA1050 là bẫy điện áp

TJA1050 là transceiver **5V**, ESP32 dùng logic **3.3V**. Module giá rẻ cấp 5V cho cả phần MCP2515, nên chân TX/RX ra ESP32 ở mức 5V — đủ làm hỏng GPIO.

Cách xử lý: cấp 3.3V riêng cho phần logic MCP2515, hoặc dùng mạch dịch mức, hoặc thay hẳn bằng SN65HVD230. **Đừng cắm thẳng.** *(HIGH — lỗi rất phổ biến với module này)*

### 2. Phân biệt biến thể ESP32-S3

`N16R8` đọc là: `N16` = 16MB flash, `R8` = 8MB PSRAM. Listing chỉ ghi "ESP32-S3 16MB" mà thiếu `R8` thì gần như chắc chắn không có PSRAM.

### 3. Thẻ nhớ

Thiết bị ghi liên tục nhiều năm. Thẻ tiêu dùng sẽ mòn và chết **âm thầm** — vẫn báo ghi thành công trong khi dữ liệu mất. Mua loại high-endurance (SanDisk High Endurance, WD Purple) ở cửa hàng thẻ nhớ, đừng mua thẻ trôi nổi bán kèm module.

### 4. Load dump — phải có zener bảo vệ chân đo

Hệ điện ô tô sinh xung *load dump* khi ngắt tải đột ngột: điện áp vọt lên **40V trở lên** trong vài chục mili giây. Qua cầu phân áp 100k/22k, 40V thành **7.2V** vào thẳng chân GPIO và giết con ESP32.

Mắc **diode zener 3.3V** từ chân đo xuống mát. Điện trở 100kΩ phía trên đã hạn dòng đủ để zener gánh xung. Không phải tuỳ chọn — thiếu nó thì board hỏng ngay lần xe có xung đầu tiên.

### 5. Nhiệt độ với node động cơ

Linh kiện thường chịu tới 85°C. Bề mặt block máy vượt xa mức đó. **Gắn ở chân máy (engine mount), không gắn lên block.** Vẫn đo được rung truyền qua, mà không nướng chín cảm biến.

---

## Nguồn khác đã kiểm tra

| Nguồn | Kết quả |
|---|---|
| [hshop.vn](https://hshop.vn) | Module ESP32-S3-WROOM-1 trần chính hãng 135.000₫, xuất VAT — **nhưng chỉ bản 4MB/16MB flash, không PSRAM**. Bản WeAct N16R8 đã hết (link 404) |
| [thegioimodule.com](https://thegioimodule.com) | Có DevKitC-1 N16R8 239.000₫ nhưng trạng thái "LIÊN HỆ" |
| Shopee | Chặn truy cập tự động. Nếu tự duyệt bằng tay, cần kiểm rất kỹ mã biến thể |
