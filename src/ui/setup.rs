use crate::i18n::Strings;
use crate::theme::{self, AtelierPalette};
use crate::ui::widgets::{
    dir_align, format_timestamp, hrow, start_row, txt, txt_bold, txt_dir, txt_dir_bold,
};
use crate::ui::{CineSortApp, Message};
use iced::widget::{button, column, container, scrollable, toggler, Space};
use iced::{Element, Length};

pub fn view<'a>(
    app: &'a CineSortApp,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let is_rtl = app.settings.language.is_rtl();

    let mut content = column![
        txt_dir_bold(s.setup_heading(), is_rtl).size(26),
        txt_dir(s.setup_subtitle(), is_rtl).size(13).color(p.text_muted),
        txt_dir(s.setup_subtitle_2(), is_rtl).size(12).color(p.text_muted),
    ]
    .align_x(dir_align(is_rtl))
    .spacing(8)
    .width(Length::Fill);

    // Interrupted run recovery banner (F-09)
    if !app.unfinished_runs.is_empty() {
        let mut banner_col =
            column![txt_dir_bold(s.unfinished_banner(), is_rtl).size(14).color(p.warning)]
                .spacing(10)
                .width(Length::Fill);
        for run in &app.unfinished_runs {
            let line = hrow(
                is_rtl,
                vec![
                    column![
                        txt_dir_bold(
                            format!("{} → {}", format_timestamp(run.started_at), run.destination_name),
                            is_rtl
                        )
                        .size(13),
                        txt_dir(format!("{} item(s)", run.total_items), is_rtl)
                            .size(12)
                            .color(p.text_muted),
                    ]
                    .width(Length::Fill)
                    .into(),
                    button(txt(s.close_interrupted()).size(12))
                        .style(theme::outlined_button(p))
                        .padding([7, 14])
                        .on_press(Message::CloseInterruptedRun(run.id.clone()))
                        .into(),
                ],
            )
            .spacing(10);
            banner_col = banner_col.push(line);
        }
        content = content.push(Space::with_height(8));
        content = content.push(
            container(banner_col)
                .style(theme::error_card_style(p, 16.0))
                .padding(16)
                .width(Length::Fill),
        );
    }

    // Source folders section (F-01)
    content = content.push(Space::with_height(14));
    content = content.push(
        hrow(
            is_rtl,
            vec![
                txt_dir_bold(s.download_folders(), is_rtl).size(17).into(),
                button(txt_bold(s.add_source()).size(13))
                    .style(theme::outlined_button(p))
                    .padding([8, 16])
                    .on_press(Message::PickSourceFolder)
                    .into(),
            ],
        )
        .spacing(12)
        .width(Length::Fill),
    );

    if app.settings.sources.is_empty() {
        content = content.push(
            container(txt_dir(s.no_sources_yet(), is_rtl).size(13).color(p.text_muted))
                .style(theme::card_style(p, 16.0))
                .padding(20)
                .width(Length::Fill),
        );
    } else {
        for (idx, src) in app.settings.sources.iter().enumerate() {
            let depth_val = src
                .max_depth
                .unwrap_or(app.settings.scan_settings.max_depth);
            let card = container(
                column![
                    hrow(
                        is_rtl,
                        vec![
                            txt_dir(src.path.to_string_lossy().to_string(), is_rtl)
                                .size(13)
                                .into(),
                            button(txt(s.reveal()).size(12))
                                .style(theme::outlined_button(p))
                                .padding([6, 12])
                                .on_press(Message::RevealPath(src.path.clone()))
                                .into(),
                            button(txt(s.remove()).size(12))
                                .style(theme::danger_button(p))
                                .padding([6, 12])
                                .on_press(Message::RemoveSource(idx))
                                .into(),
                        ],
                    )
                    .spacing(8)
                    .width(Length::Fill),
                    start_row(
                        is_rtl,
                        vec![
                            toggler(src.include_subfolders)
                                .on_toggle(move |_| Message::SourceToggleSubfolders(idx))
                                .size(18)
                                .into(),
                            txt(s.subfolders_short()).size(12).color(p.text_muted).into(),
                            Space::with_width(14).into(),
                            txt(s.depth_label()).size(12).color(p.text_muted).into(),
                            button(txt("−").size(12))
                                .style(theme::outlined_button(p))
                                .padding([2, 9])
                                .on_press(Message::SourceDepthDelta(idx, -1))
                                .into(),
                            txt_bold(depth_val.to_string()).size(13).into(),
                            button(txt("+").size(12))
                                .style(theme::outlined_button(p))
                                .padding([2, 9])
                                .on_press(Message::SourceDepthDelta(idx, 1))
                                .into(),
                        ],
                    )
                    .spacing(8)
                    .width(Length::Fill),
                ]
                .spacing(10)
                .width(Length::Fill),
            )
            .style(theme::card_style(p, 16.0))
            .padding(16)
            .width(Length::Fill);
            content = content.push(card);
        }
    }

    // Destination section (F-02)
    content = content.push(Space::with_height(14));
    content = content.push(txt_dir_bold(s.destination_title(), is_rtl).size(17));
    let dest_text = app
        .settings
        .destination
        .as_ref()
        .map(|d| d.to_string_lossy().to_string())
        .unwrap_or_else(|| s.no_dest_yet().to_string());
    let mut dest_items: Vec<Element<'_, Message>> = vec![txt_dir(dest_text, is_rtl)
        .size(13)
        .color(if app.settings.destination.is_some() {
            p.text
        } else {
            p.text_muted
        })
        .into()];
    if let Some(d) = &app.settings.destination {
        dest_items.push(
            button(txt(s.reveal()).size(12))
                .style(theme::outlined_button(p))
                .padding([7, 14])
                .on_press(Message::RevealPath(d.clone()))
                .into(),
        );
    }
    dest_items.push(
        button(txt_bold(s.choose_dest()).size(13))
            .style(theme::outlined_button(p))
            .padding([8, 16])
            .on_press(Message::PickDestinationFolder)
            .into(),
    );
    content = content.push(
        container(hrow(is_rtl, dest_items).spacing(8).width(Length::Fill))
            .style(theme::card_style(p, 16.0))
            .padding(16)
            .width(Length::Fill),
    );

    // Primary Scan CTA
    content = content.push(Space::with_height(18));
    let scan_btn = button(txt_bold(s.scan_and_preview()).size(15))
        .style(theme::primary_button(p))
        .padding([12, 28]);
    let scan_btn = if app.can_scan() {
        scan_btn.on_press(Message::StartScan)
    } else {
        scan_btn
    };
    content = content.push(start_row(is_rtl, vec![scan_btn.into()]).width(Length::Fill));

    scrollable(
        container(content.spacing(10))
            .style(theme::page_bg_style(p))
            .padding(28)
            .width(Length::Fill),
    )
    .id(scrollable::Id::new("setup-scroll"))
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
