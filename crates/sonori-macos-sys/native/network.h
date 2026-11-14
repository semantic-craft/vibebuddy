#ifndef SONORI_NETWORK_H
#define SONORI_NETWORK_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct {
    const char *name;
    const char *value;
} SonoriHttpHeader;

typedef void (*SonoriHttpCompletionCallback)(
    void *context,
    uint16_t status,
    const SonoriHttpHeader *headers,
    size_t header_count,
    const uint8_t *body,
    size_t body_len,
    bool cancelled,
    bool timed_out,
    const char *error_message);

typedef void (*SonoriHttpContextDispose)(void *context);

void *sonori_http_start(
    const char *url,
    const char *method,
    const SonoriHttpHeader *headers,
    size_t header_count,
    const uint8_t *body,
    size_t body_len,
    double timeout_secs,
    void *context,
    SonoriHttpCompletionCallback callback,
    SonoriHttpContextDispose dispose,
    char *error_buf,
    size_t error_buf_len);

void sonori_http_cancel(void *handle);
void sonori_http_release(void *handle);

#endif
