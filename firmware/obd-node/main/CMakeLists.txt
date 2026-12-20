idf_component_register(
    SRCS
        "main.c"
        "power.c"
        "logger.c"
    INCLUDE_DIRS "."
    REQUIRES
        esp_adc
        fatfs
        sdmmc
        driver
        esp_timer
)
