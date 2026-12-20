#pragma once

// Đệm và ghi bản ghi xuống thẻ nhớ.
//
// Nguồn thu thập gọi logger_record() từ task của nó và trả về ngay — bản ghi
// vào hàng đợi, một task riêng lo việc ghi thẻ. Ghi thẻ có lúc khựng hàng trăm
// mili giây, không được để việc đó chặn vòng lặp đọc dữ liệu.
//
// Định dạng JSONL, mỗi dòng một bản ghi. Ở tốc độ của Phase 1 (khoảng 20 đại
// lượng, 1Hz) dung lượng không đáng kể, mà đọc được bằng mắt thì gỡ lỗi nhanh
// hơn nhiều. Khi sang CAN raw, lưu lượng mới đòi hỏi định dạng nhị phân.

#include "esp_err.h"
#include "source.h"

esp_err_t logger_mount_sd(void);

// Mở tệp phiên mới. Số phiên tự tăng theo các tệp đã có trên thẻ.
esp_err_t logger_start_session(void);

// Đóng tệp phiên, đẩy hết phần còn trong đệm xuống thẻ.
esp_err_t logger_stop_session(void);

// Không chặn. Bản ghi bị bỏ nếu hàng đợi đầy — đếm được qua logger_dropped().
void logger_record(const ci_sample_t *sample);

uint32_t logger_dropped(void);
