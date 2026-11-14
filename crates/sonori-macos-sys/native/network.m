#import <Foundation/Foundation.h>
#import <stdlib.h>
#import <string.h>
#import "network.h"

static void sonori_net_write_error(char *buf, size_t buf_len, NSString *message) {
    if (!buf || buf_len == 0) return;
    const char *utf8 = (message ?: @"unknown HTTP error").UTF8String;
    if (!utf8) utf8 = "unknown HTTP error";
    strlcpy(buf, utf8, buf_len);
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
    if (!url) {
        sonori_net_write_error(error_buf, error_buf_len, @"invalid URL string");
        return NULL;
    }
    @autoreleasepool {
        NSString *urlStr = [NSString stringWithUTF8String:url];
        NSURL *nsUrl = urlStr ? [NSURL URLWithString:urlStr] : nil;
        if (!nsUrl) {
            sonori_net_write_error(
                error_buf,
                error_buf_len,
                [NSString stringWithFormat:@"NSURL rejected url: %s", url]);
            return NULL;
        }
        double timeout = timeout_secs > 0.0 ? timeout_secs : 30.0;
        NSMutableURLRequest *req =
            [NSMutableURLRequest requestWithURL:nsUrl
                                    cachePolicy:NSURLRequestReloadIgnoringLocalCacheData
                                timeoutInterval:timeout];
        if (!req) {
            sonori_net_write_error(error_buf, error_buf_len, @"NSMutableURLRequest creation failed");
            return NULL;
        }
        NSString *methodStr = method ? [NSString stringWithUTF8String:method] : @"GET";
        req.HTTPMethod = methodStr ?: @"GET";
        for (size_t i = 0; i < header_count; i++) {
            if (!headers[i].name || !headers[i].value) continue;
            NSString *k = [NSString stringWithUTF8String:headers[i].name];
            NSString *v = [NSString stringWithUTF8String:headers[i].value];
            if (k && v) {
                [req setValue:v forHTTPHeaderField:k];
            }
        }
        if (body && body_len > 0) {
            req.HTTPBody = [NSData dataWithBytes:body length:body_len];
        }

        SonoriHttpOperation *op = [SonoriHttpOperation new];
        op.context = context;
        op.callback = callback;
        op.dispose = dispose;

        NSURLSessionConfiguration *config = [NSURLSessionConfiguration ephemeralSessionConfiguration];
        config.requestCachePolicy = NSURLRequestReloadIgnoringLocalCacheData;
        config.URLCache = nil;
        config.HTTPCookieStorage = nil;
        config.URLCredentialStorage = nil;
        config.timeoutIntervalForRequest = timeout;
        config.timeoutIntervalForResource = timeout;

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
                          const char *errUtf8 =
                              (error.localizedDescription ?: @"NSURLSession error").UTF8String;
                          cb(ctx, 0, NULL, 0, NULL, 0, isCancelled, isTimedOut,
                             errUtf8 ? errUtf8 : "NSURLSession error");
                          return;
                      }

                      if (![response isKindOfClass:[NSHTTPURLResponse class]]) {
                          cb(ctx, 0, NULL, 0, NULL, 0, false, false, "non-HTTP response");
                          return;
                      }
                      NSHTTPURLResponse *httpResp = (NSHTTPURLResponse *)response;
                      NSInteger code = httpResp.statusCode;
                      if (code < 0) code = 0;
                      if (code > 999) code = 999;
                      uint16_t status = (uint16_t)code;
                      NSDictionary *headerDict = httpResp.allHeaderFields;

                      NSMutableArray<NSString *> *keepAlive = [NSMutableArray new];
                      SonoriHttpHeader *cHeaders = NULL;
                      size_t count = headerDict.count;
                      size_t idx = 0;
                      if (count > 0) {
                          cHeaders = (SonoriHttpHeader *)calloc(count, sizeof(SonoriHttpHeader));
                          if (cHeaders) {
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
                          }
                      }

                      const uint8_t *bytes = data.length > 0 ? (const uint8_t *)data.bytes : NULL;
                      cb(ctx, status, cHeaders, idx, bytes, (size_t)data.length, false, false, NULL);
                      if (cHeaders) {
                          free(cHeaders);
                      }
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
