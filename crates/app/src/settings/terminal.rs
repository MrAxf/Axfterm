//! Sección Terminal: fuente, ligaduras, tamaño, interlineado, historial, cursor,
//! enlaces clicables e imágenes en línea.

use axf_ui::components::{SelectField, SwitchField};
use axf_ui::gpui::{AnyElement, Context, IntoElement, ParentElement as _, Styled as _, div};

use super::SettingsView;
use super::controls::{hint, row, section_title, slider};

impl SettingsView {
    pub(super) fn render_terminal(&mut self, cx: &mut Context<'_, Self>) -> AnyElement {
        let config = self.draft.config().clone();
        let default_profile = config
            .default_profile()
            .map_or_else(String::new, |profile| profile.name.clone());
        let view = cx.entity().downgrade();
        let blink = SwitchField::new("settings-cursor-blink")
            .checked(config.terminal.cursor_blink)
            .label("Parpadeo del cursor")
            .on_click(move |checked, _, cx| {
                view.update(cx, |this, cx| {
                    this.draft.set_cursor_blink(*checked);
                    this.preview(cx);
                    cx.notify();
                })
                .ok();
            });
        let view = cx.entity().downgrade();
        let ligatures = SwitchField::new("settings-font-ligatures")
            .checked(config.terminal.font_ligatures)
            .label("Ligaduras (=> != ->)")
            .on_click(move |checked, _, cx| {
                view.update(cx, |this, cx| {
                    this.draft.set_font_ligatures(*checked);
                    this.preview(cx);
                    cx.notify();
                })
                .ok();
            });
        let view = cx.entity().downgrade();
        let images = SwitchField::new("settings-inline-images")
            .checked(config.terminal.inline_images)
            .label("Mostrar imágenes (kitty graphics y Sixel)")
            .on_click(move |checked, _, cx| {
                view.update(cx, |this, cx| {
                    this.draft.set_inline_images(*checked);
                    cx.notify();
                })
                .ok();
            });
        let view = cx.entity().downgrade();
        let link_paths = SwitchField::new("settings-link-paths")
            .checked(config.terminal.link_paths)
            .label("Rutas clicables además de URLs")
            .on_click(move |checked, _, cx| {
                view.update(cx, |this, cx| {
                    this.draft.set_link_paths(*checked);
                    cx.notify();
                })
                .ok();
            });
        let view = cx.entity().downgrade();
        let link_ctrl = SwitchField::new("settings-link-require-ctrl")
            .checked(config.terminal.link_require_ctrl)
            .label("Exigir Ctrl para abrir con el ratón")
            .on_click(move |checked, _, cx| {
                view.update(cx, |this, cx| {
                    this.draft.set_link_require_ctrl(*checked);
                    cx.notify();
                })
                .ok();
            });
        div()
            .flex()
            .flex_col()
            .child(section_title(
                "Terminal",
                "Tipografía y comportamiento de todas las terminales.",
                cx,
            ))
            .child(row(
                "Fuente",
                Some("Monoespaciada; los glifos que falten salen de la cadena de respaldo."),
                SelectField::new(&self.term_font)
                    .full_width()
                    .accessibility_label("Fuente de la terminal"),
                cx,
            ))
            .child(row(
                "Ligaduras",
                Some("Si la fuente las trae. Más features en font_features de config.toml."),
                ligatures,
                cx,
            ))
            .child(row(
                "Tamaño",
                None,
                slider(
                    &self.sliders.term_size,
                    "Tamaño de la fuente de la terminal",
                    format!("{} px", config.terminal.font_size),
                    cx,
                ),
                cx,
            ))
            .child(row(
                "Interlineado",
                None,
                slider(
                    &self.sliders.line_height,
                    "Interlineado",
                    format!("{:.2}×", config.terminal.line_height),
                    cx,
                ),
                cx,
            ))
            .child(row(
                "Historial",
                Some("Líneas por terminal. Solo afecta a terminales nuevas."),
                slider(
                    &self.sliders.scrollback,
                    "Líneas de historial",
                    format!("{}", config.terminal.scrollback_lines),
                    cx,
                ),
                cx,
            ))
            .child(row("Cursor", None, blink, cx))
            .child(row(
                "Enlaces",
                Some(
                    "src/main.rs:42, C:\\x\\y.txt… Ctrl+Mayús+clic revela; Ctrl+Shift+L etiqueta los enlaces visibles.",
                ),
                div()
                    .flex()
                    .flex_col()
                    .gap(axf_ui::theme::metrics(cx).spacing_xs())
                    .child(link_paths)
                    .child(link_ctrl),
                cx,
            ))
            .child(row(
                "Imágenes",
                Some("Para yazi, chafa, icat… Solo afecta a terminales nuevas."),
                images,
                cx,
            ))
            .child(row(
                "Memoria de imágenes",
                Some("Máximo por terminal; las que ya no se ven se liberan antes."),
                slider(
                    &self.sliders.image_memory,
                    "Memoria máxima de imágenes por terminal",
                    format!("{} MiB", config.terminal.image_memory_mb),
                    cx,
                ),
                cx,
            ))
            .child(hint(
                format!(
                    "Perfil predeterminado: {default_profile}. Se cambia en la sección Perfiles."
                ),
                cx,
            ))
            .into_any_element()
    }
}
