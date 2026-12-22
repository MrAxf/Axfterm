//! Tests de las métricas derivadas.

use super::*;

#[test]
fn every_size_derives_from_the_base() {
    let small = UiMetrics::scaled(12.0, 1.0, 1.0);
    let large = UiMetrics::scaled(18.0, 1.0, 1.0);
    assert!(large.tab_height() > small.tab_height());
    assert!(large.icon_md() > small.icon_md());
    assert!(large.spacing_lg() > small.spacing_lg());
    assert_eq!(small.radius_sm(), px(3.0));
    assert_eq!(small.icon_md(), px(10.5));
}

#[test]
fn the_title_bar_uses_os_sizes_not_the_font() {
    let small = UiMetrics::scaled(11.0, 1.0, 1.0);
    let large = UiMetrics::scaled(24.0, 2.0, 2.0);
    assert_eq!(small.titlebar_height(), px(32.0));
    assert_eq!(large.titlebar_height(), px(32.0));
    assert_eq!(small.titlebar_control_width(), px(46.0));
    assert_eq!(large.titlebar_control_width(), px(46.0));
    assert_eq!(small.titlebar_font_size(), px(12.0));
    assert_eq!(large.titlebar_font_size(), px(12.0));
    assert_eq!(small.titlebar_button(), px(24.0));
    assert_eq!(large.titlebar_button(), px(24.0));
    assert_eq!(small.titlebar_padding(), px(8.0));
    assert_eq!(large.titlebar_padding(), px(8.0));
    assert_eq!(small.titlebar_gap(), px(8.0));
    assert_eq!(large.titlebar_gap(), px(8.0));
    assert_eq!(small.titlebar_control_icon(), px(10.0));
    assert_eq!(large.titlebar_control_icon(), px(10.0));
    assert_eq!(small.titlebar_title_max(), px(480.0));
    assert_eq!(large.titlebar_title_max(), px(480.0));
    assert_eq!(small.titlebar_traffic_lights_width(), px(72.0));
    assert_eq!(large.titlebar_traffic_lights_width(), px(72.0));
    assert!(small.titlebar_button() <= small.titlebar_height());
}

#[test]
fn control_sizes_follow_the_gpui_kit_rem_scale() {
    let metrics = UiMetrics::scaled(14.0, 1.0, 1.0);
    assert_eq!(metrics.control_height_xs(), px(17.5));
    assert_eq!(metrics.control_height_sm(), px(21.0));
    assert_eq!(metrics.control_height_md(), px(28.0));
    assert_eq!(metrics.control_icon_xs(), px(10.5));
    assert_eq!(metrics.control_icon_sm(), px(12.25));
    assert_eq!(metrics.control_icon_md(), px(14.0));
    assert_eq!(metrics.control_padding_md(), px(8.75));
    assert_eq!(metrics.control_icon_gap_sm(), px(3.5));
    assert_eq!(metrics.control_icon_gap_md(), px(7.0));

    let scaled = UiMetrics::scaled(20.0, 1.25, 1.0);
    assert_eq!(scaled.control_height_sm(), px(20.0 * 1.25 * 1.5));
    assert_eq!(scaled.control_height_md(), px(20.0 * 1.25 * 2.0));
    assert_eq!(scaled.control_icon_gap_sm(), px(20.0 * 1.25 * 0.25));
    assert_eq!(scaled.control_icon_gap_md(), px(20.0 * 1.25 * 0.5));
    assert_eq!(scaled.sidebar_width(240.0), px(240.0 * 20.0 * 1.25 / 14.0));
}

