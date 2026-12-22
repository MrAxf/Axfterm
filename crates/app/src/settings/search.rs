//! Búsqueda en todos los ajustes: opciones, perfiles, atajos y reglas. Sin
//! distinguir mayúsculas ni tildes; Enter lleva a la fila.

use std::ops::Range;

use axf_ui::components::{Button, EmptyState, Kbd};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, HighlightStyle, InteractiveElement as _, IntoElement, ParentElement as _,
    ScrollAnchor, StatefulInteractiveElement as _, Styled as _, StyledText, Window, div,
};
use axf_ui::{icons, theme};

use super::SettingsView;
use super::catalog::{Control, SETTINGS, Setting};
use super::draft::changes::Target;
use super::draft::{SettingsDraft, SettingsSection};
use super::fields::active_fill;
use super::rows::group;
use crate::actions::REGISTRY;
use crate::fuzzy::fold_text;

/// `true` si `text` contiene todas las palabras de `query`.
pub(super) fn contains_all(text: &str, query: &str) -> bool {
    let text = fold_text(text);
    fold_text(query)
        .split_whitespace()
        .all(|word| text.contains(word))
}

/// Tramo (en bytes) de la primera palabra buscada dentro de `text`.
fn mark(text: &str, query: &str) -> Option<Range<usize>> {
    let query = fold_text(query);
    let word = query.split_whitespace().next()?;
    let folded = fold_text(text);
    let start = folded[..folded.find(word)?].chars().count();
    let end = start + word.chars().count();
    // Plegar conserva los caracteres uno a uno, no los bytes.
    let byte = |index: usize| {
        text.char_indices()
            .nth(index)
            .map_or(text.len(), |(byte, _)| byte)
    };
    Some(byte(start)..byte(end))
}

/// Un resultado.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Hit {
    section: SettingsSection,
    target: Target,
    label: String,
    help: String,
    value: String,
}

/// Grupo y ayuda de un ajuste («Cursor · Mientras…»): el nombre a secas
/// («Forma», «Tamaño») no basta fuera de su sección.
fn place(setting: &Setting) -> String {
    let detail = if setting.help.is_empty() {
        setting.key
    } else {
        setting.help
    };
    match setting.group() {
        Some(group) => format!("{group} · {detail}"),
        None => detail.to_owned(),
    }
}

/// Resultados, por orden de sección.
fn hits(query: &str, draft: &SettingsDraft) -> Vec<Hit> {
    if query.trim().is_empty() {
        return Vec::new();
    }
    let config = draft.config();
    let mut out: Vec<Hit> = Vec::new();
    for setting in SETTINGS {
        let haystack = format!(
            "{} {} {} {} {}",
            setting.label,
            setting.help,
            setting.group().unwrap_or_default(),
            setting.section.label(),
            setting.key
        );
        if contains_all(&haystack, query) {
            out.push(Hit {
                section: setting.section,
                target: Target::Setting(setting.key),
                label: setting.label.into(),
                help: place(setting),
                value: match setting.control {
                    Control::Variant => String::new(),
                    _ => (setting.show)(config),
                },
            });
        }
    }
    for profile in &config.profiles {
        let detail = match &profile.ssh {
            Some(target) => target.label(),
            None => profile.command.clone(),
        };
        if contains_all(&format!("{} {detail} perfil", profile.name), query) {
            out.push(Hit {
                section: SettingsSection::Profiles,
                target: Target::Profile(profile.id.to_string()),
                label: profile.name.clone(),
                help: detail,
                value: String::new(),
            });
        }
    }
    let keymap = draft.keymap();
    for spec in REGISTRY.iter().filter(|spec| spec.available()) {
        let keys = keymap
            .display_for(spec.id)
            .unwrap_or_else(|| "Sin atajo".into());
        if contains_all(&format!("{} {} {keys} atajo", spec.label, spec.id), query) {
            out.push(Hit {
                section: SettingsSection::Shortcuts,
                target: Target::Shortcut(spec.id),
                label: spec.label.into(),
                help: spec.id.into(),
                value: keys,
            });
        }
    }
    let builtin = axf_files::builtin_rules();
    let own = config.files.rules.iter().map(|rule| (rule, false));
    for (rule, builtin) in own.chain(builtin.iter().map(|rule| (rule, true))) {
        let patterns = rule.patterns.join(", ");
        if contains_all(&format!("{} {patterns} regla", rule.name), query) {
            let (target, value) = if builtin {
                (Target::Builtin(rule.id.clone()), "Integrada")
            } else {
                (Target::Rule(rule.id.clone()), "Regla propia")
            };
            out.push(Hit {
                section: SettingsSection::Files,
                target,
                label: rule.name.clone(),
                help: patterns,
                value: value.into(),
            });
        }
    }
    out.sort_by_key(|hit| hit.section.index());
    out
}

impl SettingsView {
    fn hits(&self, cx: &Context<'_, Self>) -> Vec<Hit> {
        hits(&self.query.read(cx).value(), &self.draft)
    }

