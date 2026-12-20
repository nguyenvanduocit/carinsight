#include "power.h"

#include "esp_log.h"
#include "esp_check.h"
#include "esp_timer.h"
#include "esp_adc/adc_oneshot.h"
#include "esp_adc/adc_cali.h"
#include "esp_adc/adc_cali_scheme.h"

static const char *TAG = "power";

// GPIO4 = ADC1_CH3 trên ESP32-S3. Tránh GPIO33–37: chúng đã dành cho PSRAM octal
// của bản N16R8.
#define POWER_ADC_UNIT     ADC_UNIT_1
#define POWER_ADC_CHANNEL  ADC_CHANNEL_3
#define POWER_ADC_ATTEN    ADC_ATTEN_DB_12
#define POWER_SAMPLES      16

static adc_oneshot_unit_handle_t s_adc;
static adc_cali_handle_t         s_cali;
static bool                      s_engine_running;
static int64_t                   s_below_since_us;  // 0 = chưa bắt đầu đếm

int power_scale_to_battery_mv(int pin_mv)
{
    const float ratio = (POWER_R_TOP_OHM + POWER_R_BOTTOM_OHM) / POWER_R_BOTTOM_OHM;
    return (int)(pin_mv * ratio + 0.5f);
}

esp_err_t power_init(void)
{
    adc_oneshot_unit_init_cfg_t unit_cfg = {
        .unit_id = POWER_ADC_UNIT,
    };
    ESP_RETURN_ON_ERROR(adc_oneshot_new_unit(&unit_cfg, &s_adc), TAG, "mở ADC thất bại");

    adc_oneshot_chan_cfg_t chan_cfg = {
        .atten    = POWER_ADC_ATTEN,
        .bitwidth = ADC_BITWIDTH_DEFAULT,
    };
    ESP_RETURN_ON_ERROR(adc_oneshot_config_channel(s_adc, POWER_ADC_CHANNEL, &chan_cfg),
                        TAG, "cấu hình kênh ADC thất bại");

    adc_cali_curve_fitting_config_t cali_cfg = {
        .unit_id  = POWER_ADC_UNIT,
        .chan     = POWER_ADC_CHANNEL,
        .atten    = POWER_ADC_ATTEN,
        .bitwidth = ADC_BITWIDTH_DEFAULT,
    };
    // Hiệu chuẩn là bắt buộc, không phải tuỳ chọn.
    //
    // Hai ngưỡng 13.6V và 13.3V cách nhau 300mV phía ắc-quy, qua cầu phân áp chỉ
    // còn 54mV tại chân ADC — sai số cho phép ±27mV. ADC chưa hiệu chuẩn lệch xa
    // hơn thế, nên nó sẽ đọc "vừa tắt máy" thành "đang nổ".
    //
    // Chạy tiếp với số đo không đáng tin còn tệ hơn dừng hẳn: thiết bị sẽ ghi sai
    // và rút cạn ắc-quy trong lúc xe đỗ, mà không ai biết.
    ESP_RETURN_ON_ERROR(adc_cali_create_scheme_curve_fitting(&cali_cfg, &s_cali),
                        TAG, "thiếu dữ liệu hiệu chuẩn ADC — không thể phân biệt hai ngưỡng cách nhau 54mV");

    ESP_LOGI(TAG, "sẵn sàng: cầu phân áp %.0fk/%.0fk, ngưỡng nổ %d mV / tắt %d mV",
             POWER_R_TOP_OHM / 1000.0f, POWER_R_BOTTOM_OHM / 1000.0f,
             POWER_ENGINE_ON_MV, POWER_ENGINE_OFF_MV);
    return ESP_OK;
}

esp_err_t power_read_mv(int *out_mv)
{
    if (out_mv == NULL) return ESP_ERR_INVALID_ARG;

    // Điện hệ thống trên xe nhiễu nặng — lấy trung bình nhiều mẫu.
    int64_t total_mv = 0;
    for (int i = 0; i < POWER_SAMPLES; i++) {
        int raw = 0;
        ESP_RETURN_ON_ERROR(adc_oneshot_read(s_adc, POWER_ADC_CHANNEL, &raw), TAG, "đọc ADC lỗi");

        int pin_mv = 0;
        ESP_RETURN_ON_ERROR(adc_cali_raw_to_voltage(s_cali, raw, &pin_mv), TAG, "quy đổi điện áp lỗi");
        total_mv += pin_mv;
    }

    *out_mv = power_scale_to_battery_mv((int)(total_mv / POWER_SAMPLES));
    return ESP_OK;
}

esp_err_t power_engine_running(bool *out_running)
{
    if (out_running == NULL) return ESP_ERR_INVALID_ARG;

    int mv = 0;
    ESP_RETURN_ON_ERROR(power_read_mv(&mv), TAG, "đọc điện áp lỗi");

    const int64_t now_us = esp_timer_get_time();

    if (!s_engine_running) {
        // Vượt ngưỡng trên nghĩa là máy phát đang chạy — kết luận được ngay.
        if (mv >= POWER_ENGINE_ON_MV) {
            s_engine_running = true;
            s_below_since_us = 0;
            ESP_LOGI(TAG, "máy nổ (%d mV)", mv);
        }
    } else if (mv > POWER_ENGINE_OFF_MV) {
        // Còn trên ngưỡng: nếu đang đếm thì huỷ, vì đó chỉ là sụt áp nhất thời.
        if (s_below_since_us != 0) {
            ESP_LOGD(TAG, "điện áp hồi lên %d mV, huỷ đếm tắt máy", mv);
            s_below_since_us = 0;
        }
    } else if (s_below_since_us == 0) {
        // Vừa xuống dưới ngưỡng. Chưa kết luận — có thể là tải nặng vừa đóng vào,
        // cũng có thể là điện tích bề mặt sau khi tắt máy đang tan dần.
        s_below_since_us = now_us;
        ESP_LOGI(TAG, "điện áp xuống %d mV, chờ xác nhận %d giây", mv, POWER_OFF_CONFIRM_MS / 1000);
    } else if ((now_us - s_below_since_us) / 1000 >= POWER_OFF_CONFIRM_MS) {
        s_engine_running = false;
        s_below_since_us = 0;
        ESP_LOGI(TAG, "máy tắt (%d mV)", mv);
    }

    *out_running = s_engine_running;
    return ESP_OK;
}
