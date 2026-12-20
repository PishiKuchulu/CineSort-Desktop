use crate::i18n::Strings;
use crate::theme::{self, AtelierPalette};
use crate::ui::widgets::{
    dir_align, format_bytes, format_timestamp, hrow, start_row, txt, txt_bold, txt_dir,
    txt_dir_bold,
};
use crate::ui::{CineSortApp, Message, Phase};
use iced::alignment::Horizontal;
use iced::widget::{button, column, container, progress_bar, scrollable, Space};
use iced::{Alignment, Element, Length};
use std::path::PathBuf;

pub fn view_scanning<'a>(
    _app: &'a CineSortApp,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let body = column![
        txt_bold(s.scanning_title())
            .size(24)
            .width(Length::Fill)
            .align_x(Horizontal::Center),
        txt(s.scanning_sub())
            .size(14)
            .color(p.text_muted)
            .width(Length::Fill)
            .align_x(Horizontal::Center),
        Space::with_height(16),
        button(txt(s.cancel()).size(13))
            .style(theme::danger_button(p))
            .padding([9, 24])
            .on_press(Message::CancelCurrentWork),
    ]
    .align_x(Alignment::Center)
    .spacing(10)
    .width(Length::Fill);

    container(body)
        .style(theme::page_bg_style(p))
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into()
}

pub fn view_running<'a>(
    app: &'a CineSortApp,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let is_rtl = app.settings.language.is_rtl();
    let mut col = column![txt_dir_bold(s.running_title(), is_rtl).size(24)]
        .align_x(dir_align(is_rtl))
        .spacing(14)
        .width(Length::Fill);

    if let Some(prog) = &app.current_progress {
        let frac = if prog.total_items > 0 {
            prog.done_items as f32 / prog.total_items as f32
        } else {
            0.0
        };
        col = col.push(progress_bar(0.0..=1.0, frac).height(10));
        col = col.push(
            txt_dir_bold(
                format!(
                    "{} / {} item(s)  ·  {} / {}",
                    prog.done_items,
                    prog.total_items,
                    format_bytes(prog.bytes_done),
                    format_bytes(prog.bytes_total)
                ),
                is_rtl,
            )
            .size(14),
        );
        if let Some(name) = &prog.current_file_name {
            col = col.push(txt_dir(name, is_rtl).size(13).color(p.text_muted));
        }
    } else {
        col = col.push(progress_bar(0.0..=1.0, 0.0).height(10));
    }
    col = col.push(Space::with_height(12));
    col = col.push(start_row(
        is_rtl,
        vec![button(txt(s.cancel()).size(13))
            .style(theme::danger_button(p))
            .padding([9, 24])
            .on_press(Message::CancelCurrentWork)
            .into()],
    ));

    container(col)
        .style(theme::page_bg_style(p))
        .padding(32)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view_report<'a>(
    app: &'a CineSortApp,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let is_rtl = app.settings.language.is_rtl();
    let Some(report) = &app.report else {
        return container(txt_dir("No report", is_rtl))
            .style(theme::page_bg_style(p))
            .padding(24)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    };

    let mut col = column![
        txt_dir_bold(s.report_title(), is_rtl).size(26),
        txt_dir(
            format!(
                "{} organized · {} failed · {} skipped · → {}",
                report.done,
                report.failed.len(),
                report.skipped,
                report.destination_name
            ),
            is_rtl
        )
        .size(15)
        .color(if report.failed.is_empty() {
            p.success
        } else {
            p.warning
        }),
    ]
    .align_x(dir_align(is_rtl))
    .spacing(10)
    .width(Length::Fill);

    if report.cancelled {
        col = col.push(txt_dir(s.report_cancelled(), is_rtl).size(13).color(p.warning));
    }

    if let Some(pending_id) = &app.pending_undo_confirm {
        col = col.push(undo_confirm_box(pending_id.clone(), is_rtl, p, s));
    }

    if !report.failed.is_empty() {
        let mut fail_col = column![].spacing(8).width(Length::Fill);
        for (name, reason) in &report.failed {
            fail_col = fail_col.push(
                container(
                    column![
                        txt_dir_bold(name, false).size(13),
                        txt_dir(reason, is_rtl).size(12).color(p.text_muted),
                    ]
                    .spacing(3)
                    .width(Length::Fill),
                )
                .style(theme::error_card_style(p, 14.0))
                .padding(12)
                .width(Length::Fill),
            );
        }
        col = col.push(
            scrollable(fail_col)
                .id(scrollable::Id::new("report-fails-scroll"))
                .height(Length::FillPortion(1))
                .width(Length::Fill),
        );
    } else {
        col = col.push(Space::with_height(Length::Fill));
    }

    if let Some(undo) = &app.undo_report {
        let prob = if undo.problems.is_empty() {
            String::new()
        } else {
            format!(" — problems: {}", undo.problems.join("; "))
        };
        col = col.push(
            container(
                txt_dir(
                    format!(
                        "Undo: {} file(s) moved back, {} empty folder(s) removed{prob}",
                        undo.moved_back, undo.removed_dirs
                    ),
                    is_rtl,
                )
                .size(13)
                .color(if undo.problems.is_empty() {
                    p.success
                } else {
                    p.warning
                }),
            )
            .style(theme::card_style(p, 12.0))
            .padding(12)
            .width(Length::Fill),
        );
    }

    let mut action_btns: Vec<Element<'_, Message>> = vec![
        button(txt_bold(s.new_scan()).size(13))
            .style(theme::primary_button(p))
            .padding([10, 20])
            .on_press(Message::GoPhase(Phase::Setup))
            .into(),
        button(txt(s.reveal()).size(13))
            .style(theme::outlined_button(p))
            .padding([10, 16])
            .on_press(Message::RevealPath(PathBuf::from(&report.destination_path)))
            .into(),
        button(txt(s.undo_this_run()).size(13))
            .style(theme::danger_button(p))
            .padding([10, 16])
            .on_press(Message::RequestUndo(report.run_id.clone()))
            .into(),
    ];
    if !report.failed.is_empty() {
        action_btns.push(
            button(txt_bold(s.retry_failed()).size(13))
                .style(theme::outlined_button(p))
                .padding([10, 16])
                .on_press(Message::RetryFailedItems)
                .into(),
        );
    }
    col = col.push(start_row(is_rtl, action_btns).spacing(10).width(Length::Fill));

    container(col)
        .style(theme::page_bg_style(p))
        .padding(28)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