#[test]
fn tab_widths_compress_from_a_fixed_max_to_a_min() {
    let metrics = UiMetrics::scaled(12.0, 1.0, 1.0);
    assert_eq!(metrics.tab_width(), px(16.0 * 12.0));
    assert_eq!(metrics.tab_min_width(), px(6.0 * 12.0));
    assert!(metrics.tab_width() > metrics.tab_min_width());

    let large = UiMetrics::scaled(18.0, 1.0, 1.0);
    assert!(large.tab_width() > metrics.tab_width());
    assert!(large.tab_min_width() > metrics.tab_min_width());
    assert_eq!(metrics.tab_icon(), px(12.0));
    assert!(large.tab_icon() > metrics.tab_icon());
    assert_eq!(metrics.tab_drop_edge_ratio(), 0.25);
    assert!(metrics.tab_insert_width() >= metrics.hairline());
    assert_eq!(metrics.toast_width(), px(26.0 * 12.0));
    assert!(metrics.toast_peek() > px(0.0));
    assert!(metrics.notice_icon(false) > metrics.notice_icon(true));
    assert!(metrics.toast_life() >= metrics.hairline());
    assert!(large.toast_width() > metrics.toast_width());
}

#[test]
fn sidebar_rows_scale_with_the_base_font() {
    let small = UiMetrics::scaled(12.0, 1.0, 1.0);
    assert_eq!(small.sidebar_tab_height(), px(36.0));
    assert_eq!(small.sidebar_tab_icon(), px(18.0));
    assert_eq!(small.sidebar_icon_lane(), px(21.0));
    assert_eq!(small.sidebar_actions_compact_width(), px(288.0));

    let large = UiMetrics::scaled(18.0, 1.0, 1.0);
    assert!(large.sidebar_tab_height() > small.sidebar_tab_height());
    assert!(large.sidebar_tab_icon() > small.sidebar_tab_icon());
    assert!(large.sidebar_icon_lane() > small.sidebar_icon_lane());
    assert!(large.sidebar_actions_compact_width() > small.sidebar_actions_compact_width());
}

#[test]
fn theme_cards_use_available_width_and_shrink_to_fit() {
    let metrics = UiMetrics::scaled(14.0, 1.0, 1.0);
    let gap = metrics.spacing_sm();
    let wide = px(600.0);
    let wide_card = metrics.settings_theme_card_width(wide);
    assert!(wide_card * 3.0 + gap * 2.0 <= wide);
    assert!(wide_card * 4.0 > wide, "tres por fila");

    let compact = px(420.0);
    let compact_card = metrics.settings_theme_card_width(compact);
    assert!(compact_card * 2.0 + gap <= compact);
    assert!(compact_card * 3.0 > compact, "dos por fila");

    let narrow = px(120.0);
    assert_eq!(metrics.settings_theme_card_width(narrow), narrow);
}

#[test]
fn palette_scales_and_fits_the_viewport() {
    let small = UiMetrics::scaled(12.0, 1.0, 1.0);
    let large = UiMetrics::scaled(16.0, 2.0, 1.0);

    assert!(large.palette_width() > small.palette_width());
    assert!(large.palette_icon_lane() > small.palette_icon_lane());
    assert!(large.palette_label_size() > small.palette_label_size());
    assert!(large.palette_detail_size() > small.palette_detail_size());

    let list = small.palette_list_max_height(px(560.0), false);
    assert!(list > px(0.0));
    assert!(list <= small.font_size * 30.0);

    let zoomed = large.palette_list_max_height(px(560.0), true);
    assert!(zoomed >= large.font_size * 3.0);
    assert!(zoomed <= px(560.0));
}

#[test]
fn scale_multiplies_the_base_and_is_clamped() {
    let normal = UiMetrics::scaled(14.0, 1.0, 1.0);
    let double = UiMetrics::scaled(14.0, 2.0, 1.0);
    assert_eq!(f32::from(double.font_size), 28.0);
    assert_eq!(
        f32::from(double.font_size),
        2.0 * f32::from(normal.font_size)
    );
    let clamped = UiMetrics::scaled(14.0, 9.0, 1.0);
    assert_eq!(f32::from(clamped.font_size), 28.0);
}

#[test]
fn display_scale_rounds_hairlines_to_physical_pixels() {
    let hidpi = UiMetrics::scaled(14.0, 1.0, 1.5);
    assert_eq!(hidpi.hairline(), px(4.0 / 3.0));
    let normal = UiMetrics::scaled(14.0, 1.0, 1.0);
    assert_eq!(normal.hairline(), px(1.0));
}

