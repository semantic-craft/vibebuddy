#ifndef SONORI_SPEECH_H
#define SONORI_SPEECH_H
#include <stddef.h>
#include <stdbool.h>

typedef void (*SonoriSpeechCallback)(void *context, int event, const char *detail,
                                    float rate, float pitch, float volume, bool speaking);
typedef void (*SonoriSpeechDispose)(void *context);
void *sonori_speech_start(const char *voice, const char *const *chunks, size_t count,
                         float rate, float pitch, float volume, void *context,
                         SonoriSpeechCallback callback, SonoriSpeechDispose dispose);
void sonori_speech_cancel(void *operation);
void sonori_speech_release(void *operation);
#endif
