use sonori_contract::VoiceProvider;

/// Resolves the canonical BCP-47 locale for locale-tagged or language-specific voice IDs.
/// Returns `None` for multilingual or unspecified voices so callers can choose a fallback.
pub fn resolve_voice_language(
    provider: Option<VoiceProvider>,
    voice_id: &str,
) -> Option<&'static str> {
    let trimmed = voice_id.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bare = trimmed
        .split_once(':')
        .map(|(_, rest)| rest.trim())
        .unwrap_or(trimmed);
    if bare.is_empty() {
        return None;
    }

    if let Some(locale) = match_locale_tag(bare) {
        return Some(locale);
    }

    if provider.is_none() {
        return match bare {
            "Ting-Ting" | "Tingting" | "system-tingting" => Some("zh-CN"),
            "Meijia" => Some("zh-TW"),
            "Sin-ji" => Some("zh-HK"),
            "Samantha" | "Alex" => Some("en-US"),
            "Kyoko" => Some("ja-JP"),
            "Yuna" => Some("ko-KR"),
            _ => None,
        };
    }

    if matches!(provider, Some(VoiceProvider::Doubao))
        && (bare.starts_with("zh_") || bare == "doubao-vv")
    {
        return Some("zh-CN");
    }

    None
}

fn match_locale_tag(voice_id: &str) -> Option<&'static str> {
    const LOCALES: [(&str, &str); 7] = [
        ("zh-cn", "zh-CN"),
        ("zh-tw", "zh-TW"),
        ("zh-hk", "zh-HK"),
        ("ja-jp", "ja-JP"),
        ("en-us", "en-US"),
        ("en-gb", "en-GB"),
        ("ko-kr", "ko-KR"),
    ];
    let normalized = voice_id.to_ascii_lowercase().replace('_', "-");
    for (needle, canonical) in LOCALES {
        if normalized == needle
            || normalized.starts_with(&format!("{needle}-"))
            || normalized.contains(&format!(".{needle}."))
            || normalized.ends_with(&format!(".{needle}"))
        {
            return Some(canonical);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_edge_system_doubao_and_multilingual_voices() {
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::EdgeTTS), "zh-CN-XiaoxiaoNeural"),
            Some("zh-CN")
        );
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::EdgeTTS), "ja-JP-NanamiNeural"),
            Some("ja-JP")
        );
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::EdgeTTS), "en-US-AvaMultilingualNeural"),
            Some("en-US")
        );
        assert_eq!(
            resolve_voice_language(None, "com.apple.voice.compact.en-US.Samantha"),
            Some("en-US")
        );
        assert_eq!(resolve_voice_language(None, "Ting-Ting"), Some("zh-CN"));
        assert_eq!(resolve_voice_language(None, "Meijia"), Some("zh-TW"));
        assert_eq!(
            resolve_voice_language(Some(VoiceProvider::Doubao), "zh_female_vv_uranus_bigtts"),
            Some("zh-CN")
        );
        assert_eq!(resolve_voice_language(Some(VoiceProvider::Openai), "marin"), None);
        assert_eq!(resolve_voice_language(Some(VoiceProvider::Deepseek), "stella"), None);
    }
}
