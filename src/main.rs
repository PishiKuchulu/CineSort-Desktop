#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod domain;
mod i18n;
mod parser;
mod theme;
mod ui;

use iced::{window, Font, Size};
use ui::widgets::app_icon;
use ui::CineSortApp;

pub const APP_VERSION: &str = "2.0.0";
pub const VAZIR_REGULAR: &[u8] = include_bytes!("../assets/fonts/Vazirmatn-Regular.ttf");
pub const VAZIR_BOLD: &[u8] = include_bytes!("../assets/fonts/Vazirmatn-Bold.ttf");

fn main() -> iced::Result {
    iced::application(CineSortApp::title, CineSortApp::update, CineSortApp::view)
        .subscription(CineSortApp::subscription)
        .theme(CineSortApp::theme)
        .font(VAZIR_REGULAR)
        .font(VAZIR_BOLD)
        .default_font(Font::with_name("Vazirmatn"))
        .window(window::Settings {
            size: Size::new(1180.0, 720.0),
            min_size: Some(Size::new(900.0, 580.0)),
            icon: app_icon(),
            ..Default::default()
        })
        .run_with(CineSortApp::new)
}
