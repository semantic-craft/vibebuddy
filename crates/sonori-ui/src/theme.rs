use gpui_kit::component::theme::{Theme as KitTheme, ThemeMode as KitThemeMode};
use gpui_kit::{px, rgb, App, FontWeight, Hsla, Pixels, Rgba, Window, WindowAppearance};
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AppearanceMode {
    #[default]
    Aqua,
    DarkAqua,
}

impl AppearanceMode {
    #[inline]
    pub const fn is_dark(self) -> bool {
        matches!(self, Self::DarkAqua)
    }

    pub const fn from_window_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::DarkAqua,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Aqua,
        }
    }

    #[inline]
    pub const fn to_kit_theme_mode(self) -> KitThemeMode {
        match self {
            Self::Aqua => KitThemeMode::Light,
            Self::DarkAqua => KitThemeMode::Dark,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfacePalette {
    pub mode: AppearanceMode,
    pub canvas_hex: u32,
    pub card_hex: u32,
    pub caution_hex: u32,
    pub canvas: Hsla,
    pub card: Hsla,
    pub caution: Hsla,
}

impl SurfacePalette {
    #[inline]
    pub fn canvas_rgba(&self) -> Rgba {
        rgb(self.canvas_hex)
    }

    #[inline]
    pub fn card_rgba(&self) -> Rgba {
        rgb(self.card_hex)
    }

    #[inline]
    pub fn caution_rgba(&self) -> Rgba {
        rgb(self.caution_hex)
    }
}

pub struct Surface;

impl Surface {
    pub const CANVAS_DARK_HEX: u32 = 0x1C1B19;
    pub const CANVAS_LIGHT_HEX: u32 = 0xFAF8F5;

    pub const CARD_DARK_HEX: u32 = 0x262421;
    pub const CARD_LIGHT_HEX: u32 = 0xF3F0EA;

    pub const CAUTION_DARK_HEX: u32 = 0xC9A86A;
    pub const CAUTION_LIGHT_HEX: u32 = 0x8C6D3F;

    #[inline]
    pub fn canvas_hex(mode: AppearanceMode) -> u32 {
        if mode.is_dark() {
            Self::CANVAS_DARK_HEX
        } else {
            Self::CANVAS_LIGHT_HEX
        }
    }

    #[inline]
    pub fn card_hex(mode: AppearanceMode) -> u32 {
        if mode.is_dark() {
            Self::CARD_DARK_HEX
        } else {
            Self::CARD_LIGHT_HEX
        }
    }

    #[inline]
    pub fn caution_hex(mode: AppearanceMode) -> u32 {
        if mode.is_dark() {
            Self::CAUTION_DARK_HEX
        } else {
            Self::CAUTION_LIGHT_HEX
        }
    }

    #[inline]
    pub fn canvas(mode: AppearanceMode) -> Hsla {
        rgb(Self::canvas_hex(mode)).into()
    }

    #[inline]
    pub fn card(mode: AppearanceMode) -> Hsla {
        rgb(Self::card_hex(mode)).into()
    }

    #[inline]
    pub fn caution(mode: AppearanceMode) -> Hsla {
        rgb(Self::caution_hex(mode)).into()
    }

    pub fn for_mode(mode: AppearanceMode) -> SurfacePalette {
        let canvas_hex = Self::canvas_hex(mode);
        let card_hex = Self::card_hex(mode);
        let caution_hex = Self::caution_hex(mode);
        SurfacePalette {
            mode,
            canvas_hex,
            card_hex,
            caution_hex,
            canvas: rgb(canvas_hex).into(),
            card: rgb(card_hex).into(),
            caution: rgb(caution_hex).into(),
        }
    }
}

pub struct Opacity;

impl Opacity {
    pub const HOVER: f32 = 0.08;
    pub const PRESSED: f32 = 0.14;
    pub const SELECTED: f32 = 0.15;
    pub const DISABLED: f32 = 0.40;
    pub const MUTED_ROW: f32 = 0.60;
    pub const BORDER: f32 = 0.12;
    pub const CONTRAST_BORDER: f32 = 0.50;
    pub const VISIBLE: f32 = 1.0;
    pub const HIDDEN: f32 = 0.0;
}

pub struct Space;

impl Space {
    pub const NONE: f32 = 0.0;
    pub const XXS: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 20.0;
    pub const XXL: f32 = 24.0;

    #[inline]
    pub const fn none() -> Pixels {
        px(Self::NONE)
    }

    #[inline]
    pub const fn xxs() -> Pixels {
        px(Self::XXS)
    }

    #[inline]
    pub const fn xs() -> Pixels {
        px(Self::XS)
    }

    #[inline]
    pub const fn sm() -> Pixels {
        px(Self::SM)
    }

    #[inline]
    pub const fn md() -> Pixels {
        px(Self::MD)
    }

    #[inline]
    pub const fn lg() -> Pixels {
        px(Self::LG)
    }

    #[inline]
    pub const fn xl() -> Pixels {
        px(Self::XL)
    }

    #[inline]
    pub const fn xxl() -> Pixels {
        px(Self::XXL)
    }
}

pub struct Radius;

impl Radius {
    pub const SM: f32 = 4.0;
    pub const BASE: f32 = 6.0;
    pub const LG: f32 = 8.0;
    pub const XL: f32 = 12.0;
    pub const TILE_RATIO: f32 = 0.25;

    #[inline]
    pub const fn sm() -> Pixels {
        px(Self::SM)
    }

    #[inline]
    pub const fn base() -> Pixels {
        px(Self::BASE)
    }

    #[inline]
    pub const fn lg() -> Pixels {
        px(Self::LG)
    }

    #[inline]
    pub const fn xl() -> Pixels {
        px(Self::XL)
    }

    #[inline]
    pub const fn for_tile_pt(side_pt: f32) -> f32 {
        side_pt * Self::TILE_RATIO
    }

    #[inline]
    pub const fn for_tile(side_pt: f32) -> Pixels {
        px(Self::for_tile_pt(side_pt))
    }
}

pub struct Size;

impl Size {
    pub const MENU_GLYPH: f32 = 18.0;
    pub const MENU_STATUS_GAP: f32 = 3.0;
    pub const MENU_COUNT: f32 = 12.0;
    pub const MENU_WIDTH: f32 = 300.0;
    pub const MENU_PADDING: f32 = Space::MD;

    pub const LINEUP_WIDTH: f32 = 1180.0;
    pub const LINEUP_HEIGHT: f32 = 740.0;
    pub const LINEUP_SIDEBAR_MIN: f32 = 260.0;
    pub const LINEUP_SIDEBAR_IDEAL: f32 = 280.0;
    pub const LINEUP_SIDEBAR_MAX: f32 = 300.0;
    pub const SIDEBAR_ROW: f32 = 52.0;
    pub const LINEUP_CONTENT_MIN: f32 = 360.0;
    pub const LINEUP_FILTER_WIDTH: f32 = 200.0;
    pub const TOOLBAR_SEARCH_WIDTH: f32 = 220.0;
    pub const LINEUP_TIME_COLUMN: f32 = 64.0;
    pub const INSPECTOR_MIN: f32 = 320.0;
    pub const INSPECTOR_IDEAL: f32 = 380.0;
    pub const INSPECTOR_MAX: f32 = 440.0;

    pub const SETTINGS_WIDTH: f32 = 820.0;
    pub const SETTINGS_HEIGHT: f32 = 620.0;
    pub const SIDEBAR: f32 = 170.0;
    pub const READING_WIDTH: f32 = 860.0;

    pub const ONBOARDING_WIDTH: f32 = 720.0;
    pub const ONBOARDING_HEIGHT: f32 = 620.0;
    pub const ONBOARDING_SOURCE_LABEL: f32 = 156.0;
    pub const FALLBACK_CONNECTION_HEIGHT: f32 = 520.0;
    pub const CONNECTION_WIDTH: f32 = 530.0;
    pub const CONNECTION_HEIGHT: f32 = 420.0;
    pub const VOICE_WIDTH: f32 = 490.0;
    pub const VOICE_HEIGHT: f32 = 360.0;
    pub const EDITOR_WIDTH: f32 = 580.0;
    pub const VOICE_LIST_HEIGHT: f32 = 220.0;
    pub const PRESET_WIDTH: f32 = 520.0;

    pub const CAPSULE_WIDTH: f32 = 520.0;
    pub const CAPSULE_HEIGHT: f32 = 48.0;
    pub const CAPSULE_TOP: f32 = 80.0;

    pub const TILE: f32 = 28.0;
    pub const TILE_INLINE: f32 = 20.0;
    pub const MARK_RATIO: f32 = 0.62;
    pub const HIT_MIN: f32 = 28.0;
    pub const ROW: f32 = 32.0;
    pub const ROW_COMPACT: f32 = 28.0;
    pub const ICON: f32 = 16.0;
    pub const AVATAR: f32 = 24.0;
    pub const STATUS_DOT: f32 = 6.0;
    pub const PHASE_DOT: f32 = 8.0;
    pub const PHASE_DOT_BEAD: f32 = 4.0;
    pub const PHASE_DOT_FRAME: f32 = 16.0;
    pub const STROKE: f32 = 1.0;
    pub const HIGHLIGHTED_STROKE: f32 = 1.5;

    #[inline]
    pub const fn mark_side_pt(tile_side_pt: f32) -> f32 {
        tile_side_pt * Self::MARK_RATIO
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FontToken {
    pub size_pt: f32,
    pub weight: FontWeight,
    pub monospaced: bool,
}

impl FontToken {
    pub const fn new(size_pt: f32, weight: FontWeight, monospaced: bool) -> Self {
        Self {
            size_pt,
            weight,
            monospaced,
        }
    }

    #[inline]
    pub const fn size(self) -> Pixels {
        px(self.size_pt)
    }
}

pub struct Font;

impl Font {
    pub const MENU_COUNT: FontToken = FontToken::new(Size::MENU_COUNT, FontWeight::SEMIBOLD, true);
    pub const BODY: FontToken = FontToken::new(13.0, FontWeight::NORMAL, false);
    pub const EMPHASIS: FontToken = FontToken::new(13.0, FontWeight::MEDIUM, false);
    pub const HEADLINE: FontToken = FontToken::new(13.0, FontWeight::SEMIBOLD, false);
    pub const SECTION: FontToken = FontToken::new(15.0, FontWeight::NORMAL, false);
    pub const TITLE: FontToken = FontToken::new(17.0, FontWeight::NORMAL, false);
    pub const META: FontToken = FontToken::new(11.0, FontWeight::NORMAL, false);
    pub const MONO: FontToken = FontToken::new(13.0, FontWeight::NORMAL, true);
    pub const ICON: FontToken = FontToken::new(Size::ICON, FontWeight::NORMAL, false);
    pub const ROW_TITLE: FontToken = FontToken::new(13.0, FontWeight::SEMIBOLD, false);
    pub const TILE_SYMBOL: FontToken = FontToken::new(Size::ICON, FontWeight::SEMIBOLD, false);
}

pub struct Motion;

impl Motion {
    pub const FAST: Duration = Duration::from_millis(100);
    pub const NORMAL: Duration = Duration::from_millis(150);
    pub const REVEAL: Duration = Duration::from_millis(160);
    pub const SLOW: Duration = Duration::from_millis(200);
    pub const PANEL: Duration = Duration::from_millis(300);
    pub const RELATIVE_TIME_REFRESH: Duration = Duration::from_secs(1);

    pub const BREATHE_PERIOD: Duration = Duration::from_millis(2400);
    pub const BREATHE_FLOOR: f32 = 0.35;
    pub const DOTS_PERIOD: Duration = Duration::from_millis(1900);
    pub const DOTS_STAGGER: Duration = Duration::from_millis(150);
    pub const DOTS_LIFT: f32 = 2.0;
    pub const PULSE_PERIOD: Duration = Duration::from_millis(1200);
    pub const PULSE_REACH: f32 = 1.6;
    pub const PULSE_START_OPACITY: f32 = 0.55;

    pub const CAPSULE_MASS: f32 = 1.0;
    pub const CAPSULE_STIFFNESS: f32 = 320.0;
    pub const CAPSULE_DAMPING: f32 = 28.0;
    pub const CAPSULE_ENTRY_SCALE: f32 = 0.96;
    pub const PRESSED_SCALE: f32 = 0.98;

    #[inline]
    pub const fn or_reduce(duration: Duration, reduce_motion: bool) -> Option<Duration> {
        if reduce_motion {
            None
        } else {
            Some(duration)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Theme {
    pub mode: AppearanceMode,
    pub surface: SurfacePalette,
}

impl Default for Theme {
    fn default() -> Self {
        Self::new(AppearanceMode::Aqua)
    }
}

impl Theme {
    pub fn new(mode: AppearanceMode) -> Self {
        Self {
            mode,
            surface: Surface::for_mode(mode),
        }
    }

    #[inline]
    pub fn palette(mode: AppearanceMode) -> SurfacePalette {
        Surface::for_mode(mode)
    }

    pub fn apply(mode: AppearanceMode, cx: &mut App) -> SurfacePalette {
        let palette = Surface::for_mode(mode);
        let card_surface = Hsla::from(rgb(if mode.is_dark() { 0x262421 } else { 0xFFFFFF }));
        let canvas_surface = Hsla::from(rgb(if mode.is_dark() { 0x1C1B19 } else { 0xF7F5F0 }));
        KitTheme::change(mode.to_kit_theme_mode(), None, cx);
        KitTheme::update(cx, |kit| {
            kit.background = canvas_surface;
            kit.popover = card_surface;
            kit.group_box = card_surface;
            kit.secondary = Hsla::from(rgb(if mode.is_dark() { 0x32302B } else { 0xEAE7E0 }));
            kit.secondary_hover = Hsla::from(rgb(if mode.is_dark() { 0x3D3A34 } else { 0xDFDBD2 }));
            kit.secondary_foreground = Hsla::from(rgb(if mode.is_dark() { 0xF5F3EE } else { 0x1C1B19 }));
            kit.primary = Hsla::from(rgb(0x0A84FF));
            kit.primary_hover = Hsla::from(rgb(0x0070E0));
            kit.primary_active = Hsla::from(rgb(0x005EC2));
            kit.primary_foreground = Hsla::from(rgb(0xFFFFFF));
            kit.accent = Hsla::from(rgb(0x0A84FF));
            kit.accent_foreground = Hsla::from(rgb(0xFFFFFF));
            kit.sidebar = Hsla::from(rgb(if mode.is_dark() { 0x181715 } else { 0xF0EDE6 }));
            kit.sidebar_accent = Hsla::from(rgb(if mode.is_dark() { 0x2C2925 } else { 0xE2DFD7 }));
            kit.sidebar_border = Hsla::from(rgb(if mode.is_dark() { 0x33302B } else { 0xE2DFD8 }));
            kit.border = Hsla::from(rgb(if mode.is_dark() { 0x35322D } else { 0xE2DFD8 }));
            kit.input = Hsla::from(rgb(if mode.is_dark() { 0x3A3731 } else { 0xD8D4CB }));
            kit.list_active = Hsla::from(rgb(0x0A84FF)).opacity(if mode.is_dark() { 0.24 } else { 0.14 });
            kit.list_active_border = Hsla::from(rgb(0x0A84FF)).opacity(0.35);
            kit.list_hover = Hsla::from(rgb(if mode.is_dark() { 0xFFFFFF } else { 0x000000 })).opacity(0.05);
            kit.warning = palette.caution;
            kit.radius = Radius::base();
            kit.radius_lg = Radius::lg();
            kit.font_size = Font::BODY.size();
            kit.mono_font_size = Font::MONO.size();
        });
        palette
    }

    pub fn sync_system_appearance(window: Option<&mut Window>, cx: &mut App) -> SurfacePalette {
        let appearance = window
            .as_ref()
            .map(|w| w.appearance())
            .unwrap_or_else(|| cx.window_appearance());
        let mode = AppearanceMode::from_window_appearance(appearance);
        Self::apply(mode, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_palette_matches_calm_native_warm_paper_ink_hexes() {
        let dark = Surface::for_mode(AppearanceMode::DarkAqua);
        assert!(dark.mode.is_dark());
        assert_eq!(dark.canvas_hex, 0x1C1B19);
        assert_eq!(dark.card_hex, 0x262421);
        assert_eq!(dark.caution_hex, 0xC9A86A);
        assert_eq!(dark.canvas, Hsla::from(rgb(0x1C1B19)));
        assert_eq!(dark.card, Hsla::from(rgb(0x262421)));
        assert_eq!(dark.caution, Hsla::from(rgb(0xC9A86A)));

        let light = Surface::for_mode(AppearanceMode::Aqua);
        assert!(!light.mode.is_dark());
        assert_eq!(light.canvas_hex, 0xFAF8F5);
        assert_eq!(light.card_hex, 0xF3F0EA);
        assert_eq!(light.caution_hex, 0x8C6D3F);
        assert_eq!(light.canvas, Hsla::from(rgb(0xFAF8F5)));
        assert_eq!(light.card, Hsla::from(rgb(0xF3F0EA)));
        assert_eq!(light.caution, Hsla::from(rgb(0x8C6D3F)));
        assert_ne!(dark.canvas, light.canvas);
        assert_ne!(dark.card, light.card);
        assert_ne!(dark.caution, light.caution);
    }

    #[test]
    fn appearance_mode_maps_window_appearance_and_kit_theme_mode() {
        assert_eq!(
            AppearanceMode::from_window_appearance(WindowAppearance::Dark),
            AppearanceMode::DarkAqua
        );
        assert_eq!(
            AppearanceMode::from_window_appearance(WindowAppearance::VibrantDark),
            AppearanceMode::DarkAqua
        );
        assert_eq!(
            AppearanceMode::from_window_appearance(WindowAppearance::Light),
            AppearanceMode::Aqua
        );
        assert_eq!(
            AppearanceMode::from_window_appearance(WindowAppearance::VibrantLight),
            AppearanceMode::Aqua
        );
        assert_eq!(
            AppearanceMode::DarkAqua.to_kit_theme_mode(),
            KitThemeMode::Dark
        );
        assert_eq!(
            AppearanceMode::Aqua.to_kit_theme_mode(),
            KitThemeMode::Light
        );
    }

    #[test]
    fn opacity_space_radius_size_and_font_tokens_match_design_spec() {
        assert_eq!(Opacity::HOVER, 0.08);
        assert_eq!(Opacity::PRESSED, 0.14);
        assert_eq!(Opacity::SELECTED, 0.15);
        assert_eq!(Opacity::DISABLED, 0.40);
        assert_eq!(Opacity::MUTED_ROW, 0.60);
        assert_eq!(Opacity::BORDER, 0.12);

        assert_eq!(
            [
                Space::XXS,
                Space::XS,
                Space::SM,
                Space::MD,
                Space::LG,
                Space::XL,
                Space::XXL
            ],
            [2.0, 4.0, 8.0, 12.0, 16.0, 20.0, 24.0]
        );
        assert_eq!(
            [Radius::SM, Radius::BASE, Radius::LG, Radius::XL],
            [4.0, 6.0, 8.0, 12.0]
        );
        assert_eq!(Radius::TILE_RATIO, 0.25);
        assert_eq!(Radius::for_tile_pt(Size::TILE), 7.0);
        assert_eq!(Radius::for_tile_pt(Size::TILE_INLINE), 5.0);
        assert_eq!(Radius::for_tile(Size::TILE), px(7.0));
        assert_eq!(Radius::for_tile(Size::TILE_INLINE), px(5.0));

        assert_eq!(Size::MENU_GLYPH, 18.0);
        assert_eq!(Size::MENU_STATUS_GAP, 3.0);
        assert_eq!(Size::MENU_COUNT, 12.0);
        assert_eq!(Size::MENU_WIDTH, 300.0);
        assert_eq!((Size::LINEUP_WIDTH, Size::LINEUP_HEIGHT), (1180.0, 740.0));
        assert_eq!(
            (
                Size::LINEUP_SIDEBAR_MIN,
                Size::LINEUP_SIDEBAR_IDEAL,
                Size::LINEUP_SIDEBAR_MAX,
                Size::SIDEBAR_ROW
            ),
            (260.0, 280.0, 300.0, 52.0)
        );
        assert_eq!(
            (
                Size::LINEUP_CONTENT_MIN,
                Size::LINEUP_FILTER_WIDTH,
                Size::TOOLBAR_SEARCH_WIDTH,
                Size::LINEUP_TIME_COLUMN
            ),
            (360.0, 200.0, 220.0, 64.0)
        );
        assert_eq!(
            (
                Size::INSPECTOR_MIN,
                Size::INSPECTOR_IDEAL,
                Size::INSPECTOR_MAX
            ),
            (320.0, 380.0, 440.0)
        );
        assert_eq!(
            (Size::SETTINGS_WIDTH, Size::SETTINGS_HEIGHT, Size::SIDEBAR),
            (820.0, 620.0, 170.0)
        );
        assert_eq!(
            (
                Size::ONBOARDING_WIDTH,
                Size::ONBOARDING_HEIGHT,
                Size::ONBOARDING_SOURCE_LABEL
            ),
            (720.0, 620.0, 156.0)
        );
        assert_eq!(
            (Size::CAPSULE_WIDTH, Size::CAPSULE_HEIGHT, Size::CAPSULE_TOP),
            (520.0, 48.0, 80.0)
        );
        assert!((Size::mark_side_pt(Size::TILE) - 17.36).abs() < 1e-4);
        assert!((Size::mark_side_pt(Size::TILE_INLINE) - 12.40).abs() < 1e-4);

        assert_eq!(Font::MENU_COUNT.size_pt, 12.0);
        assert_eq!(Font::MENU_COUNT.weight, FontWeight::SEMIBOLD);
        assert!(Font::MENU_COUNT.monospaced);
        assert_eq!(Font::META.size_pt, 11.0);
        assert_eq!(Font::ROW_TITLE.weight, FontWeight::SEMIBOLD);
        assert_eq!(Font::TILE_SYMBOL.size_pt, 16.0);
        assert_eq!(Font::TILE_SYMBOL.weight, FontWeight::SEMIBOLD);

        assert_eq!(Motion::or_reduce(Motion::FAST, false), Some(Motion::FAST));
        assert_eq!(Motion::or_reduce(Motion::FAST, true), None);
    }
}
