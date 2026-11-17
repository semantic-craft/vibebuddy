pub mod edge;
pub mod voices;
pub mod wire;
pub mod wire_parse;

pub use edge::{build_edge_ssml, extract_edge_ws_audio_payload, EdgeSecMsGecClock};
pub use voices::resolve_voice_language;
pub use wire::{
    build_provider_request, default_http_200, default_speed, default_volume,
    ProviderSynthesisConfig, ProviderWireResponse, ProviderWireSpec, QwenEndpointMode,
};
pub use wire_parse::{parse_provider_response, parse_provider_response_owned};
