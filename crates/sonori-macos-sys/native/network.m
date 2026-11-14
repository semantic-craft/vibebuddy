#import <Foundation/Foundation.h>
#import <stdlib.h>
#import <string.h>
#import "network.h"

static void sonori_net_write_error(char *buf, size_t buf_len, NSString *message) {
    if (!buf || buf_len == 0) return;
    const char *utf8 = (message ?: @"unknown network error").UTF8String;
    if (!utf8) utf8 = "unknown network error";
    strlcpy(buf, utf8, buf_len);
}

static NSURLSessionConfiguration *sonori_ephemeral_config(double req_timeout, double res_timeout) {
    NSURLSessionConfiguration *config = [NSURLSessionConfiguration ephemeralSessionConfiguration];
    config.requestCachePolicy = NSURLRequestReloadIgnoringLocalCacheData;
    config.URLCache = nil;
    config.HTTPCookieStorage = nil;
    config.URLCredentialStorage = nil;
    config.timeoutIntervalForRequest = req_timeout;
    config.timeoutIntervalForResource = res_timeout;
    return config;
}

static NSMutableURLRequest * _Nullable sonori_build_url_request(
    const char *url,
    const char * _Nullable method,
    const SonoriHttpHeader * _Nullable headers,
    size_t header_count,
    double timeout,
    char *error_buf,
    size_t error_buf_len) {
    if (!url) {
        sonori_net_write_error(error_buf, error_buf_len, @"invalid URL string");
        return nil;
    }
    NSString *urlStr = [NSString stringWithUTF8String:url];
    NSURL *nsUrl = urlStr ? [NSURL URLWithString:urlStr] : nil;
    if (!nsUrl) {
        sonori_net_write_error(
            error_buf,
            error_buf_len,
            [NSString stringWithFormat:@"NSURL rejected url: %s", url]);
        return nil;
    }
    NSMutableURLRequest *req =
        [NSMutableURLRequest requestWithURL:nsUrl
                                cachePolicy:NSURLRequestReloadIgnoringLocalCacheData
                            timeoutInterval:timeout];
    if (!req) {
        sonori_net_write_error(error_buf, error_buf_len, @"NSMutableURLRequest creation failed");
        return nil;
    }
    if (method) {
        NSString *methodStr = [NSString stringWithUTF8String:method];
        req.HTTPMethod = methodStr ?: @"GET";
    }
    if (headers && header_count > 0) {
        for (size_t i = 0; i < header_count; i++) {
            if (!headers[i].name || !headers[i].value) continue;
            NSString *k = [NSString stringWithUTF8String:headers[i].name];
            NSString *v = [NSString stringWithUTF8String:headers[i].value];
            if (k && v) {
                [req setValue:v forHTTPHeaderField:k];
            }
        }
    }
    return req;
}

static bool sonori_extract_http_response(
    NSURLResponse * _Nullable response,
    uint16_t *out_status,
    SonoriHttpHeader **out_headers,
    size_t *out_count,
    NSMutableArray<NSString *> *keepAlive) {
    *out_status = 0;
    *out_headers = NULL;
    *out_count = 0;
    if (![response isKindOfClass:[NSHTTPURLResponse class]]) {
        return false;
    }
    NSHTTPURLResponse *httpResp = (NSHTTPURLResponse *)response;
    NSInteger code = httpResp.statusCode;
    if (code < 0) code = 0;
    if (code > 999) code = 999;
    *out_status = (uint16_t)code;

    NSDictionary *headerDict = httpResp.allHeaderFields;
    size_t count = headerDict.count;
    if (count == 0) {
        return true;
    }
    SonoriHttpHeader *cHeaders = (SonoriHttpHeader *)calloc(count, sizeof(SonoriHttpHeader));
    if (!cHeaders) {
        return true;
    }
    size_t idx = 0;
    for (id rawKey in headerDict) {
        id rawVal = headerDict[rawKey];
        NSString *kStr = [rawKey description] ?: @"";
        NSString *vStr = [rawVal description] ?: @"";
        [keepAlive addObject:kStr];
        [keepAlive addObject:vStr];
        cHeaders[idx].name = kStr.UTF8String ?: "";
        cHeaders[idx].value = vStr.UTF8String ?: "";
        idx++;
    }
    *out_headers = cHeaders;
    *out_count = idx;
    return true;
}

