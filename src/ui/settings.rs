use crate::i18n::{Language, Strings};
use crate::theme::{self, AtelierPalette, ThemeMode};
use crate::ui::widgets::{
    dir_align, format_timestamp, hrow, start_row, txt, txt_bold, txt_dir, txt_dir_bold,
};
use crate::ui::{CineSortApp, Message, UpdateUiState};
use crate::APP_VERSION;
use iced::alignment::Horizontal;
use iced::widget::{
    button, column, container, horizontal_rule, row, scrollable, text_input, toggler, Space,
};
use iced::{Alignment, Element, Length};

pub fn view<'a>(
    app: &'a CineSortApp,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let is_rtl = app.settings.language.is_rtl();

    let mut content = column![
        txt_dir_bold(s.settings_title(), is_rtl).size(26),
        txt_dir(s.settings_sub(), is_rtl).size(13).color(p.text_muted),
        Space::with_height(8),
    ]
    .align_x(dir_align(is_rtl))
    .spacing(12)
    .width(Length::Fill);

    // 1. Appearance, Language & Portable Mode
    content = content.push(accordion_card(
        s.sec_appearance(),
        app.open_settings_section == "appearance",
        "appearance",
        is_rtl,
        p,
        column![
            hrow(
                is_rtl,
                vec![
                    txt_dir_bold(s.lang_label(), is_rtl).size(13).into(),
                    row![
                        button(txt("فارسی (RTL)").size(12))
                            .style(theme::chip_button(p, app.settings.language == Language::Fa))
                            .padding([7, 16])
                            .on_press(Message::SetLanguage(Language::Fa)),
                        button(txt("English (LTR)").size(12))
                            .style(theme::chip_button(p, app.settings.language == Language::En))
                            .padding([7, 16])
                            .on_press(Message::SetLanguage(Language::En)),
                    ]
                    .spacing(8)
                    .into(),
                ],
            )
            .spacing(12)
            .width(Length::Fill),
            hrow(
                is_rtl,
                vec![
                    txt_dir_bold(s.theme_label(), is_rtl).size(13).into(),
                    row![
                        button(txt(s.theme_dark()).size(12))
                            .style(theme::chip_button(p, app.settings.theme_mode == ThemeMode::Dark))
                            .padding([7, 14])
                            .on_press(Message::SetTheme(ThemeMode::Dark)),
                        button(txt(s.theme_standard_dark()).size(12))
                            .style(theme::chip_button(
                                p,
                                app.settings.theme_mode == ThemeMode::StandardDark
                            ))
                            .padding([7, 14])
                            .on_press(Message::SetTheme(ThemeMode::StandardDark)),
                        button(txt(s.theme_light()).size(12))
                            .style(theme::chip_button(p, app.settings.theme_mode == ThemeMode::Light))
                            .padding([7, 14])
                            .on_press(Message::SetTheme(ThemeMode::Light)),
                    ]
                    .spacing(8)
                    .into(),
                ],
            )
            .spacing(12)
            .width(Length::Fill),
            horizontal_rule(1),
            hrow(
                is_rtl,
                vec![
                    column![
                        txt_dir(s.data_dir_label(), is_rtl).size(12).color(p.text_muted),
                        txt_dir(app.data_dir.path.to_string_lossy().to_string(), is_rtl).size(12),
                    ]
                    .spacing(3)
                    .width(Length::Fill)
                    .into(),
                    button(txt(s.reveal()).size(12))
                        .style(theme::outlined_button(p))
                        .padding([7, 14])
                        .on_press(Message::RevealPath(app.data_dir.path.clone()))
                        .into(),
                ],
            )
            .spacing(12)
            .width(Length::Fill),
        ]
        .spacing(14)
        .width(Length::Fill)
        .into(),
    ));

    // 2. Metadata providers
    let tmdb_hint = s.t(
        "کلید TMDB یا توکن خواندن v4 (رمزنگاری با AES-256-GCM)",
        "TMDB API Key / v4 Read Token (encrypted with AES-256-GCM)",
    );
    let omdb_hint = s.t(
        "کلید OMDb (رمزنگاری با AES-256-GCM)",
        "OMDb API Key (encrypted with AES-256-GCM)",
    );
    let mut meta_col = column![
        txt_dir(tmdb_hint, is_rtl).size(12).color(p.text_muted),
        text_input("TMDB key…", &app.tmdb_key)
            .secure(true)
            .on_input(Message::TmdbKeyChanged)
            .style(theme::input_style(p))
            .padding([9, 12]),
        txt_dir(omdb_hint, is_rtl).size(12).color(p.text_muted),
        text_input("OMDb key…", &app.omdb_key)
            .secure(true)
            .on_input(Message::OmdbKeyChanged)
            .style(theme::input_style(p))
            .padding([9, 12]),
        start_row(
            is_rtl,
            vec![
                {
                    let b = button(
                        txt(if app.testing_tmdb {
                            s.t("در حال تست…", "Testing…")
                        } else {
                            s.test_tmdb()
                        })
                        .size(12),
                    )
                    .style(theme::primary_button(p))
                    .padding([8, 16]);
                    if !app.tmdb_key.trim().is_empty() && !app.testing_tmdb {
                        b.on_press(Message::TestTmdbKey).into()
                    } else {
                        b.into()
                    }
                },
                {
                    let b = button(
                        txt(if app.testing_omdb {
                            s.t("در حال تست…", "Testing…")
                        } else {
                            s.test_omdb()
                        })
                        .size(12),
                    )
                    .style(theme::primary_button(p))
                    .padding([8, 16]);
                    if !app.omdb_key.trim().is_empty() && !app.testing_omdb {
                        b.on_press(Message::TestOmdbKey).into()
                    } else {
                        b.into()
                    }
                },
            ],
        )
        .spacing(10)
        .width(Length::Fill),
    ]
    .spacing(10)
    .width(Length::Fill);

    if let Some(res) = &app.tmdb_test_result {
        meta_col = meta_col.push(txt_dir(format!("TMDB: {res}"), is_rtl).size(12).color(p.primary));
    }
    if let Some(res) = &app.omdb_test_result {
        meta_col = meta_col.push(txt_dir(format!("OMDb: {res}"), is_rtl).size(12).color(p.primary));
    }
    meta_col = meta_col.push(horizontal_rule(1));
    meta_col = meta_col.push(switch_row(
        s.rating_imdb_only(),
        app.settings.rating_imdb_only,
        is_rtl,
        Message::SetRatingImdbOnly,
    ));
    meta_col = meta_col.push(switch_row(
        s.normalize_genres(),
        app.settings.normalize_genres,
        is_rtl,
        Message::SetNormalizeGenres,
    ));

    content = content.push(accordion_card(
        s.sec_metadata(),
        app.open_settings_section == "metadata",
        "metadata",
        is_rtl,
        p,
        meta_col.into(),
    ));

    // 3. Scanning & Filters
    let scan = app.settings.scan_settings.clone();
    let scan_col = column![
        switch_row(s.ignore_samples(), scan.ignore_samples, is_rtl, {
            let sc = scan.clone();
            move |v| {
                let mut next = sc.clone();
                next.ignore_samples = v;
                Message::UpdateScanSettings(next)
            }
        }),
        switch_row(s.include_subfolders(), scan.include_subfolders, is_rtl, {
            let sc = scan.clone();
            move |v| {
                let mut next = sc.clone();
                next.include_subfolders = v;
                Message::UpdateScanSettings(next)
            }
        }),
        switch_row(s.move_companions(), scan.move_companions, is_rtl, {
            let sc = scan.clone();
            move |v| {
                let mut next = sc.clone();
                next.move_companions = v;
                Message::UpdateScanSettings(next)
            }
        }),
        stepper_row(
            s.age_guard(),
            format!("{}s", scan.min_file_age_seconds),
            is_rtl,
            p,
            {
                let mut next = scan.clone();
                next.min_file_age_seconds = (next.min_file_age_seconds - 30).max(0);
                Message::UpdateScanSettings(next)
            },
            {
                let mut next = scan.clone();
                next.min_file_age_seconds = (next.min_file_age_seconds + 30).min(600);
                Message::UpdateScanSettings(next)
            },
        ),
        stepper_row(
            s.max_depth(),
            scan.max_depth.to_string(),
            is_rtl,
            p,
            {
                let mut next = scan.clone();
                next.max_depth = next.max_depth.saturating_sub(1).max(1);
                Message::UpdateScanSettings(next)
            },
            {
                let mut next = scan.clone();
                next.max_depth = (next.max_depth + 1).min(10);
                Message::UpdateScanSettings(next)
            },
        ),
        stepper_row(
            s.min_size_mb(),
            format!("{} MB", scan.min_file_size_mb),
            is_rtl,
            p,
            {
                let mut next = scan.clone();
                next.min_file_size_mb = next.min_file_size_mb.saturating_sub(25);
                Message::UpdateScanSettings(next)
            },
            {
                let mut next = scan;
                next.min_file_size_mb = (next.min_file_size_mb + 25).min(2000);
                Message::UpdateScanSettings(next)
            },
        ),
    ]
    .spacing(12)
    .width(Length::Fill);

    content = content.push(accordion_card(
        s.sec_scanning(),
        app.open_settings_section == "scanning",
        "scanning",
        is_rtl,
        p,
        scan_col.into(),
    ));

    // 4. Folder Naming
    let naming = app.settings.naming_options.clone();
    let naming_col = column![
        txt_dir_bold(s.movie_folders(), is_rtl).size(14).color(p.primary),
        switch_row(s.add_year(), naming.movie_add_year, is_rtl, {
            let n = naming.clone();
            move |v| {
                let mut next = n.clone();
                next.movie_add_year = v;
                Message::UpdateNamingOptions(next)
            }
        }),
        switch_row(s.add_genres(), naming.movie_add_genres, is_rtl, {
            let n = naming.clone();
            move |v| {
                let mut next = n.clone();
                next.movie_add_genres = v;
                Message::UpdateNamingOptions(next)
            }
        }),
        switch_row(s.add_rating(), naming.movie_add_rating, is_rtl, {
            let n = naming.clone();
            move |v| {
                let mut next = n.clone();
                next.movie_add_rating = v;
                Message::UpdateNamingOptions(next)
            }
        }),
        horizontal_rule(1),
        txt_dir_bold(s.series_folders(), is_rtl)
            .size(14)
            .color(p.series_accent),
        switch_row(s.add_year(), naming.series_add_year, is_rtl, {
            let n = naming.clone();
            move |v| {
                let mut next = n.clone();
                next.series_add_year = v;
                Message::UpdateNamingOptions(next)
            }
        }),
        switch_row(s.add_genres(), naming.series_add_genres, is_rtl, {
            let n = naming.clone();
            move |v| {
                let mut next = n.clone();
                next.series_add_genres = v;
                Message::UpdateNamingOptions(next)
            }
        }),
        switch_row(s.add_rating(), naming.series_add_rating, is_rtl, {
            let n = naming.clone();
            move |v| {
                let mut next = n.clone();
                next.series_add_rating = v;
                Message::UpdateNamingOptions(next)
            }
        }),
        horizontal_rule(1),
        switch_row(s.fill_missing_year(), naming.fill_missing_year, is_rtl, {
            let n = naming.clone();
            move |v| {
                let mut next = n.clone();
                next.fill_missing_year = v;
                Message::UpdateNamingOptions(next)
            }
        }),
        stepper_row(
            s.max_genres(),
            naming.max_genres.to_string(),
            is_rtl,
            p,
            {
                let mut next = naming.clone();
                next.max_genres = next.max_genres.saturating_sub(1).max(1);
                Message::UpdateNamingOptions(next)
            },
            {
                let mut next = naming;
                next.max_genres = (next.max_genres + 1).min(6);
                Message::UpdateNamingOptions(next)
            },
        ),
    ]
    .spacing(10)
    .width(Length::Fill);

    content = content.push(accordion_card(
        s.sec_naming(),
        app.open_settings_section == "naming",
        "naming",
        is_rtl,
        p,
        naming_col.into(),
    ));

    // 5. Posters, Cache & Saved Overrides
    let cache_lbl = format!(
        "{}: {}",
        s.t("تعداد موارد ذخیره شده در کش متادیتا", "Metadata cache entries"),
        app.cache_count
    );
    let overrides_lbl = format!(
        "{}: {}",
        s.t("تعداد اصلاحات دائمی ذخیره شده", "Saved title overrides"),
        app.overrides_count
    );
    let posters_col = column![
        switch_row(
            s.download_posters(),
            app.settings.download_posters,
            is_rtl,
            Message::SetDownloadPosters
        ),
        horizontal_rule(1),
        hrow(
            is_rtl,
            vec![
                txt_dir(cache_lbl, is_rtl).size(13).into(),
                button(txt(s.clear_cache()).size(12))
                    .style(theme::outlined_button(p))
                    .padding([7, 14])
                    .on_press(Message::ClearMetadataCache)
                    .into(),
            ],
        )
        .spacing(12)
        .width(Length::Fill),
        hrow(
            is_rtl,
            vec![
                txt_dir(overrides_lbl, is_rtl).size(13).into(),
                button(txt(s.clear_overrides()).size(12))
                    .style(theme::outlined_button(p))
                    .padding([7, 14])
                    .on_press(Message::ClearSavedOverrides)
                    .into(),
            ],
        )
        .spacing(12)
        .width(Length::Fill),
    ]
    .spacing(12)
    .width(Length::Fill);

    content = content.push(accordion_card(
        s.sec_posters(),
        app.open_settings_section == "posters",
        "posters",
        is_rtl,
        p,
        posters_col.into(),
    ));

    // 6. About & Updates
    let mut about_col = column![txt_dir_bold(
        format!("CineSort Desktop (Rust Portable) v{APP_VERSION}"),
        is_rtl
    )
    .size(14)]
    .spacing(10)
    .width(Length::Fill);

    if app.settings.last_update_check_at > 0 {
        about_col = about_col.push(
            txt_dir(
                format!(
                    "{}: {}",
                    s.t("آخرین بررسی", "Last checked"),
                    format_timestamp(app.settings.last_update_check_at)
                ),
                is_rtl,
            )
            .size(12)
            .color(p.text_muted),
        );
    }
    match &app.update_state {
        UpdateUiState::Idle => {
            about_col = about_col.push(start_row(
                is_rtl,
                vec![button(txt(s.check_updates()).size(12))
                    .style(theme::primary_button(p))
                    .padding([8, 16])
                    .on_press(Message::CheckForUpdates)
                    .into()],
            ));
        }
        UpdateUiState::Checking => {
            about_col = about_col.push(
                txt_dir(s.t("در حال بررسی…", "Checking…"), is_rtl)
                    .size(13)
                    .color(p.text_muted),
            );
        }
        UpdateUiState::UpToDate => {
            about_col = about_col.push(
                txt_dir(s.t("نسخه شما به‌روز است.", "You are up to date."), is_rtl)
                    .size(13)
                    .color(p.success),
            );
            about_col = about_col.push(start_row(
                is_rtl,
                vec![button(txt(s.check_updates()).size(12))
                    .style(theme::outlined_button(p))
                    .padding([7, 14])
                    .on_press(Message::CheckForUpdates)
                    .into()],
            ));
        }
        UpdateUiState::Available(ver, _tag, asset, _size, _) => {
            about_col = about_col.push(
                txt_dir_bold(
                    format!("Version {ver} is available ({asset})"),
                    is_rtl,
                )
                .size(13)
                .color(p.primary),
            );
            about_col = about_col.push(start_row(
                is_rtl,
                vec![button(txt_bold(s.download_update()).size(12))
                    .style(theme::primary_button(p))
                    .padding([8, 16])
                    .on_press(Message::DownloadUpdate)
                    .into()],
            ));
        }
        UpdateUiState::Downloading(asset) => {
            about_col = about_col.push(
                txt_dir(format!("Downloading & verifying {asset}…"), is_rtl).size(13),
            );
        }
        UpdateUiState::Downloaded(path) => {
            about_col = about_col.push(
                txt_dir(format!("Verified: {}", path.display()), is_rtl)
                    .size(13)
                    .color(p.success),
            );
            about_col = about_col.push(start_row(
                is_rtl,
                vec![button(txt(s.reveal()).size(12))
                    .style(theme::primary_button(p))
                    .padding([8, 16])
                    .on_press(Message::RevealPath(path.clone()))
                    .into()],
            ));
        }
        UpdateUiState::Error(err) => {
            about_col = about_col.push(txt_dir(err, is_rtl).size(12).color(p.error));
            about_col = about_col.push(start_row(
                is_rtl,
                vec![button(txt(s.check_updates()).size(12))
                    .style(theme::outlined_button(p))
                    .padding([7, 14])
                    .on_press(Message::CheckForUpdates)
                    .into()],
            ));
        }
    }

    content = content.push(accordion_card(
        s.sec_about(),
        app.open_settings_section == "about",
        "about",
        is_rtl,
        p,
        about_col.into(),
    ));

    content = content.push(Space::with_height(24));

    scrollable(
        container(content)
            .style(theme::page_bg_style(p))
            .padding(28)
            .width(Length::Fill),
    )
    .id(scrollable::Id::new("settings-scroll"))
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn accordion_card<'a>(
    title: &'static str,
    expanded: bool,
    section_id: &'static str,
    is_rtl: bool,
    p: AtelierPalette,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    let header = button(
        hrow(
            is_rtl,
            vec![
                txt_dir_bold(title, is_rtl)
                    .size(15)
                    .color(if expanded { p.primary } else { p.text })
                    .into(),
                txt(if expanded { "▲" } else { "▼" })
                    .size(11)
                    .color(p.text_muted)
                    .into(),
            ],
        )
        .spacing(12)
        .width(Length::Fill),
    )
    .style(theme::transparent_button(p))
    .padding([6, 8])
    .width(Length::Fill)
    .on_press(Message::ToggleSettingsSection(section_id.to_string()));

    let mut card_col = column![header].spacing(14).width(Length::Fill);
    if expanded {
        card_col = card_col.push(horizontal_rule(1));
        card_col = card_col.push(body);
    }

    container(card_col)
        .style(theme::card_style(p, 18.0))
        .padding(16)
        .width(Length::Fill)
        .into()
}

