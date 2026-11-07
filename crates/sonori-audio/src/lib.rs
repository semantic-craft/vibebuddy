//! Speech synthesis, LLM summary/rewrite pipeline, and continuous PCM playback queue.
//! Populated in Slice D (summary & language gate) and Slice E (TTS providers & PCM ring buffer).

use sonori_contract::{GenerationId, VoiceProvider};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SynthesisRequest {
    pub provider: VoiceProvider,
    pub voice_id: String,
    pub text: String,
    pub generation: GenerationId,
}
