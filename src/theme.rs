use iced::border::Radius;
use iced::widget::{button, container, text_input};
use iced::{Border, Color, Theme};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ThemeMode {
    Dark,
    StandardDark,
    Light,
}

impl Default for ThemeMode {
    fn default() -> Self {
        Self::Dark
    }
}

impl ThemeMode {
    pub fn toggle(self) -> Self {
        match self {
            Self::Dark => Self::StandardDark,
            Self::StandardDark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// Exact Atelier color tokens matching the Android & Desktop design system.
#[derive(Debug, Clone, Copy)]
pub struct AtelierPalette {
    pub background: Color,
    pub surface: Color,
    pub surface_container: Color,
    pub surface_elevated: Color,
    pub primary: Color,
    pub on_primary: Color,
    pub primary_container: Color,
    pub on_primary_container: Color,
    pub text: Color,
    pub text_muted: Color,
    pub outline: Color,
    pub success: Color,
    pub warning: Color,
    pub error: Color,
    pub error_container: Color,
    pub series_accent: Color,
}

pub const DARK_PALETTE: AtelierPalette = AtelierPalette {
    background: Color::from_rgb(0x0F as f32 / 255.0, 0x0E as f32 / 255.0, 0x0D as f32 / 255.0),
    surface: Color::from_rgb(0x1A as f32 / 255.0, 0x18 as f32 / 255.0, 0x16 as f32 / 255.0),
    surface_container: Color::from_rgb(0x24 as f32 / 255.0, 0x21 as f32 / 255.0, 0x1E as f32 / 255.0),
    surface_elevated: Color::from_rgb(0x2E as f32 / 255.0, 0x2A as f32 / 255.0, 0x26 as f32 / 255.0),
    primary: Color::from_rgb(1.0, 0x8A as f32 / 255.0, 0x3D as f32 / 255.0),
    on_primary: Color::from_rgb(0x2A as f32 / 255.0, 0x15 as f32 / 255.0, 0x03 as f32 / 255.0),
    primary_container: Color::from_rgb(0x4A as f32 / 255.0, 0x2A as f32 / 255.0, 0x12 as f32 / 255.0),
    on_primary_container: Color::from_rgb(1.0, 0xDC as f32 / 255.0, 0xC2 as f32 / 255.0),
    text: Color::from_rgb(0xF5 as f32 / 255.0, 0xF1 as f32 / 255.0, 0xE8 as f32 / 255.0),
    text_muted: Color::from_rgb(0xB3 as f32 / 255.0, 0xAD as f32 / 255.0, 0xA2 as f32 / 255.0),
    outline: Color::from_rgb(0x34 as f32 / 255.0, 0x30 as f32 / 255.0, 0x2B as f32 / 255.0),
    success: Color::from_rgb(0x47 as f32 / 255.0, 0xC9 as f32 / 255.0, 0x8F as f32 / 255.0),
    warning: Color::from_rgb(1.0, 0xC5 as f32 / 255.0, 0x3D as f32 / 255.0),
    error: Color::from_rgb(1.0, 0x6B as f32 / 255.0, 0x6B as f32 / 255.0),
    error_container: Color::from_rgb(0x4A as f32 / 255.0, 0x1D as f32 / 255.0, 0x1D as f32 / 255.0),
    series_accent: Color::from_rgb(0x6C as f32 / 255.0, 0x9B as f32 / 255.0, 1.0),
};

pub const LIGHT_PALETTE: AtelierPalette = AtelierPalette {
    background: Color::from_rgb(0xF4 as f32 / 255.0, 0xF1 as f32 / 255.0, 0xEA as f32 / 255.0),
    surface: Color::WHITE,
    surface_container: Color::from_rgb(0xEC as f32 / 255.0, 0xE8 as f32 / 255.0, 0xDF as f32 / 255.0),
    surface_elevated: Color::from_rgb(0xE3 as f32 / 255.0, 0xDE as f32 / 255.0, 0xD2 as f32 / 255.0),
    primary: Color::from_rgb(0xAC as f32 / 255.0, 0x45 as f32 / 255.0, 0.0),
    on_primary: Color::WHITE,
    primary_container: Color::from_rgb(1.0, 0xE3 as f32 / 255.0, 0xD3 as f32 / 255.0),
    on_primary_container: Color::from_rgb(0x4A as f32 / 255.0, 0x1E as f32 / 255.0, 0x02 as f32 / 255.0),
    text: Color::from_rgb(0x17 as f32 / 255.0, 0x18 as f32 / 255.0, 0x1C as f32 / 255.0),
    text_muted: Color::from_rgb(0x5C as f32 / 255.0, 0x5D as f32 / 255.0, 0x66 as f32 / 255.0),
    outline: Color::from_rgb(0xC8 as f32 / 255.0, 0xC0 as f32 / 255.0, 0xB0 as f32 / 255.0),
    success: Color::from_rgb(0x1D as f32 / 255.0, 0x8A as f32 / 255.0, 0x5C as f32 / 255.0),
    warning: Color::from_rgb(0xB8 as f32 / 255.0, 0x7A as f32 / 255.0, 0.0),
    error: Color::from_rgb(0xBA as f32 / 255.0, 0x1A as f32 / 255.0, 0x1A as f32 / 255.0),
    error_container: Color::from_rgb(1.0, 0xDA as f32 / 255.0, 0xD6 as f32 / 255.0),
    series_accent: Color::from_rgb(0x2F as f32 / 255.0, 0x6F as f32 / 255.0, 0xED as f32 / 255.0),
};

pub const STANDARD_DARK_PALETTE: AtelierPalette = AtelierPalette {
    background: Color::from_rgb(0x1E as f32 / 255.0, 0x1F as f32 / 255.0, 0x22 as f32 / 255.0),
    surface: Color::from_rgb(0x26 as f32 / 255.0, 0x28 as f32 / 255.0, 0x2D as f32 / 255.0),
    surface_container: Color::from_rgb(0x2E as f32 / 255.0, 0x31 as f32 / 255.0, 0x38 as f32 / 255.0),
    surface_elevated: Color::from_rgb(0x38 as f32 / 255.0, 0x3C as f32 / 255.0, 0x45 as f32 / 255.0),
    primary: Color::from_rgb(0x4F as f32 / 255.0, 0x8F as f32 / 255.0, 0xF7 as f32 / 255.0),
    on_primary: Color::WHITE,
    primary_container: Color::from_rgb(0x24 as f32 / 255.0, 0x3B as f32 / 255.0, 0x61 as f32 / 255.0),
    on_primary_container: Color::from_rgb(0xDC as f32 / 255.0, 0xEB as f32 / 255.0, 0xFF as f32 / 255.0),
    text: Color::from_rgb(0xF0 as f32 / 255.0, 0xF2 as f32 / 255.0, 0xF5 as f32 / 255.0),
    text_muted: Color::from_rgb(0xA8 as f32 / 255.0, 0xB0 as f32 / 255.0, 0xBD as f32 / 255.0),
    outline: Color::from_rgb(0x43 as f32 / 255.0, 0x48 as f32 / 255.0, 0x54 as f32 / 255.0),
    success: Color::from_rgb(0x2E as f32 / 255.0, 0xCC as f32 / 255.0, 0x71 as f32 / 255.0),
    warning: Color::from_rgb(0xF5 as f32 / 255.0, 0xB0 as f32 / 255.0, 0x41 as f32 / 255.0),
    error: Color::from_rgb(0xF0 as f32 / 255.0, 0x5A as f32 / 255.0, 0x5A as f32 / 255.0),
    error_container: Color::from_rgb(0x4B as f32 / 255.0, 0x26 as f32 / 255.0, 0x29 as f32 / 255.0),
    series_accent: Color::from_rgb(0x6C as f32 / 255.0, 0xA8 as f32 / 255.0, 0xFF as f32 / 255.0),
};

pub fn palette(mode: ThemeMode) -> AtelierPalette {
    match mode {
        ThemeMode::Dark => DARK_PALETTE,
        ThemeMode::StandardDark => STANDARD_DARK_PALETTE,
        ThemeMode::Light => LIGHT_PALETTE,
    }
}

pub fn iced_theme(mode: ThemeMode) -> Theme {
    let p = palette(mode);
    Theme::custom(
        match mode {
            ThemeMode::Dark => "Atelier Dark".to_string(),
            ThemeMode::StandardDark => "Standard Dark".to_string(),
            ThemeMode::Light => "Atelier Light".to_string(),
        },
        iced::theme::Palette {
            background: p.background,
            text: p.text,
            primary: p.primary,
            success: p.success,
            danger: p.error,
        },
    )
}

pub fn page_bg_style(p: AtelierPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.background.into()),
        text_color: Some(p.text),
        ..Default::default()
    }
}

pub fn transparent_button(p: AtelierPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Some(p.surface_elevated.into()),
            button::Status::Pressed => Some(p.primary_container.into()),
            _ => Some(Color::TRANSPARENT.into()),
        };
        button::Style {
            background: bg,
            text_color: p.text,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }
    }
}

