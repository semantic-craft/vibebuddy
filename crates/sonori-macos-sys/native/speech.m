#import <AVFoundation/AVFoundation.h>
#import "speech.h"

@interface SonoriSpeechOperation : NSObject <AVSpeechSynthesizerDelegate>
@property(nonatomic, strong) AVSpeechSynthesizer *synth;
@property(nonatomic, strong) AVSpeechUtterance *lastUtterance;
@property(nonatomic) void *context;
@property(nonatomic) SonoriSpeechCallback callback;
@property(nonatomic) SonoriSpeechDispose dispose;
@property(nonatomic) BOOL terminal;
@property(nonatomic) BOOL started;
@property(nonatomic) BOOL cancelRequested;
@end

@implementation SonoriSpeechOperation
- (void)dealloc {
    if (_dispose) _dispose(_context);
}
- (void)emitLocked:(int)event
            detail:(NSString *)detail
              rate:(float)rate
             pitch:(float)pitch
            volume:(float)volume
          speaking:(BOOL)speaking {
    if (!self.callback) return;
    const char *utf8 = (detail ?: @"").UTF8String;
    self.callback(self.context, event, utf8 ? utf8 : "", rate, pitch, volume, speaking);
}
- (void)finish:(int)event
        detail:(NSString *)detail
     utterance:(AVSpeechUtterance *)utterance
      speaking:(BOOL)speaking {
    float rate = utterance.rate;
    float pitch = utterance.pitchMultiplier;
    float volume = utterance.volume;
    @synchronized(self) {
        if (self.terminal) return;
        self.terminal = YES;
        [self emitLocked:event detail:detail rate:rate pitch:pitch volume:volume speaking:speaking];
    }
}
- (void)requestCancel {
    @synchronized(self) {
        self.cancelRequested = YES;
    }
}
- (BOOL)isCancelRequestedOrTerminal {
    @synchronized(self) {
        return self.cancelRequested || self.terminal;
    }
}
- (void)speechSynthesizer:(AVSpeechSynthesizer *)synth didStartSpeechUtterance:(AVSpeechUtterance *)utterance {
    BOOL speaking = synth.isSpeaking;
    NSString *voiceId = utterance.voice.identifier;
    float rate = utterance.rate;
    float pitch = utterance.pitchMultiplier;
    float volume = utterance.volume;
    BOOL shouldStopLate = NO;
    @synchronized(self) {
        if (self.cancelRequested || self.terminal) {
            shouldStopLate = YES;
        } else if (!self.started) {
            self.started = YES;
            [self emitLocked:1 detail:voiceId rate:rate pitch:pitch volume:volume speaking:speaking];
        }
    }
    if (shouldStopLate) {
        [synth stopSpeakingAtBoundary:AVSpeechBoundaryImmediate];
    }
}
- (void)speechSynthesizer:(AVSpeechSynthesizer *)synth didFinishSpeechUtterance:(AVSpeechUtterance *)utterance {
    BOOL speaking = synth.isSpeaking;
    @synchronized(self) {
        if (utterance != self.lastUtterance || self.terminal) return;
        self.terminal = YES;
        [self emitLocked:self.cancelRequested ? 3 : 2
                  detail:@""
                    rate:utterance.rate
                   pitch:utterance.pitchMultiplier
                  volume:utterance.volume
                speaking:speaking];
    }
}
- (void)speechSynthesizer:(AVSpeechSynthesizer *)synth didCancelSpeechUtterance:(AVSpeechUtterance *)utterance {
    BOOL speaking = synth.isSpeaking;
    [self finish:3 detail:@"" utterance:utterance speaking:speaking];
}
- (void)cancel {
    AVSpeechSynthesizer *synth = nil;
    AVSpeechUtterance *lastUtterance = nil;
    @synchronized(self) {
        self.cancelRequested = YES;
        if (self.terminal) return;
        synth = self.synth;
        lastUtterance = self.lastUtterance;
    }
    if (![synth stopSpeakingAtBoundary:AVSpeechBoundaryImmediate]) {
        BOOL speaking = synth ? synth.isSpeaking : NO;
        [self finish:3 detail:@"" utterance:lastUtterance speaking:speaking];
    }
}
@end

void *sonori_speech_start(const char *voice, const char *const *chunks, size_t count,
                         float rate, float pitch, float volume, void *context,
                         SonoriSpeechCallback callback, SonoriSpeechDispose dispose) {
    SonoriSpeechOperation *operation = [SonoriSpeechOperation new];
    operation.context = context;
    operation.callback = callback;
    operation.dispose = dispose;
    NSString *selection = voice ? ([NSString stringWithUTF8String:voice] ?: @"") : @"";
    NSMutableArray<NSString *> *texts = [NSMutableArray new];
    for (size_t i = 0; i < count; i++) {
        NSString *chunk = chunks && chunks[i] ? [NSString stringWithUTF8String:chunks[i]] : nil;
        if (chunk) {
            [texts addObject:chunk];
        }
    }
    dispatch_async(dispatch_get_main_queue(), ^{
        if ([operation isCancelRequestedOrTerminal]) {
            [operation finish:3 detail:@"" utterance:nil speaking:NO];
            return;
        }
        AVSpeechSynthesisVoice *selected = [AVSpeechSynthesisVoice voiceWithIdentifier:selection];
        if (!selected && [selection rangeOfString:@"^[a-z]{2,3}(-[A-Za-z0-9]{2,8})*$"
                                            options:NSRegularExpressionSearch].location != NSNotFound) {
            selected = [AVSpeechSynthesisVoice voiceWithLanguage:selection];
        }
        if (!selected || texts.count == 0) {
            [operation finish:4 detail:@"system speech voice unavailable or text empty" utterance:nil speaking:NO];
            return;
        }
        NSMutableArray<AVSpeechUtterance *> *utterances = [NSMutableArray arrayWithCapacity:texts.count];
        for (NSString *text in texts) {
            AVSpeechUtterance *utterance = [AVSpeechUtterance speechUtteranceWithString:text];
            utterance.voice = selected;
            utterance.rate = rate;
            utterance.pitchMultiplier = pitch;
            utterance.volume = volume;
            [utterances addObject:utterance];
        }
        AVSpeechSynthesizer *synth = [AVSpeechSynthesizer new];
        synth.delegate = operation;
        @synchronized(operation) {
            if (operation.cancelRequested || operation.terminal) {
                synth.delegate = nil;
                if (!operation.terminal) {
                    operation.terminal = YES;
                    [operation emitLocked:3 detail:@"" rate:0.0f pitch:0.0f volume:0.0f speaking:NO];
                }
                return;
            }
            operation.synth = synth;
            operation.lastUtterance = utterances.lastObject;
        }
        for (AVSpeechUtterance *utterance in utterances) {
            [synth speakUtterance:utterance];
        }
    });
    return (__bridge_retained void *)operation;
}

void sonori_speech_cancel(void *handle) {
    if (!handle) return;
    SonoriSpeechOperation *operation = (__bridge SonoriSpeechOperation *)handle;
    [operation requestCancel];
    dispatch_async(dispatch_get_main_queue(), ^{ [operation cancel]; });
}

void sonori_speech_release(void *handle) {
    if (!handle) return;
    SonoriSpeechOperation *operation = (__bridge_transfer SonoriSpeechOperation *)handle;
    dispatch_async(dispatch_get_main_queue(), ^{ operation.synth.delegate = nil; });
}