@interface SonoriHttpOperation : NSObject <NSURLSessionTaskDelegate>
@property(nonatomic, strong, nullable) NSURLSession *session;
@property(nonatomic, strong, nullable) NSURLSessionDataTask *task;
@property(nonatomic) void *context;
@property(nonatomic) SonoriHttpCompletionCallback callback;
@property(nonatomic) SonoriHttpContextDispose dispose;
@property(nonatomic) BOOL completed;
@end

@implementation SonoriHttpOperation
- (void)dealloc {
    if (_context && _dispose) {
        _dispose(_context);
    }
    _context = NULL;
    _callback = NULL;
    _dispose = NULL;
}

- (void)URLSession:(NSURLSession *)session
              task:(NSURLSessionTask *)task
willPerformHTTPRedirection:(NSHTTPURLResponse *)response
        newRequest:(NSURLRequest *)request
 completionHandler:(void (^)(NSURLRequest * _Nullable))completionHandler {
    (void)session;
    (void)task;
    (void)response;
    (void)request;
    completionHandler(nil);
}
@end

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
    size_t error_buf_len) {
    if (error_buf && error_buf_len > 0) {
        error_buf[0] = '\0';
    }
    @autoreleasepool {
        double timeout = timeout_secs > 0.0 ? timeout_secs : 30.0;
        NSMutableURLRequest *req = sonori_build_url_request(
            url, method ?: "GET", headers, header_count, timeout, error_buf, error_buf_len);
        if (!req) {
            return NULL;
        }
        if (body && body_len > 0) {
            req.HTTPBody = [NSData dataWithBytes:body length:body_len];
        }

        SonoriHttpOperation *op = [SonoriHttpOperation new];
        op.context = context;
        op.callback = callback;
        op.dispose = dispose;

        NSURLSessionConfiguration *config = sonori_ephemeral_config(timeout, timeout);
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config
                                                              delegate:op
                                                         delegateQueue:nil];
        NSURLSessionDataTask *task = [session
            dataTaskWithRequest:req
              completionHandler:^(NSData * _Nullable data,
                                  NSURLResponse * _Nullable response,
                                  NSError * _Nullable error) {
                  @autoreleasepool {
                      NSURLSession *sessionRef = nil;
                      SonoriHttpCompletionCallback cb = NULL;
                      void *ctx = NULL;
                      @synchronized(op) {
                          if (op.completed) return;
                          op.completed = YES;
                          cb = op.callback;
                          ctx = op.context;
                          op.callback = NULL;
                          sessionRef = op.session;
                          op.session = nil;
                          op.task = nil;
                      }
                      [sessionRef finishTasksAndInvalidate];
                      if (!cb) return;

                      if (error) {
                          BOOL isCancelled = [error.domain isEqualToString:NSURLErrorDomain] &&
                                             error.code == NSURLErrorCancelled;
                          BOOL isTimedOut = [error.domain isEqualToString:NSURLErrorDomain] &&
                                            error.code == NSURLErrorTimedOut;
                          NSString *errMsg = error.localizedDescription ?: @"NSURLSession error";
                          const char *errUtf8 = errMsg.UTF8String;
                          cb(ctx, 0, NULL, 0, NULL, 0, isCancelled, isTimedOut,
                             errUtf8 ? errUtf8 : "NSURLSession error");
                          (void)[errMsg length];
                          return;
                      }

                      NSMutableArray<NSString *> *keepAlive = [NSMutableArray new];
                      uint16_t status = 0;
                      SonoriHttpHeader *cHeaders = NULL;
                      size_t count = 0;
                      if (!sonori_extract_http_response(response, &status, &cHeaders, &count, keepAlive)) {
                          cb(ctx, 0, NULL, 0, NULL, 0, false, false, "non-HTTP response");
                          (void)[keepAlive count];
                          keepAlive = nil;
                          return;
                      }

                      const uint8_t *bytes = data.length > 0 ? (const uint8_t *)data.bytes : NULL;
                      cb(ctx, status, cHeaders, count, bytes, (size_t)data.length, false, false, NULL);
                      if (cHeaders) {
                          free(cHeaders);
                      }
                      (void)[keepAlive count];
                      (void)[data length];
                      keepAlive = nil;
                  }
              }];
        if (!task) {
            [session invalidateAndCancel];
            op.context = NULL;
            op.dispose = NULL;
            op.callback = NULL;
            sonori_net_write_error(error_buf, error_buf_len, @"NSURLSessionDataTask creation failed");
            return NULL;
        }
        op.session = session;
        op.task = task;
        void *retained = (__bridge_retained void *)op;
        [task resume];
        return retained;
    }
}

