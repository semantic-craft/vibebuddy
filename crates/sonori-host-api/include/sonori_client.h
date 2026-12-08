#ifndef SONORI_CLIENT_H
#define SONORI_CLIENT_H

#include <stdbool.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define SONORI_HOST_API_VERSION 1U

#define SONORI_STATUS_OK 0
#define SONORI_STATUS_ERR_NULL_PTR (-1)
#define SONORI_STATUS_ERR_UTF8 (-2)
#define SONORI_STATUS_ERR_JSON (-3)
#define SONORI_STATUS_ERR_PANIC (-4)
#define SONORI_STATUS_ERR_VALIDATION (-5)

typedef struct SonoriRuntime SonoriRuntime;

uint32_t sonori_host_api_version(void);

SonoriRuntime *sonori_runtime_create_with_cli_json(const char *cli_json);

void sonori_runtime_destroy(SonoriRuntime *runtime);

uint64_t sonori_runtime_poll_revision(SonoriRuntime *runtime);

char *sonori_runtime_snapshot_json(SonoriRuntime *runtime);

char *sonori_runtime_poll_surface_patch_json(
    SonoriRuntime *runtime,
    uint64_t since_revision
);

void sonori_string_free(char *ptr);

int32_t sonori_runtime_dispatch_intent_json(
    SonoriRuntime *runtime,
    const char *intent_json
);

int32_t sonori_runtime_wakeup_fd(SonoriRuntime *runtime);

int32_t sonori_runtime_credential_action_json(
    SonoriRuntime *runtime,
    const char *action_json
);

char *sonori_runtime_drain_mobile_broadcasts_json(SonoriRuntime *runtime);

#ifdef __cplusplus
}
#endif

#endif /* SONORI_CLIENT_H */
