#import "fsevents.h"
#import <CoreServices/CoreServices.h>
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <stdlib.h>
#include <unistd.h>

static const void *kSonoriFsEventsQueueKey = &kSonoriFsEventsQueueKey;

@interface SonoriFsEventsOperation : NSObject
@property(nonatomic, assign) FSEventStreamRef stream;
@property(nonatomic, strong) dispatch_queue_t queue;
@property(nonatomic, assign) void *ctx;
@property(nonatomic, assign) SonoriFsEventCallback cb;
@property(nonatomic, assign) SonoriFsEventDispose disposeCb;
@property(nonatomic, assign) BOOL stopped;
@property(nonatomic, assign) BOOL disposed;
@end

static void sonori_fsevents_dispose_op(SonoriFsEventsOperation *op) {
    SonoriFsEventDispose dispose = NULL;
    void *ctx = NULL;
    @synchronized(op) {
        if (!op.disposed && op.disposeCb != NULL) {
            op.disposed = YES;
            dispose = op.disposeCb;
            ctx = op.ctx;
            op.disposeCb = NULL;
            op.ctx = NULL;
        }
    }
    if (dispose) { dispose(ctx); }
}

static void sonori_fsevents_stream_callback(ConstFSEventStreamRef streamRef, void *clientCallBackInfo, size_t numEvents, void *eventPaths, const FSEventStreamEventFlags eventFlags[], const FSEventStreamEventId eventIds[]) {
    (void)streamRef; (void)numEvents; (void)eventPaths; (void)eventFlags; (void)eventIds;
    @autoreleasepool {
        SonoriFsEventsOperation *strongOp = (__bridge SonoriFsEventsOperation *)clientCallBackInfo;
        if (!strongOp) { return; }
        SonoriFsEventCallback cb = NULL;
        void *ctx = NULL;
        @synchronized(strongOp) {
            if (!strongOp.stopped && strongOp.cb != NULL) {
                cb = strongOp.cb;
                ctx = strongOp.ctx;
            }
        }
        if (cb != NULL) { cb(ctx); }
    }
}

@implementation SonoriFsEventsOperation
- (void)dealloc { sonori_fsevents_dispose_op(self); }
@end

void *sonori_fsevents_start(const char *path_utf8, double latency_secs, void *ctx, SonoriFsEventCallback cb, SonoriFsEventDispose dispose_cb) {
    if (!path_utf8 || path_utf8[0] == '\0' || !cb) { return NULL; }
    @autoreleasepool {
        NSString *pathString = [NSString stringWithUTF8String:path_utf8];
        if (!pathString || pathString.length == 0) { return NULL; }
        dispatch_queue_t queue = dispatch_queue_create("com.sonori.fsevents", DISPATCH_QUEUE_SERIAL);
        if (!queue) { return NULL; }
        SonoriFsEventsOperation *op = [[SonoriFsEventsOperation alloc] init];
        op.queue = queue;
        dispatch_queue_set_specific(queue, kSonoriFsEventsQueueKey, (__bridge void *)op, NULL);
        FSEventStreamContext streamContext = { 0, (__bridge void *)op, NULL, NULL, NULL };
        double clampedLatency = latency_secs >= 0.0 ? latency_secs : 0.20;
        FSEventStreamRef stream = FSEventStreamCreate(
            kCFAllocatorDefault, sonori_fsevents_stream_callback, &streamContext,
            (__bridge CFArrayRef)@[ pathString ], kFSEventStreamEventIdSinceNow,
            clampedLatency, kFSEventStreamCreateFlagNoDefer | kFSEventStreamCreateFlagFileEvents | kFSEventStreamCreateFlagWatchRoot);
        if (!stream) { return NULL; }
        op.stream = stream;
        op.ctx = ctx;
        op.cb = cb;
        op.disposeCb = dispose_cb;
        FSEventStreamSetDispatchQueue(stream, queue);
        if (!FSEventStreamStart(stream)) {
            @synchronized(op) { op.stopped = YES; op.disposed = YES; op.ctx = NULL; op.cb = NULL; op.disposeCb = NULL; }
            FSEventStreamInvalidate(stream);
            FSEventStreamRelease(stream);
            op.stream = NULL;
            return NULL;
        }
        return (__bridge_retained void *)op;
    }
}

void sonori_fsevents_stop_and_release(void *handle) {
    if (!handle) { return; }
    @autoreleasepool {
        SonoriFsEventsOperation *op = (__bridge_transfer SonoriFsEventsOperation *)handle;
        dispatch_queue_t queue = op.queue;
        void (^stopBlock)(void) = ^{
            @synchronized(op) { op.stopped = YES; op.cb = NULL; }
            if (op.stream) {
                FSEventStreamStop(op.stream);
                FSEventStreamInvalidate(op.stream);
                FSEventStreamRelease(op.stream);
                op.stream = NULL;
            }
        };
        if (queue && dispatch_get_specific(kSonoriFsEventsQueueKey) != (__bridge void *)op) {
            dispatch_sync(queue, stopBlock);
        } else {
            stopBlock();
        }
        op.queue = nil;
    }
}