void sonori_http_cancel(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        SonoriHttpOperation *op = (__bridge SonoriHttpOperation *)handle;
        NSURLSessionTask *task = nil;
        NSURLSession *session = nil;
        @synchronized(op) {
            if (op.completed) return;
            task = op.task;
            session = op.session;
        }
        [task cancel];
        [session invalidateAndCancel];
    }
}

void sonori_http_release(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        SonoriHttpOperation *op = (__bridge_transfer SonoriHttpOperation *)handle;
        NSURLSessionTask *task = nil;
        NSURLSession *session = nil;
        @synchronized(op) {
            op.completed = YES;
            op.callback = NULL;
            task = op.task;
            session = op.session;
            op.task = nil;
            op.session = nil;
        }
        [task cancel];
        [session invalidateAndCancel];
    }
}

static BOOL sonori_is_cancelled_error(NSError * _Nullable error) {
    return error && [error.domain isEqualToString:NSURLErrorDomain] &&
           error.code == NSURLErrorCancelled;
}

static BOOL sonori_is_timed_out_error(NSError * _Nullable error) {
    return error && [error.domain isEqualToString:NSURLErrorDomain] &&
           error.code == NSURLErrorTimedOut;
}

@interface SonoriWsOperation : NSObject <NSURLSessionWebSocketDelegate>
@property(nonatomic, strong, nullable) NSURLSession *session;
@property(nonatomic, strong, nullable) NSURLSessionWebSocketTask *task;
@property(nonatomic) void *context;
@property(nonatomic) SonoriWsEventCallback callback;
@property(nonatomic) SonoriHttpContextDispose dispose;
@property(nonatomic) BOOL opened;
@property(nonatomic) BOOL completed;
@property(nonatomic) BOOL cancelled;
@property(nonatomic) BOOL closeEmitted;
@end

@implementation SonoriWsOperation
- (void)dealloc {
    if (_context && _dispose) {
        _dispose(_context);
    }
    _context = NULL;
    _callback = NULL;
    _dispose = NULL;
}

- (void)URLSession:(NSURLSession *)session
              task:(NSURLSessionTask *)task
willPerformHTTPRedirection:(NSHTTPURLResponse *)response
        newRequest:(NSURLRequest *)request
 completionHandler:(void (^)(NSURLRequest * _Nullable))completionHandler {
    (void)session;
    (void)task;
    (void)response;
    (void)request;
    completionHandler(nil);
}

- (void)URLSession:(NSURLSession *)session
     webSocketTask:(NSURLSessionWebSocketTask *)webSocketTask
didOpenWithProtocol:(NSString * _Nullable)protocol {
    (void)session;
    (void)protocol;
    @autoreleasepool {
        SonoriWsOperation *strongSelf = self;
        SonoriWsEventCallback cb = NULL;
        void *ctx = NULL;
        @synchronized(strongSelf) {
            if (strongSelf.completed || strongSelf.opened) return;
            strongSelf.opened = YES;
            cb = strongSelf.callback;
            ctx = strongSelf.context;
        }
        if (!cb) return;
        NSMutableArray<NSString *> *keepAlive = [NSMutableArray new];
        uint16_t status = 101;
        SonoriHttpHeader *cHeaders = NULL;
        size_t count = 0;
        if (sonori_extract_http_response(
                webSocketTask.response, &status, &cHeaders, &count, keepAlive)) {
            if (status == 0) status = 101;
        } else {
            status = 101;
        }
        cb(ctx, SONORI_WS_EVENT_OPEN, status, cHeaders, count, NULL, 0, false, false, NULL);
        if (cHeaders) {
            free(cHeaders);
        }
        (void)[keepAlive count];
        keepAlive = nil;
    }
}

