#pragma once

// Đo điện áp ắc-quy để biết máy có đang nổ hay không.
//
// Cổng OBD-II có 12V thường trực kể cả khi tắt máy, và các ECU còn thức thêm
// một lúc nữa trước khi ngủ. "Mất điện" không bao giờ là tín hiệu dùng được.
//
// Dấu hiệu đáng tin duy nhất ở giai đoạn này là máy phát điện đang chạy hay không.
// Nhưng phải chọn ngưỡng theo thực tế ắc-quy, không theo mức nghỉ trong sách:
//
//   máy nổ, máy phát chạy    13.8 – 14.7V
//   VỪA TẮT MÁY              12.9 – 13.2V   ← điện tích bề mặt, giảm dần
//   sau 30 phút đến vài giờ  12.6 – 12.8V
//
// Ắc-quy vừa được sạc giữ điện tích bề mặt hàng chục phút. Đặt ngưỡng tắt ở
// vùng 12.9V nghĩa là thiết bị tưởng máy còn nổ suốt thời gian đó — vẫn ghi,
// vẫn rút điện, đúng thứ mà cả thiết kế nguồn sinh ra để tránh.
//
// Khi nguồn OBD hoạt động, vòng tua máy bằng 0 mới là dấu hiệu trực tiếp và
// đáng tin nhất. Điện áp lúc đó lùi về vai trò dự phòng.

#include <stdbool.h>
#include "esp_err.h"

// Cầu phân áp đưa 12V hệ thống về dải ADC: 12V -- [R_TOP] --+-- [R_BOTTOM] -- GND
//                                                           |
//                                                         GPIO đo
// Bắt buộc có diode zener 3.3V từ chân đo xuống mát: xung load dump của hệ điện
// ô tô lên tới 40V, qua cầu phân áp thành 7.2V và sẽ giết vi điều khiển.
#define POWER_R_TOP_OHM     100000.0f
#define POWER_R_BOTTOM_OHM   22000.0f

// Ngưỡng đặt cao hơn hẳn vùng điện tích bề mặt, để "vừa tắt máy" không bị đọc
// nhầm thành "đang nổ".
#define POWER_ENGINE_ON_MV   13600
#define POWER_ENGINE_OFF_MV  13300

// Điện áp phải nằm dưới ngưỡng tắt liên tục trong khoảng này mới coi là đã tắt.
// Chống hai thứ: sụt áp nhất thời khi tải nặng đóng vào (quạt, đề), và dao động
// quanh ngưỡng khi điện tích bề mặt đang tan dần.
#define POWER_OFF_CONFIRM_MS 60000

esp_err_t power_init(void);

// Điện áp ắc-quy tính bằng mV. Trả về ESP_FAIL nếu đọc ADC lỗi.
esp_err_t power_read_mv(int *out_mv);

// Trạng thái máy, đã áp dụng ngưỡng trễ. Gọi định kỳ; mỗi lần gọi đọc một mẫu mới.
esp_err_t power_engine_running(bool *out_running);

// Hàm thuần, tách riêng để kiểm chứng được không cần phần cứng:
// đổi điện áp đo tại chân GPIO thành điện áp phía 12V.
int power_scale_to_battery_mv(int pin_mv);