fn switch_row<'a>(
    label: &'static str,
    checked: bool,
    is_rtl: bool,
    on_toggle: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    hrow(
        is_rtl,
        vec![
            txt_dir(label, is_rtl).size(13).into(),
            toggler(checked).on_toggle(on_toggle).size(20).into(),
        ],
    )
    .spacing(12)
    .width(Length::Fill)
    .into()
}

fn stepper_row<'a>(
    label: &'static str,
    value: String,
    is_rtl: bool,
    p: AtelierPalette,
    on_dec: Message,
    on_inc: Message,
) -> Element<'a, Message> {
    let controls = row![
        button(txt("−").size(13))
            .style(theme::outlined_button(p))
            .padding([4, 12])
            .on_press(on_dec),
        container(
            txt_bold(value)
                .size(13)
                .width(Length::Fill)
                .align_x(Horizontal::Center)
        )
        .width(Length::Fixed(64.0)),
        button(txt("+").size(13))
            .style(theme::outlined_button(p))
            .padding([4, 12])
            .on_press(on_inc),
    ]
    .align_y(Alignment::Center)
    .spacing(6);

    hrow(
        is_rtl,
        vec![txt_dir(label, is_rtl).size(13).into(), controls.into()],
    )
    .spacing(12)
    .width(Length::Fill)
    .into()
}
