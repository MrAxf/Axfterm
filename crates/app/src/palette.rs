//! Paleta de comandos: un solo campo para saltar a una terminal, ejecutar una
//! acción, abrir un agente o un perfil, o cambiar de tema.

use axf_agents::AgentKind;
use axf_config::ProfileId;
use axf_ui::components::{
    ControlSize, Icon, IconSize, Kbd, ProfileIcon, ProfileIconSource, SectionHeader, StatusDot,
    SurfaceExt as _, TabStatus, TextField,
};
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    AnyElement, AppContext as _, ClickEvent, Context, Entity, EventEmitter, FocusHandle, Focusable,
    FontWeight, HighlightStyle, InteractiveElement as _, IntoElement, MouseMoveEvent,
    ParentElement as _, Render, ScrollHandle, SharedString, StatefulInteractiveElement as _,
    Styled as _, StyledText, Window, div,
};
use axf_ui::{brand, icons, theme};
use axf_workspace::TabId;

use crate::actions::{self, ActionSpec, PALETTE_CONTEXT, palette as nav};
use crate::fuzzy;
use crate::keymap::ActiveKeymap;
use crate::model::AppModel;
use crate::tab_info;

/// Máximo de resultados visibles con consulta. Sin consulta se listan todos,
/// agrupados por sección.
const MAX_RESULTS: usize = 40;

/// Índices de `scored` (ya ordenado) que se muestran: todos sin consulta y
/// los [`MAX_RESULTS`] mejores con ella.
fn visible_indices(scored: &[(i32, usize)], grouped: bool) -> Vec<usize> {
    let limit = if grouped { usize::MAX } else { MAX_RESULTS };
    scored.iter().take(limit).map(|(_, index)| *index).collect()
}

/// Lo que ejecuta un elemento.
#[derive(Clone, Debug)]
pub(crate) enum PaletteCommand {
    /// Enfocar una terminal.
    Tab(TabId),
    /// Ejecutar una acción del registro.
    Action(&'static ActionSpec),
    /// Abrir el CLI de un agente en el proyecto actual.
    Agent(AgentKind),
    /// Abrir una terminal con un perfil.
    Profile(ProfileId),
    /// Aplicar un tema (en memoria).
    Theme(String),
}

/// Eventos hacia la ventana.
#[derive(Clone, Debug)]
pub(crate) enum PaletteEvent {
    /// Cerrar sin hacer nada.
    Dismiss,
    /// Cerrar y ejecutar.
    Run(PaletteCommand),
}

/// Grupo de un elemento: ordena las secciones y da la etiqueta.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Terminal,
    Action,
    Agent,
    Profile,
    Theme,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Terminal => "Terminales",
            Self::Action => "Acciones",
            Self::Agent => "Agentes",
            Self::Profile => "Perfiles",
            Self::Theme => "Temas",
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Terminal => "Terminal",
            Self::Action => "Acción",
            Self::Agent => "Agente",
            Self::Profile => "Perfil",
            Self::Theme => "Tema",
        }
    }
}

#[derive(Clone, Debug)]
struct Item {
    kind: Kind,
    label: String,
    detail: Option<String>,
    icon: &'static str,
    keys: Option<String>,
    status: Option<TabStatus>,
    command: PaletteCommand,
}

/// Elemento visible: índice en `items` y caracteres de la etiqueta que
/// coinciden con la consulta.
#[derive(Clone, Debug)]
struct Visible {
    index: usize,
    highlights: Vec<usize>,
}

/// Convierte índices de caracteres en rangos de bytes contiguos para resaltar.
fn highlight_ranges(text: &str, indices: &[usize]) -> Vec<std::ops::Range<usize>> {
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    for (char_index, (byte, ch)) in text.char_indices().enumerate() {
        if !indices.contains(&char_index) {
            continue;
        }
        let end = byte + ch.len_utf8();
        match ranges.last_mut() {
            Some(last) if last.end == byte => last.end = end,
            _ => ranges.push(byte..end),
        }
    }
    ranges
}

/// Vista de la paleta.
pub(crate) struct Palette {
    input: Entity<InputState>,
    items: Vec<Item>,
    /// Elementos que pasan el filtro, ordenados.
    visible: Vec<Visible>,
    /// `true` sin consulta: se muestran cabeceras de sección.
    grouped: bool,
    selected: usize,
    /// Desplazamiento de la lista; sus hijos incluyen las cabeceras.
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl std::fmt::Debug for Palette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Palette")
            .field("items", &self.items.len())
            .finish_non_exhaustive()
    }
}

