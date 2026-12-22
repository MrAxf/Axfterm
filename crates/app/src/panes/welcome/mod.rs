//! Panel vacío: pantalla de bienvenida (prototipo en `docs/design/welcome/`).
//!
//! Tres variantes ([`content::Kind`]): sin proyectos, invita a añadir el
//! primero; con el proyecto actual sin terminales, una tarjeta dice dónde se
//! abrirá y lleva «Nueva terminal»; un panel vacío junto a otros usa una
//! cabecera corta. Las flechas recorren las tarjetas, Enter abre y el pie
//! dice qué hará. El contenido se centra si cabe y hace scroll si no.
//!
//! - `content`: qué se ofrece y qué hace cada tarjeta.
//! - `nav`: vecino de una tarjeta en cada sentido (puro).
//! - `hero` y `cards`: la marca y las piezas.

mod cards;
mod content;
mod hero;
mod nav;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use axf_ui::components::{Kbd, SectionHeader};
use axf_ui::gpui::base::ElementExt as _;
use axf_ui::gpui::prelude::FluentBuilder as _;
use axf_ui::gpui::{
    Animation, AnimationExt as _, AnyElement, App, ClickEvent, Context, Div, Entity, EventEmitter,
    FocusHandle, Focusable, FontWeight, InteractiveElement as _, IntoElement, MouseMoveEvent,
    ParentElement as _, Pixels, Point, Render, ScrollHandle, SharedString, Stateful,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, div, ease_out_quint, point,
    px, relative,
};
use axf_ui::theme;
use axf_workspace::PaneId;

use super::drop_zone::Rect;
use crate::actions::{self, WELCOME_CONTEXT, welcome as keys};
use crate::model::AppModel;
use crate::right_dock::parts;
use content::{Content, Item, Kind, Layout, Section, Target};
use nav::Direction;

/// Retraso relativo entre secciones en la entrada escalonada (fracción de la
/// animación).
const STAGGER: f32 = 0.1;

/// Eventos hacia el panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum WelcomeEvent {
    /// Abrir el lanzador, con todos los perfiles y su filtro.
    OpenLauncher,
}

/// Vista de bienvenida de un panel sin pestañas.
pub(super) struct WelcomeView {
    model: Entity<AppModel>,
    pane: PaneId,
    focus: FocusHandle,
    scroll: ScrollHandle,
    /// Tarjeta elegida; `None` (o una que ya no está) es la primera.
    selected: Option<Target>,
    /// Límites de cada tarjeta en el último frame, en orden de lectura.
    bounds: Rc<RefCell<Vec<Rect>>>,
    /// Ancho del panel en el último frame: decide las columnas.
    width: Rc<Cell<Pixels>>,
    /// Último punto del ratón: Windows repite el movimiento sin que se mueva,
    /// y aparecer bajo el puntero no debe cambiar lo que abre Enter.
    pointer: Option<Point<Pixels>>,
    _subscriptions: [Subscription; 3],
}

impl std::fmt::Debug for WelcomeView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WelcomeView")
            .field("pane", &self.pane)
            .field("selected", &self.selected)
            .finish_non_exhaustive()
    }
}

impl EventEmitter<WelcomeEvent> for WelcomeView {}

impl Focusable for WelcomeView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Entrada escalonada: aparece y sube un poco, con un retraso por `index`.
fn entrance(element: Div, pane: PaneId, index: usize, cx: &App) -> AnyElement {
    let metrics = theme::metrics(cx);
    let rise = metrics.spacing_md();
    let lag = (index as f32 * STAGGER).min(0.6);
    element
        .relative()
        .with_animation(
            SharedString::from(format!("welcome-in-{}-{index}", pane.get())),
            Animation::new(metrics.motion_entrance()).with_easing(ease_out_quint()),
            move |this, delta| {
                let t = ((delta - lag) / (1.0 - lag)).clamp(0.0, 1.0);
                this.opacity(t).top(rise * (1.0 - t))
            },
        )
        .into_any_element()
}

