//! Piezas pequeñas que comparten la lista de cambios, el grafo y la tarjeta
//! de un commit: colores de estado, letra en píldora y líneas `+/−`. Las
//! genéricas vienen de `right_dock::parts`.

use axf_git::{Badge, LineStat};
use axf_ui::components::text_tooltip;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, App, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, div,
};
use axf_ui::theme;
use axf_ui::theme::UiTokens;

pub(super) use crate::right_dock::parts::{count, small_button, tag, well};

/// Color de una decoración git (también lo usa el explorador).
pub(crate) fn badge_color(badge: Badge, ui: &UiTokens) -> Hsla {
    match badge {
        Badge::Untracked | Badge::Added => ui.git_added,
        Badge::Modified | Badge::Renamed => ui.git_modified,
        Badge::Deleted => ui.git_deleted,
        Badge::Conflict => ui.git_conflict,
    }
}

/// Letra de estado en una píldora de su color, con el nombre en el tooltip.
pub(super) fn badge_letter(id: String, badge: Badge, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let color = badge_color(badge, &theme::tokens(cx));
    div()
        .id(SharedString::from(id))
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .min_w(metrics.icon_md())
        .h(metrics.icon_md())
        .px(metrics.spacing_xxs())
        .ml(metrics.spacing_xs())
        .rounded(metrics.radius_sm())
        .bg(color.opacity(0.14))
        .text_color(color)
        .text_size(metrics.palette_meta_size())
        .font_weight(FontWeight::BOLD)
        .font_family(theme::state(cx).fonts.mono.clone())
        .tooltip(text_tooltip(badge.label()))
        .child(badge.letter())
        .into_any_element()
}

/// Texto `+N` y `−M` de unas líneas; las partes a cero se omiten.
pub(super) fn stat_texts(stat: LineStat) -> (Option<String>, Option<String>) {
    (
        (stat.added > 0).then(|| format!("+{}", stat.added)),
        (stat.removed > 0).then(|| format!("−{}", stat.removed)),
    )
}

/// `+N −M` en sus colores (nada si no hay líneas).
pub(super) fn line_stat(stat: LineStat, cx: &App) -> Option<Div> {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let (added, removed) = stat_texts(stat);
    if added.is_none() && removed.is_none() {
        return None;
    }
    Some(
        div()
            .flex()
            .flex_shrink_0()
            .gap(metrics.spacing_xs())
            .text_size(metrics.palette_meta_size())
            .when_some(added, |this, text| {
                this.child(div().text_color(ui.git_added).child(text))
            })
            .when_some(removed, |this, text| {
                this.child(div().text_color(ui.git_deleted).child(text))
            }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn line_stats_use_true_minus_and_skip_zeros() {
        let texts = |added, removed| stat_texts(LineStat { added, removed });
        assert_eq!(texts(3, 1), (Some("+3".to_owned()), Some("−1".to_owned())));
        assert_eq!(texts(0, 2), (None, Some("−2".to_owned())));
        assert_eq!(texts(0, 0), (None, None));
    }
}
