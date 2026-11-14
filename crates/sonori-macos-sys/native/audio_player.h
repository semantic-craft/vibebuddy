#ifndef SONORI_AUDIO_PLAYER_H
#define SONORI_AUDIO_PLAYER_H

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef void (*SonoriAudioPlayerCallback)(
    void *context,
    bool finished,
    const char *error_message);
typedef void (*SonoriAudioPlayerContextDispose)(void *context);

void *sonori_audio_player_start(
    const uint8_t *bytes,
    size_t len,
    float rate,
    float volume,
    void *context,
    SonoriAudioPlayerCallback callback,
    SonoriAudioPlayerContextDispose dispose,
    char *error_buf,
    size_t error_buf_len);

bool sonori_audio_player_is_playing(void *handle);
void sonori_audio_player_stop(void *handle);
void sonori_audio_player_release(void *handle);

#endif