impl EventEmitter<PaletteEvent> for Palette {}

impl Focusable for Palette {
    fn focus_handle(&self, _: &axf_ui::gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Palette {
    pub(crate) fn new(
        model: &Entity<AppModel>,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Buscar terminales, acciones, agentes, perfiles o temas…")
        });
        cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::Change => this.refilter(cx),
            InputEvent::PressEnter { .. } => this.accept(cx),
            _ => {}
        })
        .detach();
        input.update(cx, |state, cx| state.focus(window, cx));
        let mut palette = Self {
            input,
            items: collect_items(model, cx),
            visible: Vec::new(),
            grouped: true,
            selected: 0,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        };
        palette.refilter(cx);
        palette
    }

    fn refilter(&mut self, cx: &mut Context<'_, Self>) {
        let query = self.input.read(cx).value().to_string();
        let mut scored: Vec<(i32, usize)> = self
            .items
            .iter()
            .enumerate()
            .filter_map(|(index, item)| {
                let haystack = match &item.detail {
                    Some(detail) => format!("{} {detail}", item.label),
                    None => item.label.clone(),
                };
                fuzzy::score(&query, &haystack).map(|found| (found.score, index))
            })
            .collect();
        // Orden estable: a igual puntuación manda el orden de las fuentes.
        scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
        self.grouped = query.trim().is_empty();
        self.visible = visible_indices(&scored, self.grouped)
            .into_iter()
            .map(|index| Visible {
                index,
                highlights: fuzzy::score(&query, &self.items[index].label)
                    .map(|found| found.indices)
                    .unwrap_or_default(),
            })
            .collect();
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    /// Hijo de la lista que pinta la fila `position`: con cabeceras de
    /// sección, cada sección anterior suma uno.
    fn child_index(&self, position: usize) -> usize {
        if !self.grouped {
            return position;
        }
        let mut headers = 0;
        let mut last = None;
        for visible in self.visible.iter().take(position + 1) {
            let kind = self.items.get(visible.index).map(|item| item.kind);
            if kind != last {
                headers += 1;
                last = kind;
            }
        }
        position + headers
    }

    /// Studio: selecciona el último elemento (la selección da la vuelta).
    #[cfg(feature = "studio")]
    pub(crate) fn studio_select_last(&mut self, cx: &mut Context<'_, Self>) {
        self.step(-1, cx);
    }

    fn step(&mut self, delta: isize, cx: &mut Context<'_, Self>) {
        if self.visible.is_empty() {
            return;
        }
        let len = self.visible.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
        // Al volver a la primera fila se enseña también su cabecera.
        let child = if self.selected == 0 {
            0
        } else {
            self.child_index(self.selected)
        };
        self.scroll.scroll_to_item(child);
        cx.notify();
    }

    fn accept(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(item) = self
            .visible
            .get(self.selected)
            .and_then(|visible| self.items.get(visible.index))
        {
            cx.emit(PaletteEvent::Run(item.command.clone()));
        }
    }
}

