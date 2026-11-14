#import "fsevents.h"
#import <CoreServices/CoreServices.h>
#include <errno.h>
#include <fcntl.h>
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
