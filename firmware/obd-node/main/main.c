// CarInsight — node OBD.
//
// Trạng thái hiện tại: chuỗi lõi chạy được mà chưa cần adapter OBD nào.
// Thiết bị theo dõi điện áp ắc-quy, tự mở phiên ghi khi máy nổ và đóng khi máy
// tắt, ghi xuống thẻ nhớ dạng JSONL. Chính điện áp ắc-quy là bản ghi đầu tiên,
// nên toàn bộ đường đi dữ liệu kiểm chứng được ngay trên bàn bằng một nguồn
// điện chỉnh được.
//
// Nguồn ELM327 qua BLE cắm vào interface trong source.h, không đụng phần còn lại.

#include <string.h>

#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "esp_log.h"
#include "esp_timer.h"

#include "power.h"
#include "logger.h"
#include "source.h"

static const char *TAG = "main";

#define POLL_INTERVAL_MS 1000

static void record(const char *key, float value)
{
    ci_sample_t sample = {
        .t_us  = esp_timer_get_time(),
        .value = value,
    };
    strlcpy(sample.key, key, sizeof(sample.key));
    logger_record(&sample);
}

void app_main(void)
{
    ESP_ERROR_CHECK(power_init());

    // Thẻ nhớ hỏng hoặc chưa cắm thì dừng hẳn — chạy tiếp mà không ghi được gì
    // là tệ hơn im lặng, vì người dùng tưởng đang có dữ liệu.
    ESP_ERROR_CHECK(logger_mount_sd());

    bool logging = false;

    while (true) {
        bool engine_running = false;
        if (power_engine_running(&engine_running) != ESP_OK) {
            ESP_LOGW(TAG, "không đọc được điện áp, thử lại");
            vTaskDelay(pdMS_TO_TICKS(POLL_INTERVAL_MS));
            continue;
        }

        if (engine_running && !logging) {
            if (logger_start_session() == ESP_OK) logging = true;
        } else if (!engine_running && logging) {
            logger_stop_session();
            logging = false;
        }

        if (logging) {
            int mv = 0;
            if (power_read_mv(&mv) == ESP_OK) {
                record("batt_v", mv / 1000.0f);
            }
        }

        vTaskDelay(pdMS_TO_TICKS(POLL_INTERVAL_MS));
    }
}
