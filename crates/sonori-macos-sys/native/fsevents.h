#ifndef SONORI_FSEVENTS_H
#define SONORI_FSEVENTS_H
#import <Foundation/Foundation.h>

typedef void (*SonoriFsEventCallback)(void *ctx);
typedef void (*SonoriFsEventDispose)(void *ctx);

void *sonori_fsevents_start(const char *path_utf8, double latency_secs, void *ctx, SonoriFsEventCallback cb, SonoriFsEventDispose dispose_cb);
void sonori_fsevents_stop_and_release(void *handle);
int sonori_open_readonly_nofollow(const char *path_utf8);
int sonori_open_dir_nofollow(const char *path_utf8);
int sonori_openat_dir_nofollow(int dir_fd, const char *name_utf8);
int sonori_openat_readonly_nofollow(int dir_fd, const char *name_utf8);
int sonori_pipe_nonblocking(int fds[2]);
int sonori_pipe_write_wake(int fd);
void sonori_pipe_drain(int fd);
int sonori_poll_fds(const int *fds, const unsigned int *req_masks, unsigned int *out_masks, int count, int timeout_ms);

#endif