pub fn card_button_style(p: AtelierPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, _| button::Style {
        background: None,
        text_color: p.text,
        border: Border::default(),
        ..Default::default()
    }
}

pub fn card_style(p: AtelierPalette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.surface_container.into()),
        text_color: Some(p.text),
        border: Border {
            color: p.outline,
            width: 1.0,
            radius: Radius::from(radius),
        },
        ..Default::default()
    }
}

pub fn surface_style(p: AtelierPalette) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.surface.into()),
        text_color: Some(p.text),
        border: Border {
            color: p.outline,
            width: 1.0,
            radius: Radius::from(0.0),
        },
        ..Default::default()
    }
}

pub fn selected_card_style(p: AtelierPalette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.primary_container.into()),
        text_color: Some(p.on_primary_container),
        border: Border {
            color: p.primary,
            width: 1.5,
            radius: Radius::from(radius),
        },
        ..Default::default()
    }
}

pub fn error_card_style(p: AtelierPalette, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_| container::Style {
        background: Some(p.error_container.into()),
        text_color: Some(p.text),
        border: Border {
            color: p.error,
            width: 1.5,
            radius: Radius::from(radius),
        },
        ..Default::default()
    }
}

pub fn primary_button(p: AtelierPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Color { a: 0.9, ..p.primary },
            button::Status::Pressed => Color { a: 0.8, ..p.primary },
            button::Status::Disabled => p.surface_elevated,
            button::Status::Active => p.primary,
        };
        let txt = if matches!(status, button::Status::Disabled) {
            p.text_muted
        } else {
            p.on_primary
        };
        button::Style {
            background: Some(bg.into()),
            text_color: txt,
            border: Border {
                color: Color::TRANSPARENT,
                width: 0.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }
    }
}

