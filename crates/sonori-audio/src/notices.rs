use sonori_contract::FailureNoticeReason;
use sonori_macos_sys::TextLanguageCheck;

pub fn spoken_failure_notice(
    reason: FailureNoticeReason,
    speaker_title: &str,
    voice_locale: Option<&str>,
    is_opening: bool,
) -> Option<String> {
    if is_opening {
        return None;
    }
    let locale = voice_locale?;
    let primary = TextLanguageCheck::normalize_primary_subtag(locale)?;
    let trimmed_speaker = speaker_title.trim();

    match primary.as_str() {
        "zh" => {
            let name = if trimmed_speaker.is_empty() {
                "智能体"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "摘要或翻译没有成功。",
                FailureNoticeReason::LanguageOrVoice => "朗读语言和音色对不上。",
                FailureNoticeReason::TooLong => "内容太长。",
            };
            Some(format!("{name}的回报没有播出：{reason_str}"))
        }
        "ja" => {
            let name = if trimmed_speaker.is_empty() {
                "エージェント"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "要約か翻訳ができませんでした。",
                FailureNoticeReason::LanguageOrVoice => {
                    "読み上げの言語が音声と合っていません。"
                }
                FailureNoticeReason::TooLong => "内容が長すぎます。",
            };
            Some(format!("{name}の報告は読み上げませんでした。{reason_str}"))
        }
        "en" => {
            let name = if trimmed_speaker.is_empty() {
                "Agent"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "The summary or translation failed.",
                FailureNoticeReason::LanguageOrVoice => {
                    "The reading language does not match the voice."
                }
                FailureNoticeReason::TooLong => "It is too long.",
            };
            Some(format!("{name}'s report was not read. {reason_str}"))
        }
        "ko" => {
            let name = if trimmed_speaker.is_empty() {
                "에이전트"
            } else {
                trimmed_speaker
            };
            let reason_str = match reason {
                FailureNoticeReason::SummaryOrTranslation => "요약이나 번역에 실패했습니다.",
                FailureNoticeReason::LanguageOrVoice => "읽기 언어가 음성과 맞지 않습니다.",
                FailureNoticeReason::TooLong => "내용이 너무 깁니다.",
            };
            Some(format!("{name}의 보고를 읽지 못했습니다. {reason_str}"))
        }
        _ => None,
    }
}
