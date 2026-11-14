#ifndef SONORI_FSEVENTS_H
#define SONORI_FSEVENTS_H
#import <Foundation/Foundation.h>

typedef void (*SonoriFsEventCallback)(void *ctx);
typedef void (*SonoriFsEventDispose)(void *ctx);

void *sonori_fsevents_start(const char *path_utf8, double latency_secs, void *ctx, SonoriFsEventCallback cb, SonoriFsEventDispose dispose_cb);
void sonori_fsevents_stop_and_release(void *handle);
int sonori_open_readonly_nofollow(const char *path_utf8);
int sonori_open_child_readonly_nofollow(const char *dir_utf8, const char *name_utf8);

#endif