#[test]
fn invalid_display_scale_falls_back_to_one() {
    let metrics = UiMetrics::scaled(14.0, 1.0, 0.0);
    assert_eq!(metrics.display_scale, 1.0);
    let metrics = UiMetrics::scaled(14.0, 1.0, f32::NAN);
    assert_eq!(metrics.display_scale, 1.0);
}

#[test]
fn compact_component_sizes_scale_with_the_base() {
    let small = UiMetrics::scaled(12.0, 1.0, 1.0);
    let large = UiMetrics::scaled(18.0, 1.0, 1.0);
    assert!(large.status_dot() > small.status_dot());
    assert!(large.list_indent() > small.list_indent());
    let (track_w, track_h) = small.switch_track();
    assert!(track_w > track_h);
    assert!(small.switch_inset() * 2.0 < track_h);
}

#[test]
fn elevation_and_layers_scale_with_the_font() {
    let small = UiMetrics::scaled(12.0, 1.0, 1.0);
    let large = UiMetrics::scaled(18.0, 1.0, 1.0);
    let color = crate::gpui::black();
    let blur = |metrics: UiMetrics| metrics.elevation_overlay(color)[1].blur_radius;
    assert!(blur(large) > blur(small));
    assert!(large.canvas_gap() > small.canvas_gap());
    assert!(large.statusbar_height() > small.statusbar_height());
    assert!(small.selection_bar() >= small.hairline());
    assert!(small.scrollbar_width(true) > small.scrollbar_width(false));
    assert!(small.motion_fast() < small.motion_base());
    assert!(small.sidebar_card_height() > small.row_height());
}

#[test]
fn rails_and_cards_scale_with_the_font() {
    let small = UiMetrics::scaled(12.0, 1.0, 1.0);
    let large = UiMetrics::scaled(18.0, 1.0, 1.0);
    assert!(large.rail_width() > small.rail_width());
    assert!(small.rail_width() > small.rail_button());
    assert!(large.sidebar_card_height() > small.sidebar_card_height());
    assert!(small.notifications_max_height(px(2000.0)) <= px(12.0 * 32.0));
    assert!(small.notifications_max_height(px(10.0)) >= small.control_height_md() * 3.0);
}

#[test]
fn the_step_badge_leaves_the_same_gap_above_and_below() {
    for scale in [1.0_f32, 1.25, 1.5, 1.75, 2.0] {
        for font in [11.0_f32, 12.0, 13.0, 15.0, 17.0, 20.0] {
            let metrics = UiMetrics::scaled(font, 1.0, scale);
            let (pill, badge) = metrics.step_pill();
            let pill = f32::from(pill) * scale;
            let badge = f32::from(badge) * scale;
            let border = scale.round().max(1.0);
            for value in [pill, badge] {
                assert!(
                    (value - value.round()).abs() < 1e-3,
                    "{font}@{scale}: {value}"
                );
            }
            let gap = pill - badge - 2.0 * border;
            assert!(
                gap > 0.0 && (gap / 2.0).fract().abs() < 1e-3,
                "{font}@{scale}: {gap}"
            );
        }
    }
}

#[test]
fn the_status_dot_sits_centred_on_the_physical_grid() {
    for font in [11.0, 12.0, 13.0, 14.0, 15.0, 17.0, 20.0] {
        for display in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let metrics = UiMetrics::scaled(font, 1.0, display);
            let (lane, dot) = metrics.status_dot_lane();
            let lane = f32::from(lane) * display;
            let dot = f32::from(dot) * display;
            assert!(
                (lane - lane.round()).abs() < 1e-3,
                "carril {lane} ({font}, {display})"
            );
            assert!(
                (dot - dot.round()).abs() < 1e-3,
                "punto {dot} ({font}, {display})"
            );
            assert_eq!((lane.round() - dot.round()) % 2.0, 0.0);
            assert!(dot < lane);
        }
    }
}
