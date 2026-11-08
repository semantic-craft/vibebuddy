use crate::theme::{Font, Radius, Size};
use gpui_kit::component::Icon as KitIcon;
use gpui_kit::{
    div, img, px, rgb, white, App, Hsla, Image, ImageFormat, IntoElement, ObjectFit,
    ParentElement, Pixels, RenderOnce, Styled, StyledImage as _, Window,
};
use serde::{Deserialize, Serialize};
use sonori_contract::VoiceProvider;
use std::sync::{Arc, OnceLock};

const CINDY_MARK_20_1X: &[u8] = include_bytes!("../../../Resources/cindy-mark-20.png");
const CINDY_MARK_20_2X: &[u8] = include_bytes!("../../../Resources/cindy-mark-20@2x.png");
const CINDY_MARK_28_1X: &[u8] = include_bytes!("../../../Resources/cindy-mark-28.png");
const CINDY_MARK_28_2X: &[u8] = include_bytes!("../../../Resources/cindy-mark-28@2x.png");

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TileSize {
    #[default]
    Sidebar28,
    Inline20,
}

impl TileSize {
    #[inline]
    pub const fn side_pt(self) -> f32 {
        match self {
            Self::Sidebar28 => Size::TILE,
            Self::Inline20 => Size::TILE_INLINE,
        }
    }

    #[inline]
    pub const fn side(self) -> Pixels {
        px(self.side_pt())
    }

    #[inline]
    pub const fn corner_radius_pt(self) -> f32 {
        Radius::for_tile_pt(self.side_pt())
    }

    #[inline]
    pub const fn corner_radius(self) -> Pixels {
        Radius::for_tile(self.side_pt())
    }

    #[inline]
    pub const fn mark_side_pt(self) -> f32 {
        Size::mark_side_pt(self.side_pt())
    }

