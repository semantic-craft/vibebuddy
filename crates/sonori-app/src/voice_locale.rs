use sonori_contract::VoiceProvider;

/// Resolves a BCP-47 voice locale tag for known locale-tagged or language-specific voices.
///
/// Returns `None` for multilingual or unspecified voices so callers can supply their
/// preferred fallback (typically `"zh-CN"`).
pub fn resolve_voice_language(provider: Option<VoiceProvider>, voice_id: &str) -> Option<&'static str> {
    let trimmed = voice_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bare = trimmed
        .split_once(':')
        .map(|(_, rest)| rest.trim())
        .unwrap_or(trimmed);

    // Locale-prefixed voice IDs (EdgeTTS / BCP-47 style, e.g. `zh-CN-XiaoxiaoNeural`, `en-US-AvaMultilingualNeural`).
    for (prefix, locale) in [
        ("zh-cn", "zh-CN"),
        ("zh-tw", "zh-TW"),
        ("zh-hk", "zh-HK"),
        ("ja-jp", "ja-JP"),
        ("en-us", "en-US"),
        ("en-gb", "en-GB"),
        ("en-au", "en-AU"),
        ("ko-kr", "ko-KR"),
        ("fr-fr", "fr-FR"),
        ("de-de", "de-DE"),
        ("es-es", "es-ES"),
        ("it-it", "it-IT"),
        ("pt-br", "pt-BR"),
        ("ru-ru", "ru-RU"),
    ] {
        let lower = bare.to_ascii_lowercase();
        if lower == prefix || lower.starts_with(&format!("{prefix}-")) {
            return Some(locale);
        }
    }

    match provider {
        None => match bare {
            "Ting-Ting" | "system-tingting" => Some("zh-CN"),
            "Meijia" => Some("zh-TW"),
            "Sin-ji" => Some("zh-HK"),
            "Kyoko" | "Otoya" => Some("ja-JP"),
            "Yuna" => Some("ko-KR"),
            "Daniel" | "Kate" | "Oliver" | "Serena" => Some("en-GB"),
            "Karen" | "Lee" => Some("en-AU"),
            "Samantha" | "Alex" | "Victoria" | "Allison" | "Ava" | "Susan" => Some("en-US"),
            _ => None,
        },
        Some(VoiceProvider::Doubao) => {
            if bare.starts_with("zh_") || bare == "doubao-vv" {
                Some("zh-CN")
            } else if bare.starts_with("en_") {
                Some("en-US")
            } else {
                None
            }
        }
        Some(VoiceProvider::Minimax) => {
            if bare.starts_with("female-") || bare.starts_with("male-") {
                Some("zh-CN")
            } else {
                None
            }
        }
        Some(
            VoiceProvider::EdgeTTS
            | VoiceProvider::Openai
            | VoiceProvider::Qwen
            | VoiceProvider::Gemini
            | VoiceProvider::Grok
            | VoiceProvider::Mimo
            | VoiceProvider::Deepseek,
        ) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_edge_system_doubao_and_multilingual_voices() {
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