pub fn outlined_button(p: AtelierPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => Some(p.surface_elevated.into()),
            button::Status::Pressed => Some(p.primary_container.into()),
            _ => Some(Color::TRANSPARENT.into()),
        };
        button::Style {
            background: bg,
            text_color: if matches!(status, button::Status::Disabled) {
                p.text_muted
            } else {
                p.text
            },
            border: Border {
                color: p.outline,
                width: 1.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }
    }
}

pub fn danger_button(p: AtelierPalette) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = match status {
            button::Status::Hovered => p.error,
            _ => p.error_container,
        };
        let txt = match status {
            button::Status::Hovered => Color::WHITE,
            _ => p.error,
        };
        button::Style {
            background: Some(bg.into()),
            text_color: txt,
            border: Border {
                color: p.error,
                width: 1.0,
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }
    }
}

pub fn nav_button(
    p: AtelierPalette,
    active: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let is_disabled = matches!(status, button::Status::Disabled);
        let bg = if active {
            Some(p.primary_container.into())
        } else if !is_disabled && matches!(status, button::Status::Hovered) {
            Some(p.surface_container.into())
        } else {
            None
        };
        let txt = if active {
            p.primary
        } else if is_disabled {
            Color { a: 0.4, ..p.text_muted }
        } else {
            p.text
        };
        button::Style {
            background: bg,
            text_color: txt,
            border: Border {
                color: if active { p.primary } else { Color::TRANSPARENT },
                width: if active { 1.0 } else { 0.0 },
                radius: Radius::from(12.0),
            },
            ..Default::default()
        }
    }
}

pub fn chip_button(
    p: AtelierPalette,
    selected: bool,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_, status| {
        let bg = if selected {
            Some(p.primary.into())
        } else if matches!(status, button::Status::Hovered) {
            Some(p.surface_elevated.into())
        } else {
            Some(p.surface.into())
        };
        let txt = if selected {
            p.on_primary
        } else {
            p.text
        };
        button::Style {
            background: bg,
            text_color: txt,
            border: Border {
                color: if selected { p.primary } else { p.outline },
                width: 1.0,
                radius: Radius::from(10.0),
            },
            ..Default::default()
        }
    }
}

pub fn input_style(p: AtelierPalette) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border_color = match status {
            text_input::Status::Focused => p.primary,
            text_input::Status::Hovered => p.text_muted,
            _ => p.outline,
        };
        text_input::Style {
            background: p.surface.into(),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: Radius::from(10.0),
            },
            icon: p.text_muted,
            placeholder: p.text_muted,
            value: p.text,
            selection: p.primary_container,
        }
    }
}