    #[inline]
    pub const fn mark_side(self) -> Pixels {
        px(self.mark_side_pt())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RasterMarkId {
    CindyMark,
}

impl RasterMarkId {
    pub const fn png_bytes(self, tile: TileSize, retina_2x: bool) -> &'static [u8] {
        match (self, tile, retina_2x) {
            (Self::CindyMark, TileSize::Inline20, false) => CINDY_MARK_20_1X,
            (Self::CindyMark, TileSize::Inline20, true) => CINDY_MARK_20_2X,
            (Self::CindyMark, TileSize::Sidebar28, false) => CINDY_MARK_28_1X,
            (Self::CindyMark, TileSize::Sidebar28, true) => CINDY_MARK_28_2X,
        }
    }

    pub fn image(self, tile: TileSize, retina_2x: bool) -> Arc<Image> {
        static CACHE_20_1X: OnceLock<Arc<Image>> = OnceLock::new();
        static CACHE_20_2X: OnceLock<Arc<Image>> = OnceLock::new();
        static CACHE_28_1X: OnceLock<Arc<Image>> = OnceLock::new();
        static CACHE_28_2X: OnceLock<Arc<Image>> = OnceLock::new();

        let slot = match (self, tile, retina_2x) {
            (Self::CindyMark, TileSize::Inline20, false) => &CACHE_20_1X,
            (Self::CindyMark, TileSize::Inline20, true) => &CACHE_20_2X,
            (Self::CindyMark, TileSize::Sidebar28, false) => &CACHE_28_1X,
            (Self::CindyMark, TileSize::Sidebar28, true) => &CACHE_28_2X,
        };
        slot.get_or_init(|| {
            Arc::new(Image::from_bytes(
                ImageFormat::Png,
                self.png_bytes(tile, retina_2x).to_vec(),
            ))
        })
        .clone()
    }
}

pub mod paths {
    pub const ZCODE: &str = "M4.48 5.30H12.40L11.29 6.88C11.12 7.12 10.83 7.27 10.52 7.27H4.48ZM19.91 5.30L10.42 18.75H4.09L13.58 5.30ZM11.61 18.75L12.73 17.17C12.90 16.92 13.19 16.77 13.50 16.77H19.52V18.75Z";
    pub const GROK_BOT: &str = "M1 9C5 4.5 10 3 14.5 5C20 7.5 23 14 23 19.5C23 22 21.5 23 19 23H5C2.5 23 1 21.5 1 19V9zM9.5 11C8.5 11.6 8.3 12.6 8.9 13.6L11 17C11.6 18 12.7 18.3 13.7 17.7C14.7 17.1 14.9 16 14.3 15L12.2 11.6C11.6 10.6 10.5 10.4 9.5 11zM15.3 8.2C14.5 8.7 14.5 9.6 15.1 10.5L17.3 14C17.9 14.9 18.8 15.2 19.5 14.7C20.2 14.2 20.1 13.3 19.6 12.4L17.4 8.9C16.8 8 16 7.7 15.3 8.2z";
    pub const GROK: &str = "M12 2.5a9.5 9.5 0 1 1 0 19a9.5 9.5 0 1 1 0-19zM12 5.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13zM4.13 22.13 1.87 19.87 19.87 1.87l2.26 2.26z";
    pub const OPENAI: &str = "M22.2819 9.8211a5.9847 5.9847 0 0 0-.5157-4.9108 6.0462 6.0462 0 0 0-6.5098-2.9A6.0651 6.0651 0 0 0 4.9807 4.1818a5.9847 5.9847 0 0 0-3.9977 2.9 6.0462 6.0462 0 0 0 .7427 7.0966 5.98 5.98 0 0 0 .511 4.9107 6.051 6.051 0 0 0 6.5146 2.9001A5.9847 5.9847 0 0 0 13.2599 24a6.0557 6.0557 0 0 0 5.7718-4.2058 5.9894 5.9894 0 0 0 3.9977-2.9001 6.0557 6.0557 0 0 0-.7475-7.0729zm-9.022 12.6081a4.4755 4.4755 0 0 1-2.8764-1.0408l.1419-.0804 4.7783-2.7582a.7948.7948 0 0 0 .3927-.6813v-6.7369l2.02 1.1686a.071.071 0 0 1 .038.052v5.5826a4.504 4.504 0 0 1-4.4945 4.4944zm-9.6607-4.1254a4.4708 4.4708 0 0 1-.5346-3.0137l.142.0852 4.783 2.7582a.7712.7712 0 0 0 .7806 0l5.8428-3.3685v2.3324a.0804.0804 0 0 1-.0332.0615L9.74 19.9502a4.4992 4.4992 0 0 1-6.1408-1.6464zM2.3408 7.8956a4.485 4.485 0 0 1 2.3655-1.9728V11.6a.7664.7664 0 0 0 .3879.6765l5.8144 3.3543-2.0201 1.1685a.0757.0757 0 0 1-.071 0l-4.8303-2.7865A4.504 4.504 0 0 1 2.3408 7.872zm16.5963 3.8558L13.1038 8.364 15.1192 7.2a.0757.0757 0 0 1 .071 0l4.8303 2.7913a4.4944 4.4944 0 0 1-.6765 8.1042v-5.6772a.79.79 0 0 0-.407-.667zm2.0107-3.0231l-.142-.0852-4.7735-2.7818a.7759.7759 0 0 0-.7854 0L9.409 9.2297V6.8974a.0662.0662 0 0 1 .0284-.0615l4.8303-2.7866a4.4992 4.4992 0 0 1 6.6802 4.66zM8.3065 12.863l-2.02-1.1638a.0804.0804 0 0 1-.038-.0567V6.0742a4.4992 4.4992 0 0 1 7.3757-3.4537l-.142.0805L8.704 5.459a.7948.7948 0 0 0-.3927.6813zm1.0976-2.3654l2.602-1.4998 2.6069 1.4998v2.9994l-2.5974 1.4997-2.6067-1.4997Z";
    pub const GEMINI: &str = "M11.04 19.32Q12 21.51 12 24q0-2.49.93-4.68.96-2.19 2.58-3.81t3.81-2.55Q21.51 12 24 12q-2.49 0-4.68-.93a12.3 12.3 0 0 1-3.81-2.58 12.3 12.3 0 0 1-2.58-3.81Q12 2.49 12 0q0 2.49-.96 4.68-.93 2.19-2.55 3.81a12.3 12.3 0 0 1-3.81 2.58Q2.49 12 0 12q2.49 0 4.68.96 2.19.93 3.81 2.55t2.55 3.81";
    pub const MINIMAX: &str = "M11.43 3.92a.86.86 0 1 0-1.718 0v14.236a1.999 1.999 0 0 1-3.997 0V9.022a.86.86 0 1 0-1.718 0v3.87a1.999 1.999 0 0 1-3.997 0V11.49a.57.57 0 0 1 1.139 0v1.404a.86.86 0 0 0 1.719 0V9.022a1.999 1.999 0 0 1 3.997 0v9.134a.86.86 0 0 0 1.719 0V3.92a1.998 1.998 0 1 1 3.996 0v11.788a.57.57 0 1 1-1.139 0zm10.572 3.105a2 2 0 0 0-1.999 1.997v7.63a.86.86 0 0 1-1.718 0V3.923a1.999 1.999 0 0 0-3.997 0v16.16a.86.86 0 0 1-1.719 0V18.08a.57.57 0 1 0-1.138 0v2a1.998 1.998 0 0 0 3.996 0V3.92a.86.86 0 0 1 1.719 0v12.73a1.999 1.999 0 0 0 3.996 0V9.023a.86.86 0 1 1 1.72 0v6.686a.57.57 0 0 0 1.138 0V9.022a2 2 0 0 0-1.998-1.997";
    pub const BYTEDANCE: &str = "M19.8772 1.4685L24 2.5326v18.9426l-4.1228 1.0563V1.4685zm-13.3481 9.428l4.115 1.0641v8.9786l-4.115 1.0642v-11.107zM0 2.572l4.115 1.0642v16.7354L0 21.428V2.572zm17.4553 5.6205v11.107l-4.1228-1.0642V9.2568l4.1228-1.0642z";
    pub const DEEPSEEK: &str = "M23.748 4.651c-.254-.124-.364.113-.512.233-.051.04-.094.09-.137.137-.372.397-.806.657-1.373.626-.829-.046-1.537.214-2.163.848-.133-.782-.575-1.248-1.247-1.548-.352-.155-.708-.311-.955-.65-.172-.24-.219-.509-.305-.774-.055-.16-.11-.323-.293-.35-.2-.031-.278.136-.356.276-.313.572-.434 1.202-.422 1.84.027 1.436.633 2.58 1.838 3.393.137.094.172.187.129.323-.082.28-.18.553-.266.833-.055.179-.137.218-.328.14a5.5 5.5 0 0 1-1.737-1.179c-.857-.828-1.631-1.743-2.597-2.46a12 12 0 0 0-.689-.47c-.985-.957.13-1.743.387-1.836.27-.098.094-.433-.778-.428-.872.003-1.67.295-2.687.685a3 3 0 0 1-.465.136 9.6 9.6 0 0 0-2.883-.101c-1.885.21-3.39 1.1-4.497 2.622C.082 8.776-.231 10.854.152 13.02c.403 2.284 1.568 4.175 3.36 5.653 1.857 1.533 3.997 2.284 6.438 2.14 1.482-.085 3.132-.284 4.994-1.86.47.234.962.328 1.78.398.629.058 1.235-.031 1.705-.129.735-.155.684-.836.418-.961-2.155-1.004-1.682-.595-2.112-.926 1.095-1.295 2.768-3.598 3.284-6.733.05-.346.115-.834.108-1.114-.004-.171.035-.238.23-.257a4.2 4.2 0 0 0 1.545-.475c1.397-.763 1.96-2.016 2.093-3.517.02-.23-.004-.467-.247-.588M11.58 18.168c-2.088-1.642-3.101-2.183-3.52-2.16-.39.024-.32.472-.234.763.09.288.207.487.371.74.114.167.192.416-.113.603-.673.416-1.842-.14-1.897-.168-1.361-.801-2.5-1.86-3.301-3.306-.775-1.393-1.225-2.888-1.299-4.482-.02-.385.094-.522.477-.592a4.7 4.7 0 0 1 1.53-.038c2.131.311 3.946 1.264 5.467 2.774.868.86 1.525 1.887 2.202 2.89.72 1.066 1.494 2.082 2.48 2.915.348.291.626.513.892.677-.802.09-2.14.109-3.055-.615zm1.001-6.44a.306.306 0 0 1 .415-.287.3.3 0 0 1 .113.074.3.3 0 0 1 .086.214c0 .17-.136.307-.308.307a.303.303 0 0 1-.306-.307m3.11 1.596c-.2.081-.4.151-.591.16a1.25 1.25 0 0 1-.798-.254c-.274-.23-.47-.358-.551-.758a1.7 1.7 0 0 1 .015-.588c.07-.327-.007-.537-.238-.727-.188-.156-.426-.199-.689-.199a.6.6 0 0 1-.254-.078.253.253 0 0 1-.114-.358 1 1 0 0 1 .192-.21c.356-.202.767-.136 1.146.016.352.144.618.408 1.001.782.392.451.462.576.685.915.176.264.336.536.446.848.066.194-.02.353-.25.45";
    pub const QWEN: &str = "M23.919 14.545 20.817 9.17l1.47-2.544a.56.56 0 0 0 0-.566l-1.633-2.83a.57.57 0 0 0-.49-.283h-6.207L12.487.402a.57.57 0 0 0-.49-.284H8.732a.56.56 0 0 0-.49.284L5.139 5.775h-2.94a.56.56 0 0 0-.49.284L.077 8.887a.56.56 0 0 0 0 .567L3.18 14.83l-1.47 2.545a.56.56 0 0 0 0 .566l1.634 2.83a.57.57 0 0 0 .49.283h6.205l1.47 2.545a.57.57 0 0 0 .49.284h3.266a.57.57 0 0 0 .49-.284l3.104-5.375h2.94a.57.57 0 0 0 .49-.283l1.634-2.828a.55.55 0 0 0-.004-.568M8.733.686l1.634 2.828-1.634 2.828H21.8L20.164 9.17H7.425L5.63 6.06Zm1.306 19.801-6.205-.002 1.634-2.83h3.265L2.201 6.344h3.267q3.182 5.517 6.367 11.032zm10.124-5.66L18.53 12l-6.532 11.315-1.634-2.83c2.129-3.673 4.25-7.351 6.373-11.028h3.592l3.102 5.374z";
    pub const EDGE: &str = "M21.86 17.86q.14 0 .25.12.1.13.1.25t-.11.33l-.32.46-.43.53-.44.5q-.21.25-.38.42l-.22.23q-.58.53-1.34 1.04-.76.51-1.6.91-.86.4-1.74.64t-1.67.24q-.9 0-1.69-.28-.8-.28-1.48-.78-.68-.5-1.22-1.17-.53-.66-.92-1.44-.38-.77-.58-1.6-.2-.83-.2-1.67 0-1 .32-1.96.33-.97.87-1.8.14.95.55 1.77.41.82 1.02 1.5.6.68 1.38 1.21.78.54 1.64.9.86.36 1.77.56.92.2 1.8.2 1.12 0 2.18-.24 1.06-.23 2.06-.72l.2-.1.2-.05zm-15.5-1.27q0 1.1.27 2.15.27 1.06.78 2.03.51.96 1.24 1.77.74.82 1.66 1.4-1.47-.2-2.8-.74-1.33-.55-2.48-1.37-1.15-.83-2.08-1.9-.92-1.07-1.58-2.33T.36 14.94Q0 13.54 0 12.06q0-.81.32-1.49.31-.68.83-1.23.53-.55 1.2-.96.66-.4 1.35-.66.74-.27 1.5-.39.78-.12 1.55-.12.7 0 1.42.1.72.12 1.4.35.68.23 1.32.57.63.35 1.16.83-.35 0-.7.07-.33.07-.65.23v-.02q-.63.28-1.2.74-.57.46-1.05 1.04-.48.58-.87 1.26-.38.67-.65 1.39-.27.71-.42 1.44-.15.72-.15 1.38zM11.96.06q1.7 0 3.33.39 1.63.38 3.07 1.15 1.43.77 2.62 1.93 1.18 1.16 1.98 2.7.49.94.76 1.96.28 1 .28 2.08 0 .89-.23 1.7-.24.8-.69 1.48-.45.68-1.1 1.22-.64.53-1.45.88-.54.24-1.11.36-.58.13-1.16.13-.42 0-.97-.03-.54-.03-1.1-.12-.55-.1-1.05-.28-.5-.19-.84-.5-.12-.09-.23-.24-.1-.16-.1-.33 0-.15.16-.35.16-.2.35-.5.2-.28.36-.68.16-.4.16-.95 0-1.06-.4-1.96-.4-.91-1.06-1.64-.66-.74-1.52-1.28-.86-.55-1.79-.89-.84-.3-1.72-.44-.87-.14-1.76-.14-1.55 0-3.06.45T.94 7.55q.71-1.74 1.81-3.13 1.1-1.38 2.52-2.35Q6.68 1.1 8.37.58q1.7-.52 3.58-.52Z";
    pub const APPLE: &str = "M12.152 6.896c-.948 0-2.415-1.078-3.96-1.04-2.04.027-3.91 1.183-4.961 3.014-2.117 3.675-.546 9.103 1.519 12.09 1.013 1.454 2.208 3.09 3.792 3.039 1.52-.065 2.09-.987 3.935-.987 1.831 0 2.35.987 3.96.948 1.637-.026 2.676-1.48 3.676-2.948 1.156-1.688 1.636-3.325 1.662-3.415-.039-.013-3.182-1.221-3.22-4.857-.026-3.04 2.48-4.494 2.597-4.559-1.429-2.09-3.623-2.324-4.39-2.376-2-.156-3.675 1.09-4.61 1.09zM15.53 3.83c.843-1.012 1.4-2.427 1.245-3.83-1.207.052-2.662.805-3.532 1.818-.78.896-1.454 2.338-1.273 3.714 1.338.104 2.715-.688 3.559-1.701";
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum BrandContent {
    Bitmap(RasterMarkId),
    SvgPath(&'static str),
    Symbol(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BrandMark {
    pub id: &'static str,
    pub tint_hex: u32,
    pub symbol: &'static str,
    pub path: Option<&'static str>,
    pub image: Option<RasterMarkId>,
}

impl BrandMark {
    pub const CANONICAL_PLATFORM_IDS: [&'static str; 9] = [
        "cindy",
        "claude-code",
        "deepseek-harness",
        "codex",
        "grok-build",
        "zcode",
        "antigravity",
        "grok-bot",
        "herdr",
    ];

    pub const CANONICAL_PROVIDER_IDS: [&'static str; 9] = [
        "openai",
        "minimax",
        "gemini",
        "grok",
        "qwen",
        "doubao",
        "deepseek",
        "edgeTTS",
        "system",
    ];

    pub const fn platform(source: &str) -> Self {
        match source.as_bytes() {
            b"cindy" => Self {
                id: "cindy",
                tint_hex: 0xF70121,
                symbol: "sparkles",
                path: None,
                image: Some(RasterMarkId::CindyMark),
            },
            b"claude-code" => Self {
                id: "claude-code",
                tint_hex: 0x6E5544,
                symbol: "asterisk",
                path: None,
                image: None,
            },
            b"deepseek-harness" => Self {
                id: "deepseek-harness",
                tint_hex: 0x3B5384,
                symbol: "terminal",
                path: Some(paths::DEEPSEEK),
                image: None,
            },
            b"codex" => Self {
                id: "codex",
                tint_hex: 0x23211E,
                symbol: "terminal",
                path: Some(paths::OPENAI),
                image: None,
            },
            b"grok-build" => Self {
                id: "grok-build",
                tint_hex: 0x23211E,
                symbol: "terminal",
                path: Some(paths::GROK),
                image: None,
            },
            b"zcode" => Self {
                id: "zcode",
                tint_hex: 0x33302C,
                symbol: "terminal",
                path: Some(paths::ZCODE),
                image: None,
            },
            b"antigravity" => Self {
                id: "antigravity",
                tint_hex: 0x3B5B7C,
                symbol: "sparkles",
                path: None,
                image: None,
            },
            b"grok-bot" => Self {
                id: "grok-bot",
                tint_hex: 0x397B84,
                symbol: "bubble.left.and.bubble.right",
                path: Some(paths::GROK_BOT),
                image: None,
            },
            b"herdr" => Self {
                id: "herdr",
                tint_hex: 0x2E7D6B,
                symbol: "rectangle.split.3x1",
                path: None,
                image: None,
            },
            _ => Self {
                id: "unknown-platform",
                tint_hex: 0x6E6A63,
                symbol: "app.dashed",
                path: None,
                image: None,
            },
        }
    }

    pub const fn provider(id: &str) -> Self {
        match id.as_bytes() {
            b"grok" => Self {
                id: "grok",
                tint_hex: 0x23211E,
                symbol: "waveform",
                path: Some(paths::GROK),
                image: None,
            },
            b"gemini" => Self {
                id: "gemini",
                tint_hex: 0x6E5B8A,
                symbol: "waveform",
                path: Some(paths::GEMINI),
                image: None,
            },
            b"openai" => Self {
                id: "openai",
                tint_hex: 0x1E7A65,
                symbol: "waveform",
                path: Some(paths::OPENAI),
                image: None,
            },
            b"qwen" => Self {
                id: "qwen",
                tint_hex: 0x524DA3,
                symbol: "waveform",
                path: Some(paths::QWEN),
                image: None,
            },
            b"doubao" => Self {
                id: "doubao",
                tint_hex: 0x3D6E85,
                symbol: "waveform",
                path: Some(paths::BYTEDANCE),
                image: None,
            },
            b"minimax" => Self {
                id: "minimax",
                tint_hex: 0xA83E53,
                symbol: "waveform",
                path: Some(paths::MINIMAX),
                image: None,
            },
            b"deepseek" => Self {
                id: "deepseek",
                tint_hex: 0x3B5384,
                symbol: "waveform",
                path: Some(paths::DEEPSEEK),
                image: None,
            },
            b"edgeTTS" | b"edge-tts" => Self {
                id: "edgeTTS",
                tint_hex: 0x2E7D6B,
                symbol: "waveform",
                path: Some(paths::EDGE),
                image: None,
            },
            b"system" | b"mimo" => Self {
                id: "system",
                tint_hex: 0x6E6A63,
                symbol: "apple.logo",
                path: Some(paths::APPLE),
                image: None,
            },
            _ => Self {
                id: "system",
                tint_hex: 0x6E6A63,
                symbol: "apple.logo",
                path: Some(paths::APPLE),
                image: None,
            },
        }
    }

    pub const fn for_voice_provider(provider: VoiceProvider) -> Self {
        match provider {
            VoiceProvider::Grok => Self::provider("grok"),
            VoiceProvider::Qwen => Self::provider("qwen"),
            VoiceProvider::Openai => Self::provider("openai"),
            VoiceProvider::Doubao => Self::provider("doubao"),
            VoiceProvider::Minimax => Self::provider("minimax"),
            VoiceProvider::Gemini => Self::provider("gemini"),
            VoiceProvider::Mimo => Self::provider("system"),
            VoiceProvider::Deepseek => Self::provider("deepseek"),
            VoiceProvider::EdgeTTS => Self::provider("edgeTTS"),
        }
    }

    #[inline]
    pub fn tint_color(self) -> Hsla {
        rgb(self.tint_hex).into()
    }

    pub const fn content(self) -> BrandContent {
        if let Some(raster) = self.image {
            BrandContent::Bitmap(raster)
        } else if let Some(path) = self.path {
            BrandContent::SvgPath(path)
        } else {
            BrandContent::Symbol(self.symbol)
        }
    }

    pub fn svg_document(self) -> String {
        if let Some(d) = self.path {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{d}" fill="currentColor"/></svg>"#
            )
        } else {
            symbol_svg_document(self.symbol)
        }
    }
}

fn symbol_svg_document(symbol: &str) -> String {
    match symbol {
        "asterisk" => r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9"/></svg>"#.to_string(),
        "sparkles" => r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="currentColor"><path d="M12 2c.4 4.2 2.8 6.6 7 7-4.2.4-6.6 2.8-7 7-.4-4.2-2.8-6.6-7-7 4.2-.4 6.6-2.8 7-7zm6.5 11.5c.2 2 1.3 3.1 3.3 3.3-2 .2-3.1 1.3-3.3 3.3-.2-2-1.3-3.1-3.3-3.3 2-.2 3.1-1.3 3.3-3.3z"/></svg>"#.to_string(),
        "rectangle.split.3x1" => r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linejoin="round"><rect x="3" y="4.5" width="18" height="15" rx="2.5"/><path d="M9 4.5v15M15 4.5v15"/></svg>"#.to_string(),
        _ => r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><rect x="4" y="4" width="16" height="16" rx="4"/></svg>"#.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoElement)]
pub struct BrandTile {
    pub mark: BrandMark,
    pub size: TileSize,
}

impl BrandTile {
    pub const fn new(mark: BrandMark, size: TileSize) -> Self {
        Self { mark, size }
    }

    pub const fn sidebar(mark: BrandMark) -> Self {
        Self::new(mark, TileSize::Sidebar28)
    }

    pub const fn inline(mark: BrandMark) -> Self {
        Self::new(mark, TileSize::Inline20)
    }

    pub const fn platform(source: &str, size: TileSize) -> Self {
        Self::new(BrandMark::platform(source), size)
    }

    pub const fn provider(id: &str, size: TileSize) -> Self {
        Self::new(BrandMark::provider(id), size)
    }

    #[inline]
    pub const fn side_pt(self) -> f32 {
        self.size.side_pt()
    }

    #[inline]
    pub const fn corner_radius_pt(self) -> f32 {
        self.size.corner_radius_pt()
    }

    #[inline]
    pub const fn mark_side_pt(self) -> f32 {
        self.size.mark_side_pt()
    }
}

impl RenderOnce for BrandTile {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let side = self.size.side();
        let radius = self.size.corner_radius();
        let mark_side = self.size.mark_side();
        let retina_2x = window.scale_factor() >= 1.5;

        let container = div()
            .flex()
            .items_center()
            .justify_center()
            .flex_shrink_0()
            .size(side)
            .rounded(radius)
            .overflow_hidden()
            .bg(self.mark.tint_color());

        match self.mark.content() {
            BrandContent::Bitmap(raster_id) => {
                let image = raster_id.image(self.size, retina_2x);
                container.child(
                    img(image)
                        .size(side)
                        .rounded(radius)
                        .object_fit(ObjectFit::Cover),
                )
            }
            BrandContent::SvgPath(_) => {
                let svg_xml = self.mark.svg_document();
                container.child(
                    KitIcon::default()
                        .data(svg_xml.as_bytes())
                        .size(mark_side)
                        .text_color(white()),
                )
            }
            BrandContent::Symbol(_) => {
                let svg_xml = self.mark.svg_document();
                let icon_size = match self.size {
                    TileSize::Sidebar28 => Font::TILE_SYMBOL.size(),
                    TileSize::Inline20 => mark_side,
                };
                container.child(
                    KitIcon::default()
                        .data(svg_xml.as_bytes())
                        .size(icon_size)
                        .text_color(white()),
                )
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MenuBarState {
    #[default]
    Quiet,
    Speaking,
    Pending,
    Paused,
    DoNotDisturb,
}

pub type SuzuState = MenuBarState;

impl MenuBarState {
    pub const ALL: [Self; 5] = [
        Self::Quiet,
        Self::Speaking,
        Self::Pending,
        Self::Paused,
        Self::DoNotDisturb,
    ];

    pub const fn resolve(
        is_quiet: bool,
        is_speaking: bool,
        has_pending: bool,
        is_paused: bool,
    ) -> Self {
        if is_quiet {
            Self::DoNotDisturb
        } else if is_speaking {
            Self::Speaking
        } else if is_paused && has_pending {
            Self::Paused
        } else if has_pending {
            Self::Pending
        } else {
            Self::Quiet
        }
    }

    pub const fn accessibility_text(self) -> &'static str {
        match self {
            Self::Quiet => "安静",
            Self::Speaking => "正在朗读",
            Self::Pending => "等待播放",
            Self::Paused => "已暂停",
            Self::DoNotDisturb => "勿扰",
        }
    }

    pub fn accessibility_value(self, pending_count: usize) -> String {
        if pending_count > 0 {
            format!("{}，{} 条待播放回报", self.accessibility_text(), pending_count)
        } else {
            self.accessibility_text().to_string()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuzuRippleArc {
    pub chord_x: f32,
    pub half_chord: f32,
    pub radius: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SuzuCrescent {
    pub outer_center: (f32, f32),
    pub outer_radius: f32,
    pub cutout_center: (f32, f32),
    pub cutout_radius: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SuzuGeometry {
    pub state: MenuBarState,
    pub view_box_side: f32,
    pub beads: [(f32, f32, f32); 3],
    pub bell_center: (f32, f32),
    pub bell_radius: f32,
    pub stroke_width: f32,
    pub bell_filled: bool,
    pub has_slit: bool,
    pub slit_erased: bool,
    pub slit_segment: ((f32, f32), (f32, f32)),
    pub swing_degrees: f32,
    pub swing_pivot: (f32, f32),
    pub ripples: Vec<SuzuRippleArc>,
    pub pending_dot: Option<(f32, f32, f32)>,
    pub pause_bars: Option<[((f32, f32), (f32, f32)); 2]>,
    pub dnd_crescent: Option<SuzuCrescent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, IntoElement)]
pub struct SuzuGlyph {
    pub state: MenuBarState,
}

impl SuzuGlyph {
    pub const SIDE_PT: f32 = Size::MENU_GLYPH;
    pub const LINE_WIDTH: f32 = 1.3;
    pub const BELL_CENTER: (f32, f32) = (9.0, 11.3);
    pub const BELL_RADIUS: f32 = 5.2;
    pub const BEAD_YS: [f32; 3] = [1.1, 2.9, 4.7];
    pub const BEAD_RADIUS: f32 = 0.85;
    pub const SLIT_START: (f32, f32) = (7.0, 14.0);
    pub const SLIT_END: (f32, f32) = (11.0, 14.0);
    pub const SPEAKING_SWING_DEGREES: f32 = -8.0;
    pub const SPEAKING_SWING_PIVOT: (f32, f32) = (9.0, 1.1);

    pub const fn new(state: MenuBarState) -> Self {
        Self { state }
    }

    pub fn geometry(state: MenuBarState) -> SuzuGeometry {
        let beads = [
            (9.0, Self::BEAD_YS[0], Self::BEAD_RADIUS),
            (9.0, Self::BEAD_YS[1], Self::BEAD_RADIUS),
            (9.0, Self::BEAD_YS[2], Self::BEAD_RADIUS),
        ];

        match state {
            MenuBarState::Quiet => SuzuGeometry {
                state,
                view_box_side: Self::SIDE_PT,
                beads,
                bell_center: Self::BELL_CENTER,
                bell_radius: Self::BELL_RADIUS,
                stroke_width: Self::LINE_WIDTH,
                bell_filled: false,
                has_slit: true,
                slit_erased: false,
                slit_segment: (Self::SLIT_START, Self::SLIT_END),
                swing_degrees: 0.0,
                swing_pivot: Self::SPEAKING_SWING_PIVOT,
                ripples: Vec::new(),
                pending_dot: None,
                pause_bars: None,
                dnd_crescent: None,
            },
            MenuBarState::Speaking => SuzuGeometry {
                state,
                view_box_side: Self::SIDE_PT,
                beads,
                bell_center: Self::BELL_CENTER,
                bell_radius: Self::BELL_RADIUS,
                stroke_width: Self::LINE_WIDTH,
                bell_filled: false,
                has_slit: true,
                slit_erased: false,
                slit_segment: (Self::SLIT_START, Self::SLIT_END),
                swing_degrees: Self::SPEAKING_SWING_DEGREES,
                swing_pivot: Self::SPEAKING_SWING_PIVOT,
                ripples: vec![
                    SuzuRippleArc {
                        chord_x: 2.9,
                        half_chord: 1.8,
                        radius: 2.6,
                    },
                    SuzuRippleArc {
                        chord_x: 1.3,
                        half_chord: 3.0,
                        radius: 4.6,
                    },
                ],
                pending_dot: None,
                pause_bars: None,
                dnd_crescent: None,
            },
            MenuBarState::Pending => SuzuGeometry {
                state,
                view_box_side: Self::SIDE_PT,
                beads,
                bell_center: Self::BELL_CENTER,
                bell_radius: Self::BELL_RADIUS,
                stroke_width: Self::LINE_WIDTH,
                bell_filled: false,
                has_slit: true,
                slit_erased: false,
                slit_segment: (Self::SLIT_START, Self::SLIT_END),
                swing_degrees: 0.0,
                swing_pivot: (9.0, 1.1),
                ripples: Vec::new(),
                pending_dot: Some((15.3, 3.0, 2.1)),
                pause_bars: None,
                dnd_crescent: None,
            },
            MenuBarState::Paused => SuzuGeometry {
                state,
                view_box_side: Self::SIDE_PT,
                beads,
                bell_center: Self::BELL_CENTER,
                bell_radius: Self::BELL_RADIUS,
                stroke_width: Self::LINE_WIDTH,
                bell_filled: false,
                has_slit: false,
                slit_erased: false,
                slit_segment: (Self::SLIT_START, Self::SLIT_END),
                swing_degrees: 0.0,
                swing_pivot: (9.0, 1.1),
                ripples: Vec::new(),
                pending_dot: None,
                pause_bars: Some([((7.7, 11.4), (7.7, 14.8)), ((10.3, 11.4), (10.3, 14.8))]),
                dnd_crescent: None,
            },
            MenuBarState::DoNotDisturb => SuzuGeometry {
                state,
                view_box_side: Self::SIDE_PT,
                beads,
                bell_center: Self::BELL_CENTER,
                bell_radius: Self::BELL_RADIUS + Self::LINE_WIDTH * 0.5,
                stroke_width: Self::LINE_WIDTH,
                bell_filled: true,
                has_slit: true,
                slit_erased: true,
                slit_segment: (Self::SLIT_START, Self::SLIT_END),
                swing_degrees: 0.0,
                swing_pivot: (9.0, 1.1),
                ripples: Vec::new(),
                pending_dot: None,
                pause_bars: None,
                dnd_crescent: Some(SuzuCrescent {
                    outer_center: (15.0, 3.2),
                    outer_radius: 2.6,
                    cutout_center: (16.4, 2.2),
                    cutout_radius: 2.1,
                }),
            },
        }
    }

    pub fn svg_document(state: MenuBarState) -> String {
        let beads = r#"<circle cx="9" cy="1.1" r="0.85" fill="currentColor"/><circle cx="9" cy="2.9" r="0.85" fill="currentColor"/><circle cx="9" cy="4.7" r="0.85" fill="currentColor"/>"#;
        let bell_stroke = r#"<circle cx="9" cy="11.3" r="5.2" fill="none" stroke="currentColor" stroke-width="1.3"/>"#;
        let slit_stroke = r#"<line x1="7" y1="14" x2="11" y2="14" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/>"#;

        match state {
            MenuBarState::Quiet => format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18">{beads}{bell_stroke}{slit_stroke}</svg>"#
            ),
            MenuBarState::Speaking => {
                let r1 = ripple_svg_path(2.9, 1.8, 2.6, 11.3);
                let r2 = ripple_svg_path(1.3, 3.0, 4.6, 11.3);
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18"><g transform="rotate(-8 9 1.1)">{beads}{bell_stroke}{slit_stroke}</g><path d="{r1}" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><path d="{r2}" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>"#
                )
            }
            MenuBarState::Pending => format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18">{beads}{bell_stroke}{slit_stroke}<circle cx="15.3" cy="3" r="2.1" fill="currentColor"/></svg>"#
            ),
            MenuBarState::Paused => format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18">{beads}{bell_stroke}<line x1="7.7" y1="11.4" x2="7.7" y2="14.8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/><line x1="10.3" y1="11.4" x2="10.3" y2="14.8" stroke="currentColor" stroke-width="1.3" stroke-linecap="round"/></svg>"#
            ),
            MenuBarState::DoNotDisturb => {
                let bell_dnd = dnd_bell_with_erased_slit_svg_path();
                let crescent = dnd_crescent_svg_path();
                format!(
                    r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18">{beads}<path fill="currentColor" fill-rule="evenodd" d="{bell_dnd}"/><path fill="currentColor" d="{crescent}"/></svg>"#
                )
            }
        }
    }

    #[inline]
    pub fn to_svg(state: MenuBarState) -> String {
        Self::svg_document(state)
    }

    pub fn rasterize_rgba(state: MenuBarState, scale: u32) -> (Vec<u8>, u32, u32) {
        let scale = scale.max(1);
        let side_px = (Self::SIDE_PT as u32) * scale;
        let mut rgba = vec![0u8; (side_px * side_px * 4) as usize];
        let s = scale as f32;

        for py in 0..side_px {
            for px_idx in 0..side_px {
                let x = (px_idx as f32 + 0.5) / s;
                let y = (py as f32 + 0.5) / s;
                let alpha = sdf_coverage(state, x, y, s);
                if alpha > 0.0 {
                    let a_byte = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                    let offset = ((py * side_px + px_idx) * 4) as usize;
                    rgba[offset + 3] = a_byte;
                }
            }
        }
        (rgba, side_px, side_px)
    }

    #[inline]
    pub fn render_rgba(state: MenuBarState, scale: u32) -> (Vec<u8>, u32, u32) {
        Self::rasterize_rgba(state, scale)
    }

    pub fn to_tray_icon(state: MenuBarState, scale: u32) -> gpui_tray::Result<gpui_tray::Icon> {
        let scale = scale.max(1);
        let (rgba, width, height) = Self::rasterize_rgba(state, scale);
        let builder = gpui_tray::Icon::from_rgba(rgba, width, height);
        #[cfg(target_os = "macos")]
        let builder = builder.scale_factor(f64::from(scale)).template(true);
        builder.build()
    }

    pub fn tray_icon(state: MenuBarState) -> gpui_tray::Result<gpui_tray::Icon> {
        Self::to_tray_icon(state, 2)
    }
}

impl RenderOnce for SuzuGlyph {
    fn render(self, _window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let svg_xml = Self::svg_document(self.state);
        KitIcon::default()
            .data(svg_xml.as_bytes())
            .size(px(Self::SIDE_PT))
    }
}

fn ripple_svg_path(chord_x: f32, half_chord: f32, radius: f32, center_y: f32) -> String {
    let y0 = center_y - half_chord;
    let y1 = center_y + half_chord;
    format!(
        "M {chord_x:.2} {y0:.2} A {radius:.2} {radius:.2} 0 0 0 {chord_x:.2} {y1:.2}"
    )
}

fn dnd_bell_with_erased_slit_svg_path() -> String {
    let r = SuzuGlyph::BELL_RADIUS + SuzuGlyph::LINE_WIDTH * 0.5;
    let (cx, cy) = SuzuGlyph::BELL_CENTER;
    let top_y = cy - r;
    let bot_y = cy + r;
    let hr = SuzuGlyph::LINE_WIDTH * 0.5;
    let sy0 = SuzuGlyph::SLIT_START.1 - hr;
    let sy1 = SuzuGlyph::SLIT_START.1 + hr;
    format!(
        "M {cx:.2} {top_y:.2} A {r:.2} {r:.2} 0 1 0 {cx:.2} {bot_y:.2} A {r:.2} {r:.2} 0 1 0 {cx:.2} {top_y:.2} Z M 7.00 {sy0:.2} L 11.00 {sy0:.2} A {hr:.2} {hr:.2} 0 0 1 11.00 {sy1:.2} L 7.00 {sy1:.2} A {hr:.2} {hr:.2} 0 0 1 7.00 {sy0:.2} Z"
    )
}

fn dnd_crescent_svg_path() -> &'static str {
    "M 14.37 0.68 A 2.60 2.60 0 1 0 17.57 3.59 A 2.10 2.10 0 0 1 14.37 0.68 Z"
}

fn sdf_coverage(state: MenuBarState, x: f32, y: f32, scale: f32) -> f32 {
    let half_stroke = SuzuGlyph::LINE_WIDTH * 0.5;
    match state {
        MenuBarState::Quiet => {
            let d = sdf_bell(x, y, true, half_stroke);
            sdf_to_coverage(d, scale)
        }
        MenuBarState::Speaking => {
            let (pivot_x, pivot_y) = SuzuGlyph::SPEAKING_SWING_PIVOT;
            let inverse_swing_rad = (-SuzuGlyph::SPEAKING_SWING_DEGREES).to_radians();
            let (bx, by) = rotate_point(x, y, pivot_x, pivot_y, inverse_swing_rad);
            let d_bell = sdf_bell(bx, by, true, half_stroke);
            let d_r1 = sdf_ripple(x, y, 2.9, 1.8, 2.6, 11.3, half_stroke);
            let d_r2 = sdf_ripple(x, y, 1.3, 3.0, 4.6, 11.3, half_stroke);
            sdf_to_coverage(d_bell.min(d_r1).min(d_r2), scale)
        }
        MenuBarState::Pending => {
            let d_bell = sdf_bell(x, y, true, half_stroke);
            let d_dot = sdf_circle_fill(x, y, 15.3, 3.0, 2.1);
            sdf_to_coverage(d_bell.min(d_dot), scale)
        }
        MenuBarState::Paused => {
            let d_bell = sdf_bell(x, y, false, half_stroke);
            let d_b1 = sdf_segment(x, y, 7.7, 11.4, 7.7, 14.8, half_stroke);
            let d_b2 = sdf_segment(x, y, 10.3, 11.4, 10.3, 14.8, half_stroke);
            sdf_to_coverage(d_bell.min(d_b1).min(d_b2), scale)
        }
        MenuBarState::DoNotDisturb => {
            let d_beads = sdf_beads(x, y);
            let d_solid_bell = sdf_circle_fill(
                x,
                y,
                SuzuGlyph::BELL_CENTER.0,
                SuzuGlyph::BELL_CENTER.1,
                SuzuGlyph::BELL_RADIUS + half_stroke,
            );
            let d_slit = sdf_segment(x, y, 7.0, 14.0, 11.0, 14.0, half_stroke);
            let cov_bell = (sdf_to_coverage(d_solid_bell, scale)
                * (1.0 - sdf_to_coverage(d_slit, scale)))
            .max(sdf_to_coverage(d_beads, scale));

            let d_moon_outer = sdf_circle_fill(x, y, 15.0, 3.2, 2.6);
            let d_moon_cut = sdf_circle_fill(x, y, 16.4, 2.2, 2.1);
            let cov_moon =
                sdf_to_coverage(d_moon_outer, scale) * (1.0 - sdf_to_coverage(d_moon_cut, scale));

            cov_bell.max(cov_moon)
        }
    }
}

fn sdf_bell(x: f32, y: f32, with_slit: bool, half_stroke: f32) -> f32 {
    let d_beads = sdf_beads(x, y);
    let d_ring = sdf_circle_stroke(
        x,
        y,
        SuzuGlyph::BELL_CENTER.0,
        SuzuGlyph::BELL_CENTER.1,
        SuzuGlyph::BELL_RADIUS,
        half_stroke,
    );
    let d = d_beads.min(d_ring);
    if with_slit {
        d.min(sdf_segment(x, y, 7.0, 14.0, 11.0, 14.0, half_stroke))
    } else {
        d
    }
}

fn sdf_beads(x: f32, y: f32) -> f32 {
    let mut d = f32::INFINITY;
    for cy in SuzuGlyph::BEAD_YS {
        d = d.min(sdf_circle_fill(x, y, 9.0, cy, SuzuGlyph::BEAD_RADIUS));
    }
    d
}

#[inline]
fn sdf_circle_fill(x: f32, y: f32, cx: f32, cy: f32, r: f32) -> f32 {
    ((x - cx).hypot(y - cy)) - r
}

#[inline]
fn sdf_circle_stroke(x: f32, y: f32, cx: f32, cy: f32, r: f32, half_stroke: f32) -> f32 {
    (((x - cx).hypot(y - cy)) - r).abs() - half_stroke
}

fn sdf_segment(x: f32, y: f32, ax: f32, ay: f32, bx: f32, by: f32, half_stroke: f32) -> f32 {
    let pax = x - ax;
    let pay = y - ay;
    let bax = bx - ax;
    let bay = by - ay;
    let denom = (bax * bax + bay * bay).max(1e-6);
    let h = ((pax * bax + pay * bay) / denom).clamp(0.0, 1.0);
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    dx.hypot(dy) - half_stroke
}

fn sdf_ripple(
    x: f32,
    y: f32,
    chord_x: f32,
    half_chord: f32,
    radius: f32,
    center_y: f32,
    half_stroke: f32,
) -> f32 {
    let cx = chord_x + (radius * radius - half_chord * half_chord).max(0.0).sqrt();
    let cy = center_y;
    let spread = (half_chord / radius).clamp(-1.0, 1.0).asin();
    let dx = x - cx;
    let dy = y - cy;
    let angle_from_left = dy.atan2(-dx);
    if angle_from_left.abs() <= spread {
        (dx.hypot(dy) - radius).abs() - half_stroke
    } else {
        let top = (chord_x, cy - half_chord);
        let bot = (chord_x, cy + half_chord);
        let d_top = (x - top.0).hypot(y - top.1) - half_stroke;
        let d_bot = (x - bot.0).hypot(y - bot.1) - half_stroke;
        d_top.min(d_bot)
    }
}

#[inline]
fn rotate_point(x: f32, y: f32, px: f32, py: f32, rad: f32) -> (f32, f32) {
    let (s, c) = rad.sin_cos();
    let dx = x - px;
    let dy = y - py;
    (px + dx * c - dy * s, py + dx * s + dy * c)
}

#[inline]
fn sdf_to_coverage(d_pt: f32, scale: f32) -> f32 {
    let d_px = d_pt * scale;
    (0.5 - d_px).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sonori_contract::canonical_platforms;

    const PNG_SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

    fn alpha_at(rgba: &[u8], width: u32, pt_x: f32, pt_y: f32, scale: u32) -> u8 {
        let px = ((pt_x * scale as f32).floor() as u32).min(width - 1);
        let py = ((pt_y * scale as f32).floor() as u32).min(width - 1);
        rgba[((py * width + px) * 4 + 3) as usize]
    }

    #[test]
    fn all_nine_canonical_platforms_resolve_exact_brand_marks_and_cindy_png_assets() {
        let canonical = canonical_platforms();
        assert_eq!(canonical.len(), 9);
        for descriptor in &canonical {
            assert!(
                BrandMark::CANONICAL_PLATFORM_IDS.contains(&descriptor.id.as_str()),
                "missing platform id {}",
                descriptor.id
            );
            let mark = BrandMark::platform(&descriptor.id);
            assert_eq!(mark.id, descriptor.id);
        }

        let cindy = BrandMark::platform("cindy");
        assert_eq!(cindy.tint_hex, 0xF70121);
        assert_eq!(
            cindy.content(),
            BrandContent::Bitmap(RasterMarkId::CindyMark)
        );
        for (tile, retina) in [
            (TileSize::Inline20, false),
            (TileSize::Inline20, true),
            (TileSize::Sidebar28, false),
            (TileSize::Sidebar28, true),
        ] {
            let bytes = RasterMarkId::CindyMark.png_bytes(tile, retina);
            assert!(bytes.len() > 64);
            assert_eq!(&bytes[..8], PNG_SIGNATURE);
            let image_a = RasterMarkId::CindyMark.image(tile, retina);
            let image_b = RasterMarkId::CindyMark.image(tile, retina);
            assert!(Arc::ptr_eq(&image_a, &image_b));
        }

        assert_eq!(
            BrandMark::platform("claude-code"),
            BrandMark {
                id: "claude-code",
                tint_hex: 0x6E5544,
                symbol: "asterisk",
                path: None,
                image: None,
            }
        );
        assert_eq!(
            BrandMark::platform("deepseek-harness").content(),
            BrandContent::SvgPath(paths::DEEPSEEK)
        );
        assert_eq!(BrandMark::platform("deepseek-harness").tint_hex, 0x3B5384);
        assert_eq!(
            BrandMark::platform("codex").content(),
            BrandContent::SvgPath(paths::OPENAI)
        );
        assert_eq!(BrandMark::platform("codex").tint_hex, 0x23211E);
        assert_eq!(
            BrandMark::platform("grok-build").content(),
            BrandContent::SvgPath(paths::GROK)
        );
        assert_eq!(BrandMark::platform("grok-build").tint_hex, 0x23211E);
        assert_eq!(
            BrandMark::platform("zcode").content(),
            BrandContent::SvgPath(paths::ZCODE)
        );
        assert_eq!(BrandMark::platform("zcode").tint_hex, 0x33302C);
        assert_eq!(
            BrandMark::platform("antigravity").content(),
            BrandContent::Symbol("sparkles")
        );
        assert_eq!(BrandMark::platform("antigravity").tint_hex, 0x3B5B7C);
        assert_eq!(
            BrandMark::platform("grok-bot").content(),
            BrandContent::SvgPath(paths::GROK_BOT)
        );
        assert_eq!(BrandMark::platform("grok-bot").tint_hex, 0x397B84);
        assert_eq!(
            BrandMark::platform("herdr").content(),
            BrandContent::Symbol("rectangle.split.3x1")
        );
        assert_eq!(BrandMark::platform("herdr").tint_hex, 0x2E7D6B);
    }

    #[test]
    fn all_nine_voice_providers_and_tile_sizes_match_original_spec() {
        let expected = [
            ("openai", 0x1E7A65, paths::OPENAI),
            ("minimax", 0xA83E53, paths::MINIMAX),
            ("gemini", 0x6E5B8A, paths::GEMINI),
            ("grok", 0x23211E, paths::GROK),
            ("qwen", 0x524DA3, paths::QWEN),
            ("doubao", 0x3D6E85, paths::BYTEDANCE),
            ("deepseek", 0x3B5384, paths::DEEPSEEK),
            ("edgeTTS", 0x2E7D6B, paths::EDGE),
            ("system", 0x6E6A63, paths::APPLE),
        ];

        assert_eq!(expected.len(), BrandMark::CANONICAL_PROVIDER_IDS.len());
        for (id, hex, svg_path) in expected {
            let mark = BrandMark::provider(id);
            assert_eq!(mark.id, id);
            assert_eq!(mark.tint_hex, hex);
            assert_eq!(mark.content(), BrandContent::SvgPath(svg_path));
            assert!(mark.svg_document().contains(svg_path));
        }

        for variant in [
            VoiceProvider::Grok,
            VoiceProvider::Qwen,
            VoiceProvider::Openai,
            VoiceProvider::Doubao,
            VoiceProvider::Minimax,
            VoiceProvider::Gemini,
            VoiceProvider::Mimo,
            VoiceProvider::Deepseek,
            VoiceProvider::EdgeTTS,
        ] {
            let mark = BrandMark::for_voice_provider(variant);
            assert!(mark.path.is_some());
        }

        let sidebar_tile = BrandTile::sidebar(BrandMark::platform("codex"));
        assert_eq!(sidebar_tile.side_pt(), 28.0);
        assert_eq!(sidebar_tile.corner_radius_pt(), 7.0);
        assert!((sidebar_tile.mark_side_pt() - 17.36).abs() < 1e-4);

        let inline_tile = BrandTile::inline(BrandMark::provider("openai"));
        assert_eq!(inline_tile.side_pt(), 20.0);
        assert_eq!(inline_tile.corner_radius_pt(), 5.0);
        assert!((inline_tile.mark_side_pt() - 12.40).abs() < 1e-4);
    }

    #[test]
    fn menu_bar_state_precedence_matches_issue_236_and_quiet_override() {
        for is_speaking in [false, true] {
            for has_pending in [false, true] {
                for is_paused in [false, true] {
                    assert_eq!(
                        MenuBarState::resolve(true, is_speaking, has_pending, is_paused),
                        MenuBarState::DoNotDisturb
                    );
                }
            }
        }

        for has_pending in [false, true] {
            for is_paused in [false, true] {
                assert_eq!(
                    MenuBarState::resolve(false, true, has_pending, is_paused),
                    MenuBarState::Speaking
                );
            }
        }

        assert_eq!(
            MenuBarState::resolve(false, false, true, true),
            MenuBarState::Paused
        );
        assert_eq!(
            MenuBarState::resolve(false, false, false, true),
            MenuBarState::Quiet
        );
        assert_eq!(
            MenuBarState::resolve(false, false, true, false),
            MenuBarState::Pending
        );
        assert_eq!(
            MenuBarState::resolve(false, false, false, false),
            MenuBarState::Quiet
        );

        assert_eq!(MenuBarState::Quiet.accessibility_value(0), "安静");
        assert_eq!(
            MenuBarState::Pending.accessibility_value(3),
            "等待播放，3 条待播放回报"
        );
    }

    #[test]
    fn suzu_glyph_five_states_produce_distinct_geometry_svg_rgba_and_tray_icons() {
        let mut rendered_buffers = Vec::new();
        for state in MenuBarState::ALL {
            let geom = SuzuGlyph::geometry(state);
            assert_eq!(geom.view_box_side, 18.0);
            assert_eq!(
                geom.beads,
                [(9.0, 1.1, 0.85), (9.0, 2.9, 0.85), (9.0, 4.7, 0.85)]
            );
            assert_eq!(geom.bell_center, (9.0, 11.3));

            let svg = SuzuGlyph::svg_document(state);
            assert!(svg.starts_with(r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18">"#));

            let (rgba, w, h) = SuzuGlyph::rasterize_rgba(state, 2);
            assert_eq!((w, h), (36, 36));
            assert_eq!(rgba.len(), 36 * 36 * 4);
            assert!(
                !rendered_buffers.contains(&rgba),
                "duplicate RGBA rasterization for state {state:?}"
            );
            rendered_buffers.push(rgba);

            assert!(SuzuGlyph::tray_icon(state).is_ok());
        }

        let (quiet_rgba, w, _) = SuzuGlyph::rasterize_rgba(MenuBarState::Quiet, 2);
        let (speaking_rgba, _, _) = SuzuGlyph::rasterize_rgba(MenuBarState::Speaking, 2);
        let (pending_rgba, _, _) = SuzuGlyph::rasterize_rgba(MenuBarState::Pending, 2);
        let (paused_rgba, _, _) = SuzuGlyph::rasterize_rgba(MenuBarState::Paused, 2);
        let (dnd_rgba, _, _) = SuzuGlyph::rasterize_rgba(MenuBarState::DoNotDisturb, 2);

        assert!(alpha_at(&quiet_rgba, w, 9.0, 14.0, 2) > 200);
        assert_eq!(alpha_at(&dnd_rgba, w, 9.0, 14.0, 2), 0);
        assert_eq!(alpha_at(&paused_rgba, w, 9.0, 14.0, 2), 0);

        assert_eq!(alpha_at(&quiet_rgba, w, 9.0, 10.0, 2), 0);
        assert!(alpha_at(&dnd_rgba, w, 9.0, 10.0, 2) > 200);

        assert!(alpha_at(&paused_rgba, w, 7.7, 13.0, 2) > 200);
        assert!(alpha_at(&paused_rgba, w, 10.3, 13.0, 2) > 200);
        assert_eq!(alpha_at(&quiet_rgba, w, 7.7, 12.2, 2), 0);

        assert!(alpha_at(&pending_rgba, w, 15.3, 3.0, 2) > 200);
        assert_eq!(alpha_at(&quiet_rgba, w, 15.3, 3.0, 2), 0);

        assert!(alpha_at(&dnd_rgba, w, 14.0, 3.2, 2) > 200);
        assert_eq!(alpha_at(&dnd_rgba, w, 16.4, 2.2, 2), 0);

        assert!(alpha_at(&speaking_rgba, w, 2.2, 11.3, 2) > 180);
        assert_eq!(alpha_at(&quiet_rgba, w, 2.2, 11.3, 2), 0);
    }
}
