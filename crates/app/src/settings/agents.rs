//! Sección Agentes: los que se detectan y sus grupos de ajustes.

use axf_agents::AgentRegistry;
use axf_ui::components::{Icon, IconSize};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, Context, IntoElement, ParentElement as _, Styled as _, Window, div,
};
use axf_ui::theme;

use super::SettingsView;
use super::draft::SettingsSection;
use crate::icon_ids;

impl SettingsView {
    pub(super) fn render_agents(
        &mut self,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Vec<AnyElement> {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let enabled = self.draft.config().agents.enabled;
        let registry = AgentRegistry::default();
        let known = div()
            .flex()
            .flex_wrap()
            .gap(metrics.spacing_xs())
            .when(!enabled, |this| this.opacity(0.45))
            .children(registry.specs().iter().map(|spec| {
                let icon = icon_ids::agent(&spec.icon);
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_sm())
                    .h(metrics.control_height_sm())
                    .px(metrics.spacing_md())
                    .rounded(metrics.radius_full())
                    .border_1()
                    .border_color(ui.divider)
                    .text_size(metrics.text_sm())
                    .text_color(ui.muted)
                    .child(
                        Icon::new(icon)
                            .size(IconSize::Sm)
                            .color(axf_ui::brand::icon_color(icon, ui.muted)),
                    )
                    .child(spec.label.clone())
            }))
            .into_any_element();
        let mut body = vec![known];
        body.extend(self.render_groups(SettingsSection::Agents, window, cx));
        body
    }
}