fn collect_items(model: &Entity<AppModel>, cx: &Context<'_, Palette>) -> Vec<Item> {
    let model = model.read(cx);
    let keymap = cx.try_global::<ActiveKeymap>();
    let mut items = Vec::new();
    for project in model.workspace.projects() {
        for tab in model.workspace.tabs_of_project(project.id) {
            let Some(data) = model.workspace.tab(tab) else {
                continue;
            };
            let entry = tab_info::entry(model, tab, data, cx);
            let detail = match &entry.agent {
                Some(agent) => format!(
                    "{} · {} · {}",
                    project.name,
                    agent.label,
                    agent.state.label()
                ),
                None => project.name.clone(),
            };
            items.push(Item {
                kind: Kind::Terminal,
                label: entry.title.clone(),
                detail: Some(detail),
                icon: tab_info::icon(&entry),
                keys: None,
                status: tab_info::status(&entry),
                command: PaletteCommand::Tab(tab),
            });
        }
    }
    for spec in actions::REGISTRY.iter().filter(|spec| spec.available()) {
        // Los agentes tienen su propia sección.
        if spec.id == "palette.open" || spec.id.starts_with("agents.open_") {
            continue;
        }
        items.push(Item {
            kind: Kind::Action,
            label: spec.label.to_owned(),
            detail: None,
            status: None,
            icon: actions::icon(spec.id),
            keys: keymap.and_then(|keymap| keymap.0.display_for(spec.id)),
            command: PaletteCommand::Action(spec),
        });
    }
    for spec in model
        .agents
        .registry()
        .specs()
        .iter()
        .filter(|spec| spec.launchable)
    {
        let keys = actions::agent_launch_action(spec.id.as_str())
            .and_then(|action| keymap.and_then(|keymap| keymap.0.display_for(action.id)));
        items.push(Item {
            kind: Kind::Agent,
            status: None,
            label: format!("Abrir agente: {}", spec.label),
            detail: Some(spec.command.clone()),
            icon: crate::icon_ids::agent(&spec.icon),
            keys,
            command: PaletteCommand::Agent(spec.id.clone()),
        });
    }
    for profile in model.profiles() {
        let label = match profile.ssh_host() {
            Some(_) => format!("Nueva terminal: {} (SSH)", profile.name),
            None => format!("Nueva terminal: {}", profile.name),
        };
        items.push(Item {
            kind: Kind::Profile,
            status: None,
            label,
            detail: Some(profile.command.clone()),
            icon: crate::icon_ids::profile(profile.icon.as_deref()),
            keys: None,
            command: PaletteCommand::Profile(profile.id.clone()),
        });
    }
    for theme in &model.themes.themes {
        items.push(Item {
            kind: Kind::Theme,
            status: None,
            label: format!("Tema: {}", theme.meta.name),
            detail: Some(theme.meta.variant.label().to_owned()),
            icon: icons::PALETTE,
            keys: None,
            command: PaletteCommand::Theme(theme.meta.name.clone()),
        });
    }
    items
}

impl Palette {
    fn render_row(
        &self,
        position: usize,
        item: &Item,
        highlights: &[usize],
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let selected = position == self.selected;
        let icon_color = brand::icon_color(item.icon, if selected { ui.text } else { ui.muted });
        let highlight = HighlightStyle {
            color: Some(ui.accent),
            font_weight: Some(FontWeight::SEMIBOLD),
            ..HighlightStyle::default()
        };
        let label = StyledText::new(item.label.clone()).with_highlights(
            highlight_ranges(&item.label, highlights)
                .into_iter()
                .map(move |range| (range, highlight)),
        );
        div()
            .id(("palette-item", position))
            .flex()
            .items_center()
            .gap(metrics.spacing_sm())
            .px(metrics.palette_row_padding_x())
            .py(metrics.palette_row_padding())
            .rounded(metrics.radius_md())
            .cursor_pointer()
            .when(selected, |this| this.bg(ui.accent_soft))
            // El ratón mueve la selección: una sola fila resaltada.
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                if this.selected != position {
                    this.selected = position;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.selected = position;
                this.accept(cx);
            }))
            .child(
                div()
                    .w(metrics.palette_icon_lane())
                    .flex()
                    .justify_center()
                    .child(
                        ProfileIcon::new(ProfileIconSource::Svg(item.icon))
                            .size(IconSize::Md)
                            .color(icon_color),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_w_0()
                    .items_baseline()
                    .gap(metrics.spacing_sm())
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_size(metrics.text_base())
                            .text_color(ui.text)
                            .child(label),
                    )
                    .when_some(item.detail.clone(), |this, detail| {
                        this.child(
                            div()
                                .min_w_0()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .text_size(metrics.palette_detail_size())
                                .text_color(ui.subtle)
                                .child(detail),
                        )
                    }),
            )
            .when_some(item.status, |this, status| {
                this.child(StatusDot::new(status).plain())
            })
            .when(!self.grouped, |this| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .text_size(metrics.palette_meta_size())
                        .text_color(ui.subtle)
                        .child(item.kind.tag()),
                )
            })
            .when_some(item.keys.clone(), |this, keys| this.child(Kbd::new(keys)))
            .into_any_element()
    }
}

fn section_header(label: &'static str, cx: &Context<'_, Palette>) -> AnyElement {
    let metrics = theme::metrics(cx);
    div()
        .px(metrics.palette_row_padding_x())
        .pt(metrics.spacing_sm())
        .pb(metrics.spacing_xxs())
        .child(SectionHeader::new(label))
        .into_any_element()
}

