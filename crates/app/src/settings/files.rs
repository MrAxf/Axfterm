//! Sección Archivos: qué muestra el explorador y reglas de apertura, propias
//! (en tarjetas ordenables) e integradas (plegadas, de solo lectura).

use axf_config::FileRule;
use axf_ui::components::{Button, ControlSize, Icon, IconButton, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
};
use axf_ui::{icons, theme};

use super::catalog::Setting;
use super::draft::SettingsSection;
use super::draft::changes::{ListKind, Target};
use super::items::Item;
use super::rows::{card, group_header};
use super::{SettingsView, chips};

impl SettingsView {
    /// Añade a la exclusión lo escrito en su campo.
    pub(super) fn commit_exclude(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let patterns = chips::take(&self.exclude_input, window, cx);
        if !patterns.is_empty() {
            self.draft.add_files_exclude(patterns);
            cx.notify();
        }
    }

    pub(super) fn render_files(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let mut body = self.render_groups(SettingsSection::Files, window, cx);
        body.push(self.render_own_rules(window, cx));
        body.push(self.render_builtin_rules(cx));
        body
    }

    fn render_own_rules(&mut self, window: &Window, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let rules = self.draft.config().files.rules.clone();
        let count = rules.len();
        let mut cards: Vec<AnyElement> = self
            .render_new_item(ListKind::Rules, window, cx)
            .into_iter()
            .collect();
        for (index, rule) in rules.iter().enumerate() {
            let changed = !self.draft.base().files.rules.contains(rule);
            let item = Item {
                kind: ListKind::Rules,
                id: rule.id.clone(),
                index,
                count,
                title: rule.name.clone().into(),
                icon: icons::FILE,
                is_default: false,
                body: rule_body(rule, changed, cx),
            };
            cards.push(self.item_card(item, window, cx));
        }
        let list = if cards.is_empty() {
            let empty = div()
                .px(metrics.spacing_md())
                .py(metrics.spacing_sm())
                .text_size(metrics.text_sm())
                .text_color(ui.subtle)
                .child("Aún no hay reglas propias. Crea una o copia una integrada.")
                .into_any_element();
            card(vec![empty], cx)
        } else {
            self.item_list("settings-rules", cards, cx)
        };
        let new = Button::new("settings-rule-new", "Nueva regla")
            .xsmall()
            .secondary()
            .icon(icons::PLUS)
            .disabled(self.editor.is_some())
            .on_click(cx.listener(|this, _, window, cx| {
                this.open_rule_editor(None, window, cx);
            }))
            .into_any_element();
        div()
            .child(group_header(
                "Reglas propias · gana la primera que coincide",
                [new],
                cx,
            ))
            .child(list)
            .into_any_element()
    }

    fn render_builtin_rules(&self, cx: &mut Context<'_, Self>) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let rules = axf_files::builtin_rules();
        let enabled = self.draft.config().files.builtin_rules;
        let open = self.builtin_open;
        let target = Target::Setting("files.builtin_rules");
        let mut header = self
            .anchored(div().id("settings-row-files.builtin_rules"), &target)
            .relative()
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.spacing_xs())
            .pb(metrics.spacing_xs())
            .children(self.flash_layer(&target, cx))
            .child(
                div()
                    .id("settings-builtin-fold")
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .min_h(metrics.control_height_xs())
                    .text_size(metrics.text_xs())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ui.subtle)
                    .hover(|this| this.text_color(ui.text))
                    .cursor_pointer()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.builtin_open = !this.builtin_open;
                        cx.notify();
                    }))
                    .child(
                        Icon::new(if open {
                            icons::CHEVRON_DOWN
                        } else {
                            icons::CHEVRON_RIGHT
                        })
                        .size(IconSize::Xs)
                        .color(ui.subtle),
                    )
                    .child(format!("Reglas integradas · {}", rules.len())),
            );
        if let Some(setting) = Setting::find("files.builtin_rules") {
            header = header
                .children(self.setting_undo(setting, cx))
                .child(self.control(setting, cx));
        }
        div()
            .child(header)
            .when(open, |this| {
                let cards: Vec<AnyElement> = rules
                    .iter()
                    .map(|rule| self.builtin_card(rule, enabled, cx))
                    .collect();
                this.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(metrics.spacing_xs())
                        .children(cards),
                )
            })
            .into_any_element()
    }

    fn builtin_card(
        &self,
        rule: &FileRule,
        enabled: bool,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let target = Target::Builtin(rule.id.clone());
        let copy = rule.clone();
        self.anchored(
            div().id(SharedString::from(format!("settings-builtin-{}", rule.id))),
            &target,
        )
        .relative()
        .flex()
        .items_center()
        .gap(metrics.spacing_sm())
        .pl(metrics.spacing_md())
        .pr(metrics.spacing_sm())
        .py(metrics.spacing_xs())
        .rounded(metrics.radius_lg())
        .bg(ui.background.opacity(0.55))
        .border_1()
        .border_color(ui.divider)
        .when(!enabled, |this| this.opacity(0.5))
        .children(self.flash_layer(&target, cx))
        .child(rule_body(rule, false, cx))
        .child(
            IconButton::new(
                format!("settings-builtin-copy-{}", rule.id),
                icons::DUPLICATE,
            )
            .size(ControlSize::Xs)
            .tooltip("Copiar a reglas propias")
            .aria_label("Copiar a reglas propias")
            .on_click(cx.listener(move |this, _, window, cx| {
                match this.draft.copy_rule(&copy, " (personalizada)") {
                    Ok(id) => this.highlight(Target::Rule(id), window, cx),
                    Err(message) => this.report(Err(message), cx),
                }
            })),
        )
        .into_any_element()
    }
}

/// Nombre y patrones en una línea; debajo, las acciones.
fn rule_body(rule: &FileRule, changed: bool, cx: &Context<'_, SettingsView>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    let actions: Vec<&str> = rule
        .actions
        .iter()
        .map(|action| action.label.as_str())
        .collect();
    let line = || {
        div()
            .min_w_0()
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
    };
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(metrics.spacing_sm())
                .child(
                    div()
                        .flex_shrink_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(rule.name.clone()),
                )
                .when(changed, |this| this.child(SettingsView::changed_dot(cx)))
                .child(
                    line()
                        .flex_1()
                        .font_family(theme::state(cx).fonts.mono.clone())
                        .text_size(metrics.text_xs())
                        .text_color(ui.subtle)
                        .child(rule.patterns.join(", ")),
                ),
        )
        .child(
            line()
                .text_size(metrics.text_xs())
                .text_color(ui.muted)
                .child(actions.join(" · ")),
        )
        .into_any_element()
}
