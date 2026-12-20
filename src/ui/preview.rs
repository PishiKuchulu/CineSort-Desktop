use crate::domain::planner::{ConflictChoice, ItemType, PlannedItem, PlannedStatus};
use crate::i18n::Strings;
use crate::theme::{self, AtelierPalette};
use crate::ui::widgets::{
    dir_align, format_bytes, hrow, start_row, txt, txt_bold, txt_dir, txt_dir_bold,
};
use crate::ui::{CineSortApp, Message, Phase};
use iced::alignment::Horizontal;
use iced::widget::{
    button, checkbox, column, container, horizontal_rule, row, scrollable, text_input, Space,
};
use iced::{Color, Element, Length};
use std::collections::HashMap;
use std::path::PathBuf;

pub fn view<'a>(
    app: &'a CineSortApp,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let is_rtl = app.settings.language.is_rtl();
    let Some(plan) = &app.plan else {
        return container(txt_dir(s.inspector_empty(), is_rtl))
            .style(theme::page_bg_style(p))
            .padding(24)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    };

    let mut counts: HashMap<PlannedStatus, usize> = HashMap::new();
    for item in &plan.items {
        *counts.entry(item.status).or_insert(0) += 1;
    }

    let q_lower = app.preview_query.to_lowercase();
    let visible: Vec<&PlannedItem> = plan
        .items
        .iter()
        .filter(|item| {
            let status_ok = app.preview_status.is_none_or(|st| st == item.status);
            let query_ok = q_lower.is_empty()
                || item.scanned.file.name.to_lowercase().contains(&q_lower)
                || item.target_path().to_lowercase().contains(&q_lower)
                || item.display_title().to_lowercase().contains(&q_lower);
            status_ok && query_ok
        })
        .collect();

    let selected_ready_count = plan
        .items
        .iter()
        .filter(|i| i.status == PlannedStatus::Ready && !app.deselected.contains(&i.id))
        .count();

    let header = hrow(
        is_rtl,
        vec![
            column![
                txt_dir_bold(s.preview_title(), is_rtl).size(24),
                txt_dir(
                    format!(
                        "{} video(s) · {} ready · {} selected · {} metadata · → {}",
                        plan.videos_found,
                        counts.get(&PlannedStatus::Ready).copied().unwrap_or(0),
                        selected_ready_count,
                        plan.metadata_enriched_count,
                        plan.destination_name
                    ),
                    is_rtl
                )
                .size(12)
                .color(p.text_muted),
            ]
            .width(Length::Fill)
            .spacing(2)
            .into(),
            row![
                button(txt(s.back()).size(13))
                    .style(theme::outlined_button(p))
                    .padding([8, 16])
                    .on_press(Message::GoPhase(Phase::Setup)),
                {
                    let btn = button(
                        txt_bold(format!("{} ({})", s.organize_now(), selected_ready_count))
                            .size(13),
                    )
                    .style(theme::primary_button(p))
                    .padding([8, 20]);
                    if selected_ready_count > 0 {
                        btn.on_press(Message::StartExecute)
                    } else {
                        btn
                    }
                },
            ]
            .spacing(10)
            .into(),
        ],
    )
    .spacing(12)
    .width(Length::Fill);

    let mut top_section = column![header].spacing(10).width(Length::Fill);

    if plan.failed_count > 0 || plan.skipped_count > 0 {
        let detail = if plan.issue_samples.is_empty() {
            format!(
                "Scanned {} entries ({} skipped, {} unreadable).",
                plan.scanned_entries, plan.skipped_count, plan.failed_count
            )
        } else {
            format!(
                "Scanned {} entries ({} unreadable): {}",
                plan.scanned_entries,
                plan.failed_count,
                plan.issue_samples
                    .iter()
                    .take(2)
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(" | ")
            )
        };
        top_section = top_section.push(txt_dir(detail, is_rtl).size(12).color(p.text_muted));
    }

    // Free-space shortfall warning (F-06)
    if let Some(shortfall) = app.free_space_shortfall() {
        top_section = top_section.push(
            container(
                txt_dir_bold(
                    format!(
                        "! {} ({})",
                        s.t(
                            "فضای خالی مقصد برای انتقال بین درایوها کافی نیست",
                            "Not enough free space at destination for cross-volume moves"
                        ),
                        format_bytes(shortfall)
                    ),
                    is_rtl,
                )
                .size(13)
                .color(p.error),
            )
            .style(theme::error_card_style(p, 12.0))
            .padding([10, 14])
            .width(Length::Fill),
        );
    }

    // Search + bulk selection bar
    let search_bar = hrow(
        is_rtl,
        vec![
            text_input(s.search_placeholder(), &app.preview_query)
                .on_input(Message::PreviewQueryChanged)
                .style(theme::input_style(p))
                .padding([8, 12])
                .width(Length::Fill)
                .into(),
            button(txt(s.select_all()).size(12))
                .style(theme::outlined_button(p))
                .padding([8, 12])
                .on_press(Message::SelectAllReady)
                .into(),
            button(txt(s.select_none()).size(12))
                .style(theme::outlined_button(p))
                .padding([8, 12])
                .on_press(Message::DeselectAll)
                .into(),
        ],
    )
    .spacing(8)
    .width(Length::Fill);
    top_section = top_section.push(search_bar);

    // Status filter chips
    let mut chip_items: Vec<Element<'_, Message>> = vec![button(
        txt(format!("{} ({})", s.filter_all(), plan.items.len())).size(12),
    )
    .style(theme::chip_button(p, app.preview_status.is_none()))
    .padding([6, 12])
    .on_press(Message::PreviewStatusFilter(None))
    .into()];

    for st in PlannedStatus::ALL {
        let c = counts.get(&st).copied().unwrap_or(0);
        if c == 0 {
            continue;
        }
        let is_sel = app.preview_status == Some(st);
        let next = if is_sel { None } else { Some(st) };
        chip_items.push(
            button(txt(format!("{} ({c})", status_label(st, s))).size(12))
                .style(theme::chip_button(p, is_sel))
                .padding([6, 12])
                .on_press(Message::PreviewStatusFilter(next))
                .into(),
        );
    }
    top_section = top_section.push(start_row(is_rtl, chip_items).spacing(6).width(Length::Fill));

    // List of planned cards
    let mut list_col = column![].spacing(8).width(Length::Fill);
    for item in visible {
        list_col = list_col.push(view_item_card(app, item, is_rtl, p, s));
    }

    let list_pane = scrollable(list_col.padding([0, 6]))
        .id(scrollable::Id::new("preview-list-scroll"))
        .width(Length::Fill)
        .height(Length::Fill);

    let inspector_pane = view_inspector(app, is_rtl, p, s);

    let split = if is_rtl {
        row![inspector_pane, list_pane]
    } else {
        row![list_pane, inspector_pane]
    }
    .spacing(16)
    .width(Length::Fill)
    .height(Length::Fill);

    container(
        column![top_section, split]
            .spacing(12)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .style(theme::page_bg_style(p))
    .padding(22)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn view_item_card<'a>(
    app: &'a CineSortApp,
    item: &'a PlannedItem,
    is_rtl: bool,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let selected = !app.deselected.contains(&item.id) && item.status == PlannedStatus::Ready;
    let is_inspected = app.inspected_id.as_deref() == Some(item.id.as_str());
    let status_color = status_color(item.status, p);

    let type_badge = match item.item_type {
        Some(ItemType::Movie) => txt_bold("MOVIE").size(10).color(p.primary),
        Some(ItemType::Episode) => txt_bold("TV").size(10).color(p.series_accent),
        None => txt_bold("?").size(10).color(p.warning),
    };

    let chk = if item.status == PlannedStatus::Ready {
        checkbox("", selected).on_toggle({
            let id = item.id.clone();
            move |_| Message::ToggleItemSelected(id.clone())
        })
    } else {
        checkbox("", false)
    };

    let info_col = column![
        hrow(
            is_rtl,
            vec![
                type_badge.into(),
                txt_dir_bold(item.display_title(), is_rtl).size(14).into(),
                txt_bold(status_label(item.status, s))
                    .size(12)
                    .color(status_color)
                    .into(),
            ],
        )
        .spacing(8)
        .width(Length::Fill),
        txt_dir(&item.scanned.file.name, false)
            .size(12)
            .color(p.text_muted),
        txt_dir(format!("→ {}", item.target_path()), false)
            .size(12)
            .color(if item.status == PlannedStatus::Conflict {
                p.error
            } else {
                p.text_muted
            }),
    ]
    .spacing(3)
    .width(Length::Fill);

    let inner = hrow(is_rtl, vec![chk.into(), info_col.into()])
        .spacing(10)
        .padding([10, 14])
        .width(Length::Fill);

    let card = if item.status == PlannedStatus::Conflict {
        container(inner).style(theme::error_card_style(p, 16.0))
    } else if is_inspected {
        container(inner).style(theme::selected_card_style(p, 16.0))
    } else {
        container(inner).style(theme::card_style(p, 16.0))
    };

    button(card.width(Length::Fill))
        .padding(0)
        .style(theme::card_button_style(p))
        .on_press(Message::InspectItem(item.id.clone()))
        .width(Length::Fill)
        .into()
}