fn hint(keys: &'static str, label: &'static str, cx: &Context<'_, Palette>) -> AnyElement {
    let metrics = theme::metrics(cx);
    let ui = theme::tokens(cx);
    div()
        .flex()
        .items_center()
        .gap(metrics.spacing_xs())
        .child(Kbd::new(keys))
        .child(
            div()
                .text_size(metrics.palette_meta_size())
                .text_color(ui.subtle)
                .child(label),
        )
        .into_any_element()
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let entries: Vec<(usize, Item, Vec<usize>)> = self
            .visible
            .iter()
            .enumerate()
            .filter_map(|(position, visible)| {
                Some((
                    position,
                    self.items.get(visible.index)?.clone(),
                    visible.highlights.clone(),
                ))
            })
            .collect();
        let mut rows: Vec<AnyElement> = Vec::with_capacity(entries.len() + 4);
        let mut last_kind = None;
        for (position, item, highlights) in &entries {
            if self.grouped && last_kind != Some(item.kind) {
                rows.push(section_header(item.kind.label(), cx));
                last_kind = Some(item.kind);
            }
            rows.push(self.render_row(*position, item, highlights, cx));
        }
        let empty = entries.is_empty();
        let max_height = metrics.palette_list_max_height(window.viewport_size().height, false);
        let divider = ui.border.opacity(0.6);
        div()
            .key_context(PALETTE_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &nav::Next, _, cx| this.step(1, cx)))
            .on_action(cx.listener(|this, _: &nav::Previous, _, cx| this.step(-1, cx)))
            .on_action(cx.listener(|this, _: &nav::Accept, _, cx| this.accept(cx)))
            .on_action(cx.listener(|_, _: &nav::Cancel, _, cx| cx.emit(PaletteEvent::Dismiss)))
            .flex()
            .flex_col()
            .w(metrics.palette_width())
            .overlay_surface(ui, metrics)
            .overflow_hidden()
            .child(
                div()
                    .p(metrics.spacing_xs())
                    .border_b_1()
                    .border_color(divider)
                    .child(
                        TextField::new(self.input.clone())
                            .size(ControlSize::Md)
                            .prefix_icon(icons::SEARCH)
                            .borderless()
                            .aria_label("Buscar en la paleta")
                            .full_width(),
                    ),
            )
            .child(
                div()
                    .id("palette-list")
                    .flex()
                    .flex_col()
                    .max_h(max_height)
                    .p(metrics.spacing_xs())
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows)
                    .when(empty, |this| {
                        this.child(
                            div()
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(metrics.spacing_xs())
                                .p(metrics.spacing_xl())
                                .child(Icon::new(icons::SEARCH).size(IconSize::Lg).color(ui.subtle))
                                .child(
                                    div()
                                        .text_size(metrics.palette_detail_size())
                                        .text_color(ui.muted)
                                        .child(SharedString::from("Sin resultados")),
                                )
                                .child(
                                    div()
                                        .text_size(metrics.palette_meta_size())
                                        .text_color(ui.subtle)
                                        .child(SharedString::from(
                                            "Prueba con otro término o pulsa Esc para cerrar.",
                                        )),
                                ),
                        )
                    }),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(metrics.spacing_md())
                    .px(metrics.spacing_md())
                    .py(metrics.spacing_xs())
                    .border_t_1()
                    .border_color(divider)
                    .bg(ui.background.opacity(0.35))
                    .child(hint("↑↓", "Navegar", cx))
                    .child(hint("Enter", "Abrir", cx))
                    .child(hint("Esc", "Cerrar", cx)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{MAX_RESULTS, highlight_ranges, visible_indices};

    #[test]
    fn without_query_every_item_is_visible() {
        let scored: Vec<(i32, usize)> = (0..120).map(|index| (0, index)).collect();
        assert_eq!(visible_indices(&scored, true).len(), 120);
        assert_eq!(visible_indices(&scored, false).len(), MAX_RESULTS);
        assert_eq!(visible_indices(&scored[..3], false), vec![0, 1, 2]);
    }

    #[test]
    fn highlights_merge_contiguous_characters_into_byte_ranges() {
        assert_eq!(highlight_ranges("claude", &[0, 1, 2]), vec![0..3]);
        // «ó» ocupa dos bytes: los índices son de carácter, los rangos de byte.
        assert_eq!(highlight_ranges("atención", &[0, 5, 6]), vec![0..1, 5..8]);
        assert!(highlight_ranges("pwsh", &[]).is_empty());
    }
}