- (void)URLSession:(NSURLSession *)session
     webSocketTask:(NSURLSessionWebSocketTask *)webSocketTask
  didCloseWithCode:(NSURLSessionWebSocketCloseCode)closeCode
            reason:(NSData * _Nullable)reason {
    (void)session;
    (void)webSocketTask;
    @autoreleasepool {
        SonoriWsOperation *strongSelf = self;
        SonoriWsEventCallback cb = NULL;
        void *ctx = NULL;
        BOOL cancelled = NO;
        @synchronized(strongSelf) {
            if (strongSelf.completed || strongSelf.closeEmitted) return;
            strongSelf.closeEmitted = YES;
            cb = strongSelf.callback;
            ctx = strongSelf.context;
            cancelled = strongSelf.cancelled;
        }
        if (!cb) return;
        if (cancelled) {
            cb(ctx, SONORI_WS_EVENT_FAILED, 0, NULL, 0, NULL, 0, true, false,
               "WebSocket cancelled");
            return;
        }
        const uint8_t *bytes = reason.length > 0 ? (const uint8_t *)reason.bytes : NULL;
        cb(ctx, SONORI_WS_EVENT_CLOSED, (uint16_t)closeCode, NULL, 0,
           bytes, (size_t)reason.length, false, false, NULL);
        (void)[reason length];
    }
}

- (void)URLSession:(NSURLSession *)session
              task:(NSURLSessionTask *)task
didCompleteWithError:(NSError * _Nullable)error {
    (void)session;
    @autoreleasepool {
        SonoriWsOperation *strongSelf = self;
        NSURLSession *sessionRef = nil;
        SonoriWsEventCallback cb = NULL;
        void *ctx = NULL;
        BOOL wasOpened = NO;
        BOOL wasCancelled = NO;
        BOOL alreadyClosed = NO;
        @synchronized(strongSelf) {
            if (strongSelf.completed) return;
            strongSelf.completed = YES;
            wasOpened = strongSelf.opened;
            wasCancelled = strongSelf.cancelled;
            alreadyClosed = strongSelf.closeEmitted;
            cb = strongSelf.callback;
            ctx = strongSelf.context;
            strongSelf.callback = NULL;
            sessionRef = strongSelf.session;
            strongSelf.session = nil;
            strongSelf.task = nil;
        }
        [sessionRef finishTasksAndInvalidate];
        if (!cb) return;

        if (!wasOpened) {
            NSMutableArray<NSString *> *keepAlive = [NSMutableArray new];
            uint16_t status = 0;
            SonoriHttpHeader *cHeaders = NULL;
            size_t count = 0;
            sonori_extract_http_response(task.response, &status, &cHeaders, &count, keepAlive);
            BOOL isCancelled = wasCancelled || sonori_is_cancelled_error(error);
            BOOL isTimedOut = sonori_is_timed_out_error(error);
            NSString *errMsg = error.localizedDescription ?: @"WebSocket handshake failed";
            const char *errUtf8 = errMsg.UTF8String;
            cb(ctx, SONORI_WS_EVENT_FAILED, status, cHeaders, count, NULL, 0,
               isCancelled, isTimedOut, errUtf8 ?: "WebSocket handshake failed");
            if (cHeaders) {
                free(cHeaders);
            }
            (void)[keepAlive count];
            (void)[errMsg length];
            keepAlive = nil;
            return;
        }

        if (alreadyClosed) return;
        if (!error && !wasCancelled) {
            NSURLSessionWebSocketTask *wsTask =
                [task isKindOfClass:[NSURLSessionWebSocketTask class]]
                    ? (NSURLSessionWebSocketTask *)task
                    : nil;
            if (wsTask && wsTask.closeCode != NSURLSessionWebSocketCloseCodeInvalid) {
                cb(ctx, SONORI_WS_EVENT_CLOSED, (uint16_t)wsTask.closeCode, NULL, 0, NULL, 0,
                   false, false, NULL);
            } else {
                cb(ctx, SONORI_WS_EVENT_FAILED, 0, NULL, 0, NULL, 0,
                   false, false, "WebSocket closed without close frame");
            }
            return;
        }

        BOOL isCancelled = wasCancelled || sonori_is_cancelled_error(error);
        BOOL isTimedOut = sonori_is_timed_out_error(error);
        NSString *errMsg = error.localizedDescription ?: @"WebSocket closed";
        const char *errUtf8 = errMsg.UTF8String;
        cb(ctx, SONORI_WS_EVENT_FAILED, 0, NULL, 0, NULL, 0,
           isCancelled, isTimedOut, errUtf8 ?: "WebSocket closed");
        (void)[errMsg length];
    }
}
@end

