#include "logger.h"

#include <stdio.h>
#include <string.h>
#include <dirent.h>
#include <unistd.h>

#include "freertos/FreeRTOS.h"
#include "freertos/task.h"
#include "freertos/queue.h"
#include "esp_log.h"
#include "esp_check.h"
#include "esp_vfs_fat.h"
#include "sdmmc_cmd.h"
#include "driver/sdspi_host.h"
#include "driver/spi_common.h"

static const char *TAG = "logger";

// Chân SPI cho thẻ nhớ. Tránh GPIO33–37: đã dành cho PSRAM octal của bản N16R8.
#define SD_PIN_MOSI  GPIO_NUM_11
#define SD_PIN_MISO  GPIO_NUM_13
#define SD_PIN_CLK   GPIO_NUM_12
#define SD_PIN_CS    GPIO_NUM_10

#define SD_MOUNT       "/sdcard"
#define QUEUE_DEPTH    256
#define FSYNC_EVERY    64     // số dòng giữa hai lần ép xuống thẻ

static sdmmc_card_t   *s_card;
static QueueHandle_t   s_queue;
static TaskHandle_t    s_task;
static FILE           *s_file;
static volatile bool   s_running;
static volatile uint32_t s_dropped;

esp_err_t logger_mount_sd(void)
{
    sdmmc_host_t host = SDSPI_HOST_DEFAULT();

    spi_bus_config_t bus_cfg = {
        .mosi_io_num     = SD_PIN_MOSI,
        .miso_io_num     = SD_PIN_MISO,
        .sclk_io_num     = SD_PIN_CLK,
        .quadwp_io_num   = -1,
        .quadhd_io_num   = -1,
        .max_transfer_sz = 4000,
    };
    ESP_RETURN_ON_ERROR(spi_bus_initialize(host.slot, &bus_cfg, SDSPI_DEFAULT_DMA),
                        TAG, "khởi tạo bus SPI thất bại");

    sdspi_device_config_t slot_cfg = SDSPI_DEVICE_CONFIG_DEFAULT();
    slot_cfg.gpio_cs = SD_PIN_CS;
    slot_cfg.host_id = host.slot;

    // format_if_mount_failed = false: thẻ hỏng thì báo lỗi, tuyệt đối không tự xoá
    // dữ liệu đã ghi của người dùng.
    esp_vfs_fat_sdmmc_mount_config_t mount_cfg = {
        .format_if_mount_failed = false,
        .max_files              = 5,
        .allocation_unit_size   = 16 * 1024,
    };
    ESP_RETURN_ON_ERROR(esp_vfs_fat_sdspi_mount(SD_MOUNT, &host, &slot_cfg, &mount_cfg, &s_card),
                        TAG, "gắn thẻ nhớ thất bại");

    sdmmc_card_print_info(stdout, s_card);
    return ESP_OK;
}

// Số phiên kế tiếp = số lớn nhất đang có trên thẻ cộng một.
static int next_session_number(void)
{
    DIR *dir = opendir(SD_MOUNT);
    if (dir == NULL) return 1;

    int highest = 0;
    struct dirent *entry;
    while ((entry = readdir(dir)) != NULL) {
        int n = 0;
        if (sscanf(entry->d_name, "sess%d.jsonl", &n) == 1 && n > highest) {
            highest = n;
        }
    }
    closedir(dir);
    return highest + 1;
}

static void writer_task(void *arg)
{
    ci_sample_t sample;
    int since_sync = 0;

    while (s_running) {
        if (xQueueReceive(s_queue, &sample, pdMS_TO_TICKS(200)) != pdTRUE) {
            continue;
        }
        if (s_file == NULL) continue;

        fprintf(s_file, "{\"t\":%lld,\"k\":\"%s\",\"v\":%.3f}\n",
                sample.t_us, sample.key, sample.value);

        // Xe có thể tắt máy bất cứ lúc nào. Ép dữ liệu xuống thẻ theo từng khối
        // để lần mất điện đột ngột chỉ mất vài dòng cuối, không hỏng cả tệp.
        if (++since_sync >= FSYNC_EVERY) {
            fflush(s_file);
            fsync(fileno(s_file));
            since_sync = 0;
        }
    }
    vTaskDelete(NULL);
}

esp_err_t logger_start_session(void)
{
    if (s_file != NULL) return ESP_ERR_INVALID_STATE;

    char path[64];
    snprintf(path, sizeof(path), SD_MOUNT "/sess%04d.jsonl", next_session_number());

    s_file = fopen(path, "a");
    ESP_RETURN_ON_FALSE(s_file != NULL, ESP_FAIL, TAG, "không mở được %s", path);

    if (s_queue == NULL) {
        s_queue = xQueueCreate(QUEUE_DEPTH, sizeof(ci_sample_t));
        ESP_RETURN_ON_FALSE(s_queue != NULL, ESP_ERR_NO_MEM, TAG, "không cấp phát được hàng đợi");
    }

    s_running = true;
    s_dropped = 0;
    ESP_RETURN_ON_FALSE(xTaskCreate(writer_task, "log_writer", 4096, NULL, 5, &s_task) == pdPASS,
                        ESP_ERR_NO_MEM, TAG, "không tạo được task ghi");

    ESP_LOGI(TAG, "phiên mới: %s", path);
    return ESP_OK;
}

esp_err_t logger_stop_session(void)
{
    if (s_file == NULL) return ESP_OK;

    s_running = false;
    // Task tự thoát trong vòng một chu kỳ chờ hàng đợi.
    vTaskDelay(pdMS_TO_TICKS(300));

    fflush(s_file);
    fsync(fileno(s_file));
    fclose(s_file);
    s_file = NULL;

    if (s_dropped > 0) {
        ESP_LOGW(TAG, "phiên kết thúc, %lu bản ghi bị bỏ vì hàng đợi đầy", s_dropped);
    } else {
        ESP_LOGI(TAG, "phiên kết thúc, không mất bản ghi nào");
    }
    return ESP_OK;
}

void logger_record(const ci_sample_t *sample)
{
    if (s_queue == NULL || sample == NULL) return;

    if (xQueueSend(s_queue, sample, 0) != pdTRUE) {
        s_dropped++;
    }
}

uint32_t logger_dropped(void)
{
    return s_dropped;
}