    /// Cambia el resultado elegido y lo deja a la vista.
    pub(super) fn move_hit(
        &mut self,
        delta: isize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        let count = self.hits(cx).len();
        if count == 0 {
            return;
        }
        self.hit = (self.hit as isize + delta).rem_euclid(count as isize) as usize;
        self.anchor = ScrollAnchor::for_handle(self.scroll.clone());
        self.reveal_when_painted(window, cx);
        cx.notify();
    }

    pub(super) fn open_hit(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) {
        if let Some(hit) = self.hits(cx).into_iter().nth(index) {
            self.go_to(hit.section, Some(hit.target), window, cx);
        }
    }

    pub(super) fn render_search(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let query = self.query.read(cx).value().to_string();
        let hits = self.hits(cx);
        if hits.is_empty() {
            return EmptyState::new(
                icons::SEARCH,
                format!("Nada coincide con «{}»", query.trim()),
                "Hay opciones que solo están en config.toml.",
            )
            .ring()
            .action(
                Button::new("settings-search-config", "Abrir config.toml")
                    .small()
                    .secondary()
                    .icon(icons::EXTERNAL_LINK)
                    .on_click(cx.listener(|this, _, _, cx| this.open_config(cx))),
            )
            .into_any_element();
        }
        self.hit = self.hit.min(hits.len() - 1);
        let mut groups: Vec<(SettingsSection, Vec<AnyElement>)> = Vec::new();
        for (index, hit) in hits.iter().enumerate() {
            let row = self.render_hit(index, hit, &query, cx);
            match groups.last_mut() {
                Some((section, rows)) if *section == hit.section => rows.push(row),
                _ => groups.push((hit.section, vec![row])),
            }
        }
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_md())
            .children(
                groups
                    .into_iter()
                    .map(|(section, rows)| group(section.label(), None, rows, cx)),
            )
            .into_any_element()
    }

    fn render_hit(
        &self,
        index: usize,
        hit: &Hit,
        query: &str,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let on = index == self.hit;
        let label = StyledText::new(hit.label.clone()).with_highlights(
            mark(&hit.label, query).map(|range| {
                let style = HighlightStyle {
                    background_color: Some(ui.search_match),
                    ..HighlightStyle::default()
                };
                (range, style)
            }),
        );
        let line = || {
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
        };
        div()
            .id(("settings-hit", index))
            .anchor_scroll(on.then(|| self.anchor.clone()))
            .flex()
            .items_center()
            .gap(metrics.spacing_md())
            .px(metrics.spacing_md())
            .py(metrics.spacing_sm())
            .rounded(metrics.radius_md())
            .border_1()
            .cursor_pointer()
            .map(|this| {
                if on {
                    this.bg(active_fill(ui))
                        .border_color(ui.accent_muted)
                        .shadow(vec![metrics.focus_glow(ui.glow)])
                } else {
                    this.border_color(ui.border.opacity(0.0))
                        .hover(|this| this.bg(ui.ghost_hover))
                }
            })
            .on_click(cx.listener(move |this, _, window, cx| this.open_hit(index, window, cx)))
            .child(
                div().flex_1().min_w_0().child(line().child(label)).child(
                    line()
                        .text_size(metrics.text_xs())
                        .text_color(ui.subtle)
                        .child(hit.help.clone()),
                ),
            )
            .child(
                line()
                    .max_w(metrics.settings_slider_width())
                    .text_size(metrics.text_sm())
                    .text_color(ui.muted)
                    .child(hit.value.clone()),
            )
            .when(on, |this| this.child(Kbd::new("Enter")))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_config::Config;

    fn find(query: &str) -> Vec<Hit> {
        hits(query, &SettingsDraft::new(Config::default(), None))
    }

    #[test]
    fn accents_and_word_order_do_not_matter() {
        let hits = find("CURSOR parpadeo");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].target, Target::Setting("terminal.cursor_blink"));
        assert!(!find("imagenes").is_empty());
    }

    #[test]
    fn settings_shortcuts_and_rules_are_all_found() {
        let sections: Vec<_> = find("docker").iter().map(|hit| hit.section).collect();
        assert!(sections.contains(&SettingsSection::Files));
        let hits = find("ctrl+shift+t");
        assert!(
            hits.iter()
                .any(|hit| hit.target == Target::Shortcut("tab.new"))
        );
        assert!(find("   ").is_empty());
        assert!(find("zzzz").is_empty());
    }

    #[test]
    fn results_follow_the_rail() {
        let order: Vec<usize> = find("a").iter().map(|hit| hit.section.index()).collect();
        assert!(order.is_sorted());
    }

    #[test]
    fn marks_are_byte_ranges_of_the_original() {
        let text = "Imágenes";
        assert_eq!(mark(text, "gen").map(|range| &text[range]), Some("gen"));
        assert_eq!(mark(text, "imag").map(|range| &text[range]), Some("Imág"));
        assert_eq!(mark(text, "xyz"), None);
    }
}