void *sonori_ws_connect(
    const char *url,
    const SonoriHttpHeader *headers,
    size_t header_count,
    double timeout_secs,
    void *context,
    SonoriWsEventCallback callback,
    SonoriHttpContextDispose dispose,
    char *error_buf,
    size_t error_buf_len) {
    if (error_buf && error_buf_len > 0) {
        error_buf[0] = '\0';
    }
    @autoreleasepool {
        double timeout = timeout_secs > 0.0 ? timeout_secs : 30.0;
        NSMutableURLRequest *req = sonori_build_url_request(
            url, NULL, headers, header_count, timeout, error_buf, error_buf_len);
        if (!req) {
            return NULL;
        }
        NSString *scheme = req.URL.scheme.lowercaseString ?: @"";
        if (![scheme isEqualToString:@"ws"] && ![scheme isEqualToString:@"wss"]) {
            sonori_net_write_error(error_buf, error_buf_len, @"WebSocket URL must use ws or wss scheme");
            return NULL;
        }

        SonoriWsOperation *op = [SonoriWsOperation new];
        op.context = context;
        op.callback = callback;
        op.dispose = dispose;

        double resTimeout = timeout > 60.0 ? timeout : 60.0;
        NSURLSessionConfiguration *config = sonori_ephemeral_config(timeout, resTimeout);
        NSURLSession *session = [NSURLSession sessionWithConfiguration:config
                                                              delegate:op
                                                         delegateQueue:nil];
        NSURLSessionWebSocketTask *task = [session webSocketTaskWithRequest:req];
        if (!task) {
            [session invalidateAndCancel];
            op.context = NULL;
            op.dispose = NULL;
            op.callback = NULL;
            sonori_net_write_error(
                error_buf, error_buf_len, @"NSURLSessionWebSocketTask creation failed");
            return NULL;
        }
        task.maximumMessageSize = 4 * 1024 * 1024;
        op.session = session;
        op.task = task;
        void *retained = (__bridge_retained void *)op;
        [task resume];
        return retained;
    }
}

bool sonori_ws_send_text(
    void *handle,
    const char *utf8_text,
    char *error_buf,
    size_t error_buf_len) {
    if (error_buf && error_buf_len > 0) {
        error_buf[0] = '\0';
    }
    if (!handle || !utf8_text) {
        sonori_net_write_error(error_buf, error_buf_len, @"invalid WebSocket send arguments");
        return false;
    }
    @autoreleasepool {
        NSString *text = [NSString stringWithUTF8String:utf8_text];
        if (!text) {
            sonori_net_write_error(error_buf, error_buf_len, @"WebSocket payload is not valid UTF-8");
            return false;
        }
        SonoriWsOperation *op = (__bridge SonoriWsOperation *)handle;
        NSURLSessionWebSocketTask *task = nil;
        @synchronized(op) {
            if (op.completed || op.cancelled || op.closeEmitted || !op.task) {
                sonori_net_write_error(error_buf, error_buf_len, @"WebSocket is not open");
                return false;
            }
            task = op.task;
        }
        SonoriWsOperation *strongOp = op;
        NSURLSessionWebSocketMessage *msg =
            [[NSURLSessionWebSocketMessage alloc] initWithString:text];
        [task sendMessage:msg
            completionHandler:^(NSError * _Nullable error) {
                @autoreleasepool {
                    SonoriWsEventCallback cb = NULL;
                    void *ctx = NULL;
                    BOOL cancelled = NO;
                    @synchronized(strongOp) {
                        if (strongOp.completed) return;
                        cb = strongOp.callback;
                        ctx = strongOp.context;
                        cancelled = strongOp.cancelled;
                    }
                    if (!cb) return;
                    if (!error && !cancelled) {
                        cb(ctx, SONORI_WS_EVENT_SEND_OK, 0, NULL, 0, NULL, 0, false, false, NULL);
                        return;
                    }
                    BOOL isCancelled = cancelled || sonori_is_cancelled_error(error);
                    BOOL isTimedOut = sonori_is_timed_out_error(error);
                    NSString *errMsg = error.localizedDescription ?: @"WebSocket send failed";
                    const char *errUtf8 = errMsg.UTF8String;
                    cb(ctx, SONORI_WS_EVENT_FAILED, 0, NULL, 0, NULL, 0,
                       isCancelled, isTimedOut, errUtf8 ?: "WebSocket send failed");
                    (void)[errMsg length];
                }
            }];
        return true;
    }
}

