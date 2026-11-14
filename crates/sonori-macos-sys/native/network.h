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

typedef enum {
    SONORI_WS_EVENT_OPEN = 1,
    SONORI_WS_EVENT_SEND_OK = 2,
    SONORI_WS_EVENT_TEXT = 3,
    SONORI_WS_EVENT_BINARY = 4,
    SONORI_WS_EVENT_CLOSED = 5,
    SONORI_WS_EVENT_FAILED = 6,
} SonoriWsEventKind;

typedef void (*SonoriWsEventCallback)(
    void *context,
    SonoriWsEventKind kind,
    uint16_t status_or_close_code,
    const SonoriHttpHeader *headers,
    size_t header_count,
    const uint8_t *payload,
    size_t payload_len,
    bool cancelled,
    bool timed_out,
    const char *error_message);

void *sonori_ws_connect(
    const char *url,
    const SonoriHttpHeader *headers,
    size_t header_count,
    double timeout_secs,
    void *context,
    SonoriWsEventCallback callback,
    SonoriHttpContextDispose dispose,
    char *error_buf,
    size_t error_buf_len);

bool sonori_ws_send_text(
    void *handle,
    const char *utf8_text,
    char *error_buf,
    size_t error_buf_len);

bool sonori_ws_receive(
    void *handle,
    char *error_buf,
    size_t error_buf_len);

void sonori_ws_cancel(void *handle);

void sonori_ws_release(void *handle);

#endif
