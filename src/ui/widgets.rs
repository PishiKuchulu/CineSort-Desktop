use chrono::{DateTime, Local, TimeZone};
use iced::alignment::Horizontal;
use iced::font::{Family, Weight};
use iced::widget::text::{self, Shaping, Text};
use iced::widget::{Row, Space};
use iced::window::icon;
use iced::{Alignment, Element, Font, Length};

pub const FONT_REGULAR: Font = Font::with_name("Vazirmatn");
pub const FONT_BOLD: Font = Font {
    family: Family::Name("Vazirmatn"),
    weight: Weight::Bold,
    ..Font::DEFAULT
};

/// Workaround for iced 0.13 + cosmic-text 0.12 RTL layout bug:
/// In iced_graphics 0.13, Paragraph never sets explicit line alignment on cosmic-text,
/// so any paragraph whose first strong char is RTL gets shifted right by +buffer_width
/// inside cosmic-text *in addition* to iced_tiny_skia's own Horizontal alignment offset
/// (pushing Shrink buttons off-box and Right-aligned text off-screen).
/// Wrapping RTL strings in LRM + RLE..PDF keeps cosmic-text anchored at x=0 while
/// preserving full Unicode UAX #9 RTL word/punctuation ordering and Persian shaping!
fn iced_safe_text(raw: &str) -> String {
    let has_rtl = raw.chars().any(|c| {
        matches!(
            c as u32,
            0x0590..=0x08FF | 0xFB50..=0xFDFF | 0xFE70..=0xFEFF
        )
    });
    if has_rtl {
        format!("\u{200E}\u{202B}{raw}\u{202C}")
    } else {
        raw.to_string()
    }
}

/// Inline/button-safe advanced-shaped text.
pub fn txt<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    let s = iced_safe_text(&content.into_fragment());
    iced::widget::text(s)
        .font(FONT_REGULAR)
        .shaping(Shaping::Advanced)
        .align_x(Horizontal::Center)
}

pub fn txt_bold<'a>(content: impl text::IntoFragment<'a>) -> Text<'a> {
    let s = iced_safe_text(&content.into_fragment());
    iced::widget::text(s)
        .font(FONT_BOLD)
        .shaping(Shaping::Advanced)
        .align_x(Horizontal::Center)
}

/// Full-width directional text (Right-aligned in Persian RTL, Left-aligned in English LTR).
pub fn txt_dir<'a>(content: impl text::IntoFragment<'a>, is_rtl: bool) -> Text<'a> {
    let s = iced_safe_text(&content.into_fragment());
    iced::widget::text(s)
        .font(FONT_REGULAR)
        .shaping(Shaping::Advanced)
        .width(Length::Fill)
        .align_x(if is_rtl {
            Horizontal::Right
        } else {
            Horizontal::Left
        })
}

pub fn txt_dir_bold<'a>(content: impl text::IntoFragment<'a>, is_rtl: bool) -> Text<'a> {
    let s = iced_safe_text(&content.into_fragment());
    iced::widget::text(s)
        .font(FONT_BOLD)
        .shaping(Shaping::Advanced)
        .width(Length::Fill)
        .align_x(if is_rtl {
            Horizontal::Right
        } else {
            Horizontal::Left
        })
}

/// Builds a horizontal Row in logical reading order:
/// in LTR items appear left-to-right; in RTL items appear right-to-left.
pub fn hrow<'a, M: 'a>(is_rtl: bool, mut items: Vec<Element<'a, M>>) -> Row<'a, M> {
    if is_rtl {
        items.reverse();
    }
    Row::with_children(items).align_y(Alignment::Center)
}

/// Pushes content to the logical start (right in RTL, left in LTR).
pub fn start_row<'a, M: 'a>(is_rtl: bool, mut items: Vec<Element<'a, M>>) -> Row<'a, M> {
    if is_rtl {
        items.reverse();
        let mut out = Vec::with_capacity(items.len() + 1);
        out.push(Space::with_width(Length::Fill).into());
        out.extend(items);
        Row::with_children(out).align_y(Alignment::Center)
    } else {
        Row::with_children(items).align_y(Alignment::Center)
    }
}

pub fn dir_align(is_rtl: bool) -> Alignment {
    if is_rtl {
        Alignment::End
    } else {
        Alignment::Start
    }
}

const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/icon.png");

/// Official CineSort icon embedded as PNG inside the single-file exe.
pub fn app_icon() -> Option<icon::Icon> {
    icon::from_file_data(APP_ICON_PNG, None).ok()
}

pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = KB * 1024.0;
    const GB: f64 = MB * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.0} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

pub fn format_timestamp(epoch_ms: i64) -> String {
    let dt: Option<DateTime<Local>> = Local.timestamp_millis_opt(epoch_ms).single();
    match dt {
        Some(d) => d.format("%Y-%m-%d  %H:%M").to_string(),
        None => epoch_ms.to_string(),
    }
}