pub fn view_history<'a>(
    app: &'a CineSortApp,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let is_rtl = app.settings.language.is_rtl();
    let mut col = column![
        txt_dir_bold(s.history_title(), is_rtl).size(26),
        txt_dir(s.history_sub(), is_rtl).size(13).color(p.text_muted),
    ]
    .align_x(dir_align(is_rtl))
    .spacing(10)
    .width(Length::Fill);

    if let Some(pending_id) = &app.pending_undo_confirm {
        col = col.push(undo_confirm_box(pending_id.clone(), is_rtl, p, s));
    }

    if let Some(undo) = &app.undo_report {
        let prob = if undo.problems.is_empty() {
            String::new()
        } else {
            format!(" — {}", undo.problems.join("; "))
        };
        col = col.push(
            container(
                txt_dir(
                    format!(
                        "Undo: {} file(s) restored, {} folder(s) removed{prob}",
                        undo.moved_back, undo.removed_dirs
                    ),
                    is_rtl,
                )
                .size(13)
                .color(p.success),
            )
            .style(theme::card_style(p, 12.0))
            .padding(12)
            .width(Length::Fill),
        );
    }

    if app.history.is_empty() {
        col = col.push(
            container(txt_dir(s.history_empty(), is_rtl).size(14).color(p.text_muted))
                .style(theme::card_style(p, 16.0))
                .padding(24)
                .width(Length::Fill),
        );
    } else {
        let mut list = column![].spacing(8).width(Length::Fill);
        for run in &app.history {
            let status_txt = if run.undone {
                " · undone"
            } else if run.finished_at.is_none() {
                " · interrupted"
            } else {
                ""
            };
            let mut items: Vec<Element<'_, Message>> = vec![column![
                txt_dir_bold(format_timestamp(run.started_at), is_rtl).size(14),
                txt_dir(
                    format!(
                        "{} item(s) → {}{status_txt}",
                        run.total_items, run.destination_name
                    ),
                    is_rtl
                )
                .size(12)
                .color(p.text_muted),
            ]
            .width(Length::Fill)
            .spacing(2)
            .into()];

            if !run.destination_id.is_empty() {
                items.push(
                    button(txt(s.reveal()).size(12))
                        .style(theme::outlined_button(p))
                        .padding([7, 12])
                        .on_press(Message::RevealPath(PathBuf::from(&run.destination_id)))
                        .into(),
                );
            }

            if run.finished_at.is_none() {
                items.push(
                    button(txt(s.close_interrupted()).size(12))
                        .style(theme::outlined_button(p))
                        .padding([7, 12])
                        .on_press(Message::CloseInterruptedRun(run.id.clone()))
                        .into(),
                );
            } else if !run.undone {
                items.push(
                    button(txt(s.undo_btn()).size(12))
                        .style(theme::danger_button(p))
                        .padding([7, 14])
                        .on_press(Message::RequestUndo(run.id.clone()))
                        .into(),
                );
            }

            list = list.push(
                container(hrow(is_rtl, items).spacing(8).width(Length::Fill))
                    .style(theme::card_style(p, 16.0))
                    .padding(14)
                    .width(Length::Fill),
            );
        }
        col = col.push(
            scrollable(list)
                .id(scrollable::Id::new("history-scroll"))
                .width(Length::Fill)
                .height(Length::Fill),
        );
    }

    container(col)
        .style(theme::page_bg_style(p))
        .padding(28)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn undo_confirm_box<'a>(
    run_id: String,
    is_rtl: bool,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    container(
        column![
            txt_dir_bold(s.confirm_undo_msg(), is_rtl).size(13).color(p.error),
            start_row(
                is_rtl,
                vec![
                    button(txt_bold(s.confirm_yes()).size(13))
                        .style(theme::danger_button(p))
                        .padding([8, 18])
                        .on_press(Message::ConfirmUndo(run_id))
                        .into(),
                    button(txt(s.cancel()).size(13))
                        .style(theme::outlined_button(p))
                        .padding([8, 18])
                        .on_press(Message::CancelUndoConfirm)
                        .into(),
                ],
            )
            .spacing(10)
            .width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill),
    )
    .style(theme::error_card_style(p, 16.0))
    .padding(16)
    .width(Length::Fill)
    .into()
}