fn view_inspector<'a>(
    app: &'a CineSortApp,
    is_rtl: bool,
    p: AtelierPalette,
    s: &Strings,
) -> Element<'a, Message> {
    let item = app
        .inspected_id
        .as_deref()
        .and_then(|id| app.plan.as_ref()?.items.iter().find(|i| i.id == id));

    let mut col = column![txt_dir_bold(s.inspector_title(), is_rtl).size(17)]
        .align_x(dir_align(is_rtl))
        .spacing(10)
        .width(Length::Fill);

    let Some(item) = item else {
        col = col.push(
            txt_dir(s.inspector_empty(), is_rtl)
                .size(13)
                .color(p.text_muted),
        );
        return container(col)
            .style(theme::card_style(p, 20.0))
            .padding(18)
            .width(Length::Fixed(360.0))
            .height(Length::Fill)
            .into();
    };

    col = col.push(inspector_kv(s.label_title(), item.display_title(), is_rtl, p));
    col = col.push(inspector_kv(
        s.label_file(),
        item.scanned.file.name.clone(),
        is_rtl,
        p,
    ));
    col = col.push(inspector_kv(s.label_dest(), item.target_path(), is_rtl, p));
    col = col.push(inspector_kv(
        s.label_size(),
        format!(
            "{}{}",
            format_bytes(item.size_bytes()),
            if item.cross_volume { " (cross-volume)" } else { "" }
        ),
        is_rtl,
        p,
    ));

    if !item.companions.is_empty() {
        let names = item
            .companions
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        col = col.push(inspector_kv(s.label_companions(), names, is_rtl, p));
    }

    if let Some(meta) = &item.metadata {
        let mut meta_bits = Vec::new();
        if let Some(r) = meta.rating {
            meta_bits.push(format!("★ {r:.1}"));
        }
        if !meta.genres.is_empty() {
            meta_bits.push(meta.genres.join(", "));
        }
        if !meta_bits.is_empty() {
            col = col.push(inspector_kv("Metadata", meta_bits.join(" · "), is_rtl, p));
        }
    }

    if !item.warnings.is_empty() {
        col = col.push(txt_dir(item.warnings.join("\n"), is_rtl).size(12).color(p.warning));
    }

    col = col.push(
        button(
            txt(s.reveal())
                .size(12)
                .width(Length::Fill)
                .align_x(Horizontal::Center),
        )
        .style(theme::outlined_button(p))
        .padding([7, 12])
        .width(Length::Fill)
        .on_press(Message::RevealPath(PathBuf::from(&item.scanned.file.id))),
    );

    // Conflict resolution controls
    let has_conflict_choice = app.conflict_choices.contains_key(&item.id);
    if item.status == PlannedStatus::Conflict || has_conflict_choice {
        col = col.push(horizontal_rule(1));
        let mut conflict_box = column![txt_dir_bold(s.conflict_resolve_title(), is_rtl)
            .size(14)
            .color(p.error)]
        .spacing(8)
        .width(Length::Fill);
        if let Some(ex) = &item.existing_target {
            conflict_box = conflict_box.push(
                txt_dir(
                    format!(
                        "Existing: {} vs Source: {}",
                        format_bytes(ex.size),
                        format_bytes(item.scanned.file.size)
                    ),
                    is_rtl,
                )
                .size(12)
                .color(p.text_muted),
            );
        }
        conflict_box = conflict_box.push(
            row![
                button(txt(s.conflict_keep_both()).size(12))
                    .style(theme::primary_button(p))
                    .padding([7, 10])
                    .on_press(Message::SetConflictChoice(
                        item.id.clone(),
                        Some(ConflictChoice::KeepBoth)
                    )),
                button(txt(s.conflict_skip()).size(12))
                    .style(theme::outlined_button(p))
                    .padding([7, 10])
                    .on_press(Message::SetConflictChoice(
                        item.id.clone(),
                        Some(ConflictChoice::Skip)
                    )),
            ]
            .spacing(8),
        );
        if has_conflict_choice {
            conflict_box = conflict_box.push(
                button(txt(s.conflict_reset()).size(11))
                    .style(theme::outlined_button(p))
                    .padding([5, 10])
                    .on_press(Message::SetConflictChoice(item.id.clone(), None)),
            );
        }
        col = col.push(conflict_box);
    }

    // Manual edit form (F-07)
    if let Some(draft) = &app.inspector_draft {
        col = col.push(horizontal_rule(1));
        col = col.push(
            start_row(
                is_rtl,
                vec![
                    button(txt(s.label_type_movie()).size(12))
                        .style(theme::chip_button(p, !draft.is_episode))
                        .padding([6, 14])
                        .on_press(Message::DraftSetEpisode(false))
                        .into(),
                    button(txt(s.label_type_episode()).size(12))
                        .style(theme::chip_button(p, draft.is_episode))
                        .padding([6, 14])
                        .on_press(Message::DraftSetEpisode(true))
                        .into(),
                ],
            )
            .spacing(8)
            .width(Length::Fill),
        );

        col = col.push(
            txt_dir(
                if draft.is_episode {
                    s.label_series_title()
                } else {
                    s.label_title()
                },
                is_rtl,
            )
            .size(12)
            .color(p.text_muted),
        );
        col = col.push(
            text_input("", &draft.title)
                .on_input(Message::DraftTitleChanged)
                .style(theme::input_style(p))
                .padding([8, 10]),
        );

        col = col.push(txt_dir(s.label_year(), is_rtl).size(12).color(p.text_muted));
        col = col.push(
            text_input("2026", &draft.year)
                .on_input(Message::DraftYearChanged)
                .style(theme::input_style(p))
                .padding([8, 10]),
        );

        if draft.is_episode {
            col = col.push(
                row![
                    column![
                        txt_dir(s.label_season(), is_rtl).size(12).color(p.text_muted),
                        text_input("1", &draft.season)
                            .on_input(Message::DraftSeasonChanged)
                            .style(theme::input_style(p))
                            .padding([8, 10]),
                    ]
                    .width(Length::Fill)
                    .spacing(4),
                    column![
                        txt_dir(s.label_episodes(), is_rtl)
                            .size(12)
                            .color(p.text_muted),
                        text_input("1", &draft.episodes)
                            .on_input(Message::DraftEpisodesChanged)
                            .style(theme::input_style(p))
                            .padding([8, 10]),
                    ]
                    .width(Length::Fill)
                    .spacing(4),
                ]
                .spacing(8),
            );
        }

        col = col.push(
            hrow(
                is_rtl,
                vec![
                    checkbox("", draft.save_permanently)
                        .on_toggle(Message::DraftToggleSavePermanently)
                        .into(),
                    txt_dir(s.save_override_permanently(), is_rtl).size(12).into(),
                ],
            )
            .spacing(8)
            .width(Length::Fill),
        );

        let apply_btn = button(
            txt_bold(s.apply_replan())
                .size(13)
                .width(Length::Fill)
                .align_x(Horizontal::Center),
        )
        .style(theme::primary_button(p))
        .padding([9, 14])
        .width(Length::Fill);
        let apply_btn = if !draft.title.trim().is_empty() {
            apply_btn.on_press(Message::ApplyInspectorOverride)
        } else {
            apply_btn
        };
        col = col.push(apply_btn);

        if app.api_keys().has_tmdb() || app.api_keys().has_omdb() {
            let search_btn = button(
                txt(if draft.searching_metadata {
                    s.t("در حال جستجو…", "Searching…")
                } else {
                    s.search_metadata()
                })
                .size(12)
                .width(Length::Fill)
                .align_x(Horizontal::Center),
            )
            .style(theme::outlined_button(p))
            .padding([7, 12])
            .width(Length::Fill);
            let search_btn = if !draft.searching_metadata && !draft.title.trim().is_empty() {
                search_btn.on_press(Message::SearchMetadataCandidates)
            } else {
                search_btn
            };
            col = col.push(search_btn);

            if !draft.candidates.is_empty() {
                let mut cand_col = column![].spacing(4).width(Length::Fill);
                for (i, c) in draft.candidates.iter().enumerate() {
                    let yr = c.year.map(|y| format!(" ({y})")).unwrap_or_default();
                    let rt = c.rating.map(|r| format!(" ★{r:.1}")).unwrap_or_default();
                    cand_col = cand_col.push(
                        button(txt(format!("{}{yr}{rt} [{}]", c.title, c.provider)).size(12))
                            .style(theme::outlined_button(p))
                            .padding([6, 10])
                            .width(Length::Fill)
                            .on_press(Message::PickMetadataCandidate(i)),
                    );
                }
                col = col.push(cand_col);
            }
        }
    }

    col = col.push(Space::with_height(12));

    container(
        scrollable(col.padding([0, 6]))
            .id(scrollable::Id::new("inspector-scroll"))
            .height(Length::Fill),
    )
    .style(theme::card_style(p, 20.0))
    .padding(16)
    .width(Length::Fixed(360.0))
    .height(Length::Fill)
    .into()
}

fn inspector_kv<'a>(
    label: &'static str,
    value: String,
    is_rtl: bool,
    p: AtelierPalette,
) -> Element<'a, Message> {
    column![
        txt_dir(label, is_rtl).size(11).color(p.text_muted),
        txt_dir(value, is_rtl).size(13),
    ]
    .spacing(2)
    .width(Length::Fill)
    .into()
}

fn status_label(status: PlannedStatus, s: &Strings) -> &'static str {
    match status {
        PlannedStatus::Ready => s.status_ready(),
        PlannedStatus::Conflict => s.status_conflict(),
        PlannedStatus::NeedsReview => s.status_review(),
        PlannedStatus::RecentlyModified => s.status_recent(),
        PlannedStatus::AlreadyOrganized => s.status_organized(),
        PlannedStatus::Skipped => s.status_skipped(),
    }
}

fn status_color(status: PlannedStatus, p: AtelierPalette) -> Color {
    match status {
        PlannedStatus::Ready => p.success,
        PlannedStatus::Conflict => p.error,
        PlannedStatus::NeedsReview | PlannedStatus::RecentlyModified => p.warning,
        PlannedStatus::AlreadyOrganized | PlannedStatus::Skipped => p.text_muted,
    }
}