int sonori_open_readonly_nofollow(const char *path_utf8) {
    if (!path_utf8 || path_utf8[0] == '\0') { errno = EINVAL; return -1; }
    return open(path_utf8, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
}

int sonori_open_dir_nofollow(const char *path_utf8) {
    if (!path_utf8 || path_utf8[0] == '\0') { errno = EINVAL; return -1; }
    return open(path_utf8, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
}

int sonori_openat_dir_nofollow(int dir_fd, const char *name_utf8) {
    if (dir_fd < 0 || !name_utf8 || name_utf8[0] == '\0') { errno = EINVAL; return -1; }
    return openat(dir_fd, name_utf8, O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC);
}

int sonori_openat_readonly_nofollow(int dir_fd, const char *name_utf8) {
    if (dir_fd < 0 || !name_utf8 || name_utf8[0] == '\0') { errno = EINVAL; return -1; }
    return openat(dir_fd, name_utf8, O_RDONLY | O_NOFOLLOW | O_CLOEXEC | O_NONBLOCK);
}

int sonori_pipe_nonblocking(int fds[2]) {
    if (!fds) { errno = EINVAL; return -1; }
    if (pipe(fds) != 0) { return -1; }
    for (int i = 0; i < 2; i++) {
        int fd_flags = fcntl(fds[i], F_GETFD);
        if (fd_flags < 0 || fcntl(fds[i], F_SETFD, fd_flags | FD_CLOEXEC) != 0) {
            int saved = errno;
            close(fds[0]);
            close(fds[1]);
            errno = saved;
            return -1;
        }
        int fl = fcntl(fds[i], F_GETFL);
        if (fl < 0 || fcntl(fds[i], F_SETFL, fl | O_NONBLOCK) != 0) {
            int saved = errno;
            close(fds[0]);
            close(fds[1]);
            errno = saved;
            return -1;
        }
    }
#ifdef F_SETNOSIGPIPE
    (void)fcntl(fds[1], F_SETNOSIGPIPE, 1);
#endif
    return 0;
}

int sonori_pipe_write_wake(int fd) {
    if (fd < 0) { errno = EBADF; return -1; }
    unsigned char byte = 1;
    for (;;) {
        ssize_t n = write(fd, &byte, 1);
        if (n == 1) { return 0; }
        if (n < 0 && errno == EINTR) { continue; }
        if (n < 0 && (errno == EAGAIN || errno == EWOULDBLOCK)) { return 0; }
        return -1;
    }
}

void sonori_pipe_drain(int fd) {
    if (fd < 0) { return; }
    unsigned char buf[64];
    for (;;) {
        ssize_t n = read(fd, buf, sizeof(buf));
        if (n > 0) { continue; }
        if (n < 0 && errno == EINTR) { continue; }
        break;
    }
}

int sonori_poll_fds(const int *fds, const unsigned int *req_masks, unsigned int *out_masks, int count, int timeout_ms) {
    if (count < 0) { errno = EINVAL; return -1; }
    if (count == 0) {
        int rc = poll(NULL, 0, timeout_ms);
        if (rc < 0 && errno == EINTR) { return 0; }
        return rc;
    }
    if (!fds || !req_masks || !out_masks) { errno = EINVAL; return -1; }
    struct pollfd stack_pfds[64];
    struct pollfd *pfds = stack_pfds;
    if (count > 64) {
        pfds = (struct pollfd *)calloc((size_t)count, sizeof(struct pollfd));
        if (!pfds) { return -1; }
    }
    for (int i = 0; i < count; i++) {
        pfds[i].fd = fds[i];
        pfds[i].events = 0;
        if (req_masks[i] & 1u) { pfds[i].events |= POLLIN; }
        if (req_masks[i] & 2u) { pfds[i].events |= POLLOUT; }
        pfds[i].revents = 0;
    }
    int rc = poll(pfds, (nfds_t)count, timeout_ms);
    if (rc < 0 && errno == EINTR) {
        for (int i = 0; i < count; i++) { out_masks[i] = 0; }
        if (pfds != stack_pfds) { free(pfds); }
        return 0;
    }
    if (rc >= 0) {
        for (int i = 0; i < count; i++) {
            unsigned int m = 0;
            if (pfds[i].revents & POLLIN) { m |= 1u; }
            if (pfds[i].revents & POLLOUT) { m |= 2u; }
            if (pfds[i].revents & (POLLERR | POLLHUP | POLLNVAL)) { m |= 4u; }
            out_masks[i] = m;
        }
    }
    if (pfds != stack_pfds) { free(pfds); }
    return rc;
}
