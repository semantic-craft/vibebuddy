use sonori_contract::VoiceProvider;

/// Resolves a BCP-47 voice locale tag for known locale-tagged or language-specific voices.
///
/// Delegates to [`sonori_audio::resolve_voice_language`] so voice-language rules stay
/// in a single canonical place.
pub fn resolve_voice_language(
    provider: Option<VoiceProvider>,
    voice_id: &str,
) -> Option<&'static str> {
    sonori_audio::resolve_voice_language(provider, voice_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delegates_to_audio_resolve_voice_language() {
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::EdgeTTS), "ja-JP-NanamiNeural"),
            Some("ja-JP")
        );
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::EdgeTTS), "en-US-AvaMultilingualNeural"),
            Some("en-US")
        );
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::EdgeTTS), "zh-TW-HsiaoChenNeural"),
            Some("zh-TW")
        );
        assert_eq!(
            resolve_voice_language(None, "Kyoko"),
            Some("ja-JP")
        );
        assert_eq!(
            resolve_voice_language(None, "Ting-Ting"),
            Some("zh-CN")
        );
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::Doubao), "zh_female_vv_uranus_bigtts"),
            Some("zh-CN")
        );
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::Openai), "marin"),
            None
        );
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::Deepseek), "stella"),
            None
        );
    }
}