impl WelcomeView {
    pub(super) fn new(
        model: Entity<AppModel>,
        pane: PaneId,
        window: &mut Window,
        cx: &mut Context<'_, Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let subscriptions = [
            cx.observe(&model, |_, _, cx| cx.notify()),
            // El halo solo se pinta con el teclado aquí.
            cx.on_focus(&focus, window, |_, _, cx| cx.notify()),
            cx.on_blur(&focus, window, |_, _, cx| cx.notify()),
        ];
        Self {
            model,
            pane,
            focus,
            scroll: ScrollHandle::new(),
            selected: None,
            bounds: Rc::default(),
            width: Rc::new(Cell::new(px(0.0))),
            pointer: None,
            _subscriptions: subscriptions,
        }
    }

    /// Posición de la tarjeta elegida.
    fn position(&self, items: &[&Item]) -> usize {
        self.selected
            .as_ref()
            .and_then(|target| items.iter().position(|item| item.target == *target))
            .unwrap_or(0)
    }

    fn select(&mut self, target: &Target, cx: &mut Context<'_, Self>) {
        if self.selected.as_ref() != Some(target) {
            self.selected = Some(target.clone());
            cx.notify();
        }
    }

    /// El ratón elige la tarjeta solo si se ha movido de verdad.
    fn hover(&mut self, target: &Target, at: Point<Pixels>, cx: &mut Context<'_, Self>) {
        let moved = self.pointer.replace(at).is_some_and(|before| before != at);
        if moved {
            self.select(target, cx);
        }
    }

    fn step(&mut self, direction: Direction, cx: &mut Context<'_, Self>) {
        let content = Content::of(self.model.read(cx), cx);
        let items = content.items();
        let next = nav::neighbour(&self.bounds.borrow(), self.position(&items), direction);
        match next.and_then(|next| Some((next, items.get(next)?))) {
            Some((next, item)) => {
                self.reveal(next, cx);
                self.select(&item.target, cx);
            }
            // Por encima de la primera tarjeta aún está el logotipo.
            None if direction == Direction::Up => self.scroll_to(px(0.0), cx),
            None => {}
        }
    }

    fn first(&mut self, cx: &mut Context<'_, Self>) {
        self.selected = None;
        self.scroll_to(px(0.0), cx);
    }

    fn scroll_to(&self, y: Pixels, cx: &mut Context<'_, Self>) {
        self.scroll.set_offset(point(px(0.0), y));
        cx.notify();
    }

    /// Desplaza lo justo para que la tarjeta se vea entera, con su halo.
    fn reveal(&self, index: usize, cx: &mut Context<'_, Self>) {
        let Some(card) = self.bounds.borrow().get(index).copied() else {
            return;
        };
        let margin = theme::metrics(cx).spacing_md();
        let view = self.scroll.bounds();
        let (top, bottom) = (px(card.y) - margin, px(card.y + card.h) + margin);
        let offset = self.scroll.offset().y;
        if top < view.top() {
            self.scroll_to((offset + view.top() - top).min(px(0.0)), cx);
        } else if bottom > view.bottom() {
            self.scroll_to(offset - (bottom - view.bottom()), cx);
        }
    }

    fn activate(&mut self, target: &Target, window: &mut Window, cx: &mut Context<'_, Self>) {
        let has_project = self.model.read(cx).workspace.current_project().is_some();
        // Sin proyectos se crea el de la carpeta personal, con su propio panel.
        let pane = has_project.then_some(self.pane);
        match target {
            Target::NewTerminal => self.model.update(cx, |model, cx| {
                model.new_tab(None, None, pane, window, cx);
            }),
            Target::Shell(profile) => self.model.update(cx, |model, cx| {
                model.new_tab(None, Some(profile.clone()), pane, window, cx);
            }),
            Target::Agent(kind) => self.model.update(cx, |model, cx| {
                model.launch_agent(kind, None, pane, window, cx);
            }),
            Target::Action(id) => {
                if let Some(spec) = actions::find(id) {
                    window.dispatch_action((spec.build)(), cx);
                }
            }
            Target::Launcher => cx.emit(WelcomeEvent::OpenLauncher),
        }
    }

    fn activate_selected(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let content = Content::of(self.model.read(cx), cx);
        let items = content.items();
        if let Some(item) = items.get(self.position(&items)) {
            self.activate(&item.target, window, cx);
        }
    }

    /// Ratón y límites de una tarjeta.
    fn interactive(
        &self,
        element: Stateful<Div>,
        index: usize,
        item: &Item,
        cx: &mut Context<'_, Self>,
    ) -> AnyElement {
        let bounds = Rc::clone(&self.bounds);
        let hovered = item.target.clone();
        let clicked = item.target.clone();
        element
            // El ratón mueve la selección: una sola tarjeta resaltada.
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                this.hover(&hovered, event.position, cx);
            }))
            .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                this.select(&clicked, cx);
                this.activate(&clicked, window, cx);
            }))
            .on_prepaint(move |value, _, _| {
                if let Some(slot) = bounds.borrow_mut().get_mut(index) {
                    *slot = Rect {
                        x: f32::from(value.origin.x),
                        y: f32::from(value.origin.y),
                        w: f32::from(value.size.width),
                        h: f32::from(value.size.height),
                    };
                }
            })
            .into_any_element()
    }

    /// Una sección; `index` es la posición de su primera tarjeta y sale
    /// apuntando a la siguiente.
    fn render_section(
        &self,
        section: &Section,
        index: &mut usize,
        selected: Option<usize>,
        columns: u16,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let mut next = || {
            let current = *index;
            *index += 1;
            (current, selected == Some(current))
        };
        let more = section.more.as_ref().map(|item| {
            let (at, on) = next();
            self.interactive(cards::more(at, item, on, cx), at, item, cx)
        });
        let stacked = columns == 1;
        let items: Vec<AnyElement> = section
            .items
            .iter()
            .map(|item| {
                let (at, on) = next();
                let card = match section.layout {
                    Layout::Tiles => cards::tile(at, item, on, cx),
                    Layout::Sources => cards::source(at, item, on, stacked, cx),
                    Layout::Pills => cards::pill(at, item, item.label.clone(), false, on, cx),
                };
                self.interactive(card, at, item, cx)
            })
            .collect();
        let body = match section.layout {
            Layout::Pills => div().flex().flex_wrap(),
            Layout::Tiles | Layout::Sources => div().grid().grid_cols(columns),
        };
        div()
            .flex()
            .flex_col()
            .gap(metrics.spacing_sm())
            .when(!section.title.is_empty(), |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(metrics.spacing_sm())
                        .px(metrics.spacing_xs())
                        .child(SectionHeader::new(section.title))
                        .children(section.total.map(|total| {
                            div()
                                .text_size(metrics.palette_meta_size())
                                .text_color(ui.subtle)
                                .child(total.to_string())
                        }))
                        .children(more),
                )
            })
            .child(body.gap(metrics.spacing_sm()).children(items))
    }

    /// Cabecera con el proyecto y la acción principal.
    fn render_place(
        &self,
        content: &Content,
        selected: Option<usize>,
        stacked: bool,
        cx: &mut Context<'_, Self>,
    ) -> Div {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        let button = cards::terminal_button(
            0,
            &content.terminal,
            content.profile.clone(),
            selected == Some(0),
            cx,
        );
        let button = self.interactive(button, 0, &content.terminal, cx);
        let pane = content.kind == Kind::Pane;
        let title = pane.then_some("Panel vacío");
        div()
            .flex()
            .gap(metrics.spacing_md())
            .map(|this| {
                if stacked {
                    this.flex_col()
                } else {
                    this.items_center()
                }
            })
            .when(!pane, |this| {
                this.p(metrics.spacing_md())
                    .rounded(metrics.radius_lg())
                    .border_1()
                    .border_color(ui.divider)
                    .bg(ui.sidebar)
            })
            .children(
                content
                    .place
                    .as_ref()
                    // En columna, el alto no se reparte: cada fila, el suyo.
                    .map(|place| {
                        div()
                            .flex()
                            .min_w_0()
                            .when(!stacked, |this| this.flex_1())
                            .child(cards::place(place, title, cx))
                    }),
            )
            .child(button)
    }

    /// Pie fijo: qué hará Enter, las flechas y la versión.
    fn render_footer(&self, item: Option<&Item>, wide: bool, cx: &App) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let ui = theme::tokens(cx);
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(metrics.spacing_md())
            .px(metrics.spacing_lg())
            .py(metrics.spacing_sm())
            .min_h(metrics.control_height_xs() + metrics.spacing_sm() * 2.0)
            .text_size(metrics.palette_meta_size())
            .text_color(ui.subtle)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .items_center()
                    .gap(metrics.spacing_xs())
                    .min_w_0()
                    .whitespace_nowrap()
                    .text_color(ui.muted)
                    .when_some(item, |this, item| {
                        let outcome = &item.outcome;
                        this.child(Kbd::new("Enter"))
                            .child(div().flex_shrink_0().child(outcome.verb))
                            .child(
                                parts::clipped()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(ui.text)
                                    .child(outcome.object.clone()),
                            )
                            .child(parts::clipped().child(outcome.tail.clone()))
                    }),
            )
            .when(wide, |this| {
                this.when(item.is_some(), |this| {
                    this.child(
                        div()
                            .flex()
                            .flex_shrink_0()
                            .items_center()
                            .gap(metrics.spacing_xs())
                            .child(Kbd::new("↑↓←→"))
                            .child("elegir"),
                    )
                })
                .child(
                    div()
                        .flex_shrink_0()
                        .child(concat!("v", env!("CARGO_PKG_VERSION"))),
                )
            })
    }
}

