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

// Starts an async NSURLSessionWebSocketTask for `ws://` or `wss://`.
// Returns an owned opaque handle (release via `sonori_ws_release`), or NULL on
// synchronous startup failure (without calling `dispose`). When non-NULL is
// returned, `context` is owned by the handle and destroyed once in `-dealloc`
// via `dispose`. `headers` are copied synchronously before returning.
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

// Borrows `handle` and `utf8_text` synchronously to enqueue one text frame send.
// Completion or error is reported asynchronously via the connect callback.
bool sonori_ws_send_text(
    void *handle,
    const char *utf8_text,
    char *error_buf,
    size_t error_buf_len);

// Borrows `handle` synchronously to enqueue one frame receive.
// Text, binary, close, or error delivery occurs via the connect callback.
bool sonori_ws_receive(
    void *handle,
    char *error_buf,
    size_t error_buf_len);

// Borrows `handle`; idempotently sends GoingAway close and invalidates the session.
void sonori_ws_cancel(void *handle);

// Consumes ownership of `handle`, cancels any active task/session, suppresses
// future callbacks, and releases the caller reference; `dispose(context)` runs
// in `-dealloc` once any in-flight callbacks finish.
void sonori_ws_release(void *handle);

#endif