bool sonori_ws_receive(
    void *handle,
    char *error_buf,
    size_t error_buf_len) {
    if (error_buf && error_buf_len > 0) {
        error_buf[0] = '\0';
    }
    if (!handle) {
        sonori_net_write_error(error_buf, error_buf_len, @"invalid WebSocket handle");
        return false;
    }
    @autoreleasepool {
        SonoriWsOperation *op = (__bridge SonoriWsOperation *)handle;
        NSURLSessionWebSocketTask *task = nil;
        @synchronized(op) {
            if (op.completed || op.cancelled || op.closeEmitted || !op.task) {
                sonori_net_write_error(error_buf, error_buf_len, @"WebSocket is not open");
                return false;
            }
            task = op.task;
        }
        SonoriWsOperation *strongOp = op;
        [task receiveMessageWithCompletionHandler:^(
                  NSURLSessionWebSocketMessage * _Nullable message,
                  NSError * _Nullable error) {
            @autoreleasepool {
                SonoriWsEventCallback cb = NULL;
                void *ctx = NULL;
                BOOL cancelled = NO;
                @synchronized(strongOp) {
                    if (strongOp.completed) return;
                    cb = strongOp.callback;
                    ctx = strongOp.context;
                    cancelled = strongOp.cancelled;
                }
                if (!cb) return;
                if (!error && message && !cancelled) {
                    if (message.type == NSURLSessionWebSocketMessageTypeString) {
                        NSData *utf8Data = [message.string dataUsingEncoding:NSUTF8StringEncoding];
                        const uint8_t *bytes =
                            utf8Data.length > 0 ? (const uint8_t *)utf8Data.bytes : NULL;
                        cb(ctx, SONORI_WS_EVENT_TEXT, 0, NULL, 0,
                           bytes, (size_t)utf8Data.length, false, false, NULL);
                        (void)[utf8Data length];
                        utf8Data = nil;
                    } else {
                        NSData *data = message.data;
                        const uint8_t *bytes =
                            data.length > 0 ? (const uint8_t *)data.bytes : NULL;
                        cb(ctx, SONORI_WS_EVENT_BINARY, 0, NULL, 0,
                           bytes, (size_t)data.length, false, false, NULL);
                        (void)[data length];
                        data = nil;
                    }
                    return;
                }
                if (!cancelled && task.closeCode != NSURLSessionWebSocketCloseCodeInvalid) {
                    return;
                }
                BOOL isCancelled = cancelled || sonori_is_cancelled_error(error);
                BOOL isTimedOut = sonori_is_timed_out_error(error);
                NSString *errMsg = error.localizedDescription ?: @"WebSocket receive failed";
                const char *errUtf8 = errMsg.UTF8String;
                cb(ctx, SONORI_WS_EVENT_FAILED, 0, NULL, 0, NULL, 0,
                   isCancelled, isTimedOut, errUtf8 ?: "WebSocket receive failed");
                (void)[errMsg length];
            }
        }];
        return true;
    }
}

void sonori_ws_cancel(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        SonoriWsOperation *op = (__bridge SonoriWsOperation *)handle;
        NSURLSessionWebSocketTask *task = nil;
        NSURLSession *session = nil;
        @synchronized(op) {
            if (op.completed) return;
            op.cancelled = YES;
            task = op.task;
            session = op.session;
        }
        if (task) {
            [task cancelWithCloseCode:NSURLSessionWebSocketCloseCodeGoingAway reason:nil];
        }
        [session invalidateAndCancel];
    }
}

void sonori_ws_release(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        SonoriWsOperation *op = (__bridge_transfer SonoriWsOperation *)handle;
        NSURLSessionWebSocketTask *task = nil;
        NSURLSession *session = nil;
        @synchronized(op) {
            op.completed = YES;
            op.cancelled = YES;
            op.callback = NULL;
            task = op.task;
            session = op.session;
            op.task = nil;
            op.session = nil;
        }
        if (task) {
            [task cancelWithCloseCode:NSURLSessionWebSocketCloseCodeGoingAway reason:nil];
        }
        [session invalidateAndCancel];
    }
}