impl Render for WelcomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) -> impl IntoElement {
        let metrics = theme::metrics(cx);
        let content = Content::of(self.model.read(cx), cx);
        let items = content.items();
        let keyboard = self.focus.is_focused(window);
        // Sin el teclado aquí, Enter no abriría nada: no se marca ninguna.
        let selected = keyboard.then(|| self.position(&items));
        let current = selected.and_then(|index| items.get(index).copied());
        self.bounds.borrow_mut().resize(
            items.len(),
            Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            },
        );

        let columns = metrics.welcome_columns(self.width.get());
        let stacked = metrics.welcome_stacked(self.width.get());
        let gutter = if columns == 1 {
            metrics.spacing_lg()
        } else {
            metrics.spacing_xl()
        };
        let mut blocks: Vec<Div> = Vec::with_capacity(content.sections.len() + 2);
        let mut index = 0;
        match content.kind {
            Kind::First => blocks.push(hero::hero(true, cx)),
            Kind::Project | Kind::Pane => {
                if content.kind == Kind::Project {
                    blocks.push(hero::hero(false, cx));
                }
                blocks.push(self.render_place(&content, selected, stacked, cx));
                index += 1;
            }
        }
        for section in &content.sections {
            // Los orígenes llevan más texto: o los tres en fila o en columna.
            let columns = match section.layout {
                Layout::Sources if stacked => 1,
                Layout::Sources => section.items.len() as u16,
                _ => columns,
            };
            blocks.push(self.render_section(section, &mut index, selected, columns, cx));
        }
        if content.kind == Kind::First {
            let item = &content.terminal;
            let pill = cards::pill(
                index,
                item,
                "Abrir una terminal en tu carpeta personal".into(),
                true,
                selected == Some(index),
                cx,
            );
            let pill = self.interactive(pill, index, item, cx);
            blocks.push(div().flex().justify_center().child(pill));
        }
        let pane = self.pane;
        let blocks: Vec<AnyElement> = blocks
            .into_iter()
            .enumerate()
            .map(|(index, block)| entrance(block, pane, index, cx))
            .collect();

        let width = Rc::clone(&self.width);
        let entity = cx.entity_id();
        div()
            .id(("welcome", pane.get()))
            .key_context(WELCOME_CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &keys::Up, _, cx| this.step(Direction::Up, cx)))
            .on_action(cx.listener(|this, _: &keys::Down, _, cx| this.step(Direction::Down, cx)))
            .on_action(cx.listener(|this, _: &keys::Left, _, cx| this.step(Direction::Left, cx)))
            .on_action(cx.listener(|this, _: &keys::Right, _, cx| this.step(Direction::Right, cx)))
            .on_action(cx.listener(|this, _: &keys::First, _, cx| this.first(cx)))
            .on_action(cx.listener(|this, _: &keys::Activate, window, cx| {
                this.activate_selected(window, cx);
            }))
            .relative()
            .flex()
            .flex_col()
            .size_full()
            .on_prepaint(move |bounds, _, cx| {
                let before = width.replace(bounds.size.width);
                if metrics.welcome_columns(before) != metrics.welcome_columns(bounds.size.width)
                    || metrics.welcome_stacked(before) != metrics.welcome_stacked(bounds.size.width)
                {
                    cx.notify(entity);
                }
            })
            .when(content.kind != Kind::Pane, |this| {
                this.child(hero::backdrop(cx))
            })
            .child(
                div()
                    .id("welcome-scroll")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        // Columna: el contenido conserva su alto natural, se
                        // centra si cabe y desborda (con scroll) si no.
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .w_full()
                            .min_h(relative(1.0))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_shrink_0()
                                    .gap(metrics.spacing_xl())
                                    .w_full()
                                    .max_w(metrics.welcome_width())
                                    .px(gutter)
                                    .py(metrics.spacing_lg())
                                    .children(blocks),
                            ),
                    ),
            )
            .child(self.render_footer(current, columns > 1, cx))
    }
}
