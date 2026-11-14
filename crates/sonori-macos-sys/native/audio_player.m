#import <AVFoundation/AVFoundation.h>
#import <string.h>
#import "audio_player.h"

static void sonori_write_error(char *buf, size_t buf_len, NSString *message) {
    if (!buf || buf_len == 0) return;
    const char *utf8 = (message ?: @"unknown audio player error").UTF8String;
    if (!utf8) utf8 = "unknown audio player error";
    strlcpy(buf, utf8, buf_len);
}

@interface SonoriAudioPlayerOperation : NSObject <AVAudioPlayerDelegate>
@property(nonatomic, strong, nullable) AVAudioPlayer *player;
@property(nonatomic) void *context;
@property(nonatomic) SonoriAudioPlayerCallback callback;
@property(nonatomic) SonoriAudioPlayerContextDispose dispose;
@property(nonatomic) BOOL terminal;
@end

@implementation SonoriAudioPlayerOperation
- (void)dealloc {
    _player.delegate = nil;
    if (_context && _dispose) {
        _dispose(_context);
    }
    _context = NULL;
    _callback = NULL;
    _dispose = NULL;
}

- (void)emitTerminal:(BOOL)finished detail:(NSString *)detail {
    SonoriAudioPlayerOperation *strongSelf = self;
    SonoriAudioPlayerCallback cb = NULL;
    void *ctx = NULL;
    @synchronized(strongSelf) {
        if (strongSelf.terminal) return;
        strongSelf.terminal = YES;
        cb = strongSelf.callback;
        ctx = strongSelf.context;
        strongSelf.callback = NULL;
    }
    if (cb) {
        const char *utf8 = detail ? detail.UTF8String : NULL;
        cb(ctx, finished, utf8);
    }
}

- (void)audioPlayerDidFinishPlaying:(AVAudioPlayer *)player successfully:(BOOL)flag {
    (void)player;
    @autoreleasepool {
        [self emitTerminal:flag detail:flag ? nil : @"audio playback finished unsuccessfully"];
    }
}

- (void)audioPlayerDecodeErrorDidOccur:(AVAudioPlayer *)player error:(NSError *)error {
    (void)player;
    @autoreleasepool {
        [self emitTerminal:NO detail:error.localizedDescription ?: @"audio decode error"];
    }
}
@end

void *sonori_audio_player_start(
    const uint8_t *bytes,
    size_t len,
    float rate,
    float volume,
    void *context,
    SonoriAudioPlayerCallback callback,
    SonoriAudioPlayerContextDispose dispose,
    char *error_buf,
    size_t error_buf_len) {
    if (error_buf && error_buf_len > 0) {
        error_buf[0] = '\0';
    }
    if (!bytes || len == 0) {
        sonori_write_error(error_buf, error_buf_len, @"empty audio payload");
        return NULL;
    }
    @autoreleasepool {
        NSData *data = [NSData dataWithBytes:bytes length:len];
        if (!data) {
            sonori_write_error(error_buf, error_buf_len, @"failed to allocate NSData");
            return NULL;
        }
        NSError *error = nil;
        AVAudioPlayer *player = [[AVAudioPlayer alloc] initWithData:data error:&error];
        if (!player) {
            sonori_write_error(
                error_buf,
                error_buf_len,
                error.localizedDescription ?: @"AVAudioPlayer rejected audio data");
            return NULL;
        }
        SonoriAudioPlayerOperation *op = [SonoriAudioPlayerOperation new];
        op.context = context;
        op.callback = callback;
        op.dispose = dispose;
        op.player = player;
        player.enableRate = YES;
        float clampedRate = rate < 0.5f ? 0.5f : (rate > 2.0f ? 2.0f : rate);
        float clampedVolume = volume < 0.0f ? 0.0f : (volume > 1.0f ? 1.0f : volume);
        player.rate = clampedRate;
        player.volume = clampedVolume;
        player.delegate = op;
        if (![player prepareToPlay]) {
            player.delegate = nil;
            op.context = NULL;
            op.dispose = NULL;
            op.callback = NULL;
            op.player = nil;
            sonori_write_error(error_buf, error_buf_len, @"AVAudioPlayer failed to prepare playback");
            return NULL;
        }
        if (![player play]) {
            player.delegate = nil;
            op.context = NULL;
            op.dispose = NULL;
            op.callback = NULL;
            op.player = nil;
            sonori_write_error(error_buf, error_buf_len, @"AVAudioPlayer failed to start playback");
            return NULL;
        }
        return (__bridge_retained void *)op;
    }
}

bool sonori_audio_player_is_playing(void *handle) {
    if (!handle) return false;
    @autoreleasepool {
        SonoriAudioPlayerOperation *op = (__bridge SonoriAudioPlayerOperation *)handle;
        @synchronized(op) {
            return !op.terminal && op.player != nil && op.player.isPlaying;
        }
    }
}

void sonori_audio_player_stop(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        SonoriAudioPlayerOperation *op = (__bridge SonoriAudioPlayerOperation *)handle;
        AVAudioPlayer *player = nil;
        @synchronized(op) {
            op.terminal = YES;
            op.callback = NULL;
            player = op.player;
            player.delegate = nil;
        }
        if (player) {
            [player stop];
        }
    }
}

void sonori_audio_player_release(void *handle) {
    if (!handle) return;
    @autoreleasepool {
        SonoriAudioPlayerOperation *op = (__bridge_transfer SonoriAudioPlayerOperation *)handle;
        AVAudioPlayer *player = nil;
        @synchronized(op) {
            op.terminal = YES;
            op.callback = NULL;
            player = op.player;
            player.delegate = nil;
            op.player = nil;
        }
        if (player) {
            [player stop];
        }
    }
}
