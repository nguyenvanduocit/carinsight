#pragma once

// Interface của lớp thu thập.
//
// Mọi nguồn dữ liệu đều phát ra cùng một thứ: các bản ghi (thời điểm, khoá, giá trị).
// ELM327 sinh chúng bằng cách hỏi từng PID; CAN raw sinh chúng bằng cách giải mã frame.
// Phần đệm, ghi thẻ và đồng bộ phía sau chỉ nhìn thấy interface này — đổi nguồn
// không đụng tới chúng.

#include <stdint.h>
#include "esp_err.h"

#define CI_KEY_MAX 24

typedef struct {
    int64_t t_us;             // micro giây, theo đồng hồ đã đồng bộ của hệ
    char    key[CI_KEY_MAX];  // tên đại lượng: "rpm", "speed", "coolant"...
    float   value;
} ci_sample_t;

typedef void (*ci_sample_cb)(const ci_sample_t *sample, void *ctx);

typedef struct {
    const char *name;
    esp_err_t (*start)(ci_sample_cb cb, void *ctx);
    esp_err_t (*stop)(void);
} ci_source_t;
