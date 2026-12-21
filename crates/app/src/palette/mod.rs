//! Paleta de comandos: un solo campo para saltar a una terminal, ejecutar una
//! acción, abrir un agente o un perfil, o cambiar de tema. Las píldoras de
//! ámbito (o un prefijo: `@ > # + ~`) acotan la búsqueda a un tipo.

mod items;
mod render;

use axf_agents::AgentKind;
use axf_config::ProfileId;
use axf_ui::gpui::component::input::{InputEvent, InputState};
use axf_ui::gpui::{
    AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable, ScrollHandle, Window,
};
use axf_workspace::TabId;

use crate::actions::ActionSpec;
use crate::fuzzy;
use crate::model::AppModel;
use items::{Item, Kind};

/// Máximo de resultados visibles con consulta.
const MAX_RESULTS: usize = 40;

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
    /// Previsualizar un tema (`None`: volver al configurado). Al cerrar sin
    /// elegirlo se descarta.
    PreviewTheme(Option<String>),
}

/// Texto de ayuda del campo según el ámbito.
fn placeholder(scope: Option<Kind>) -> String {
    match scope {
        None => "Buscar terminales, acciones, agentes, perfiles o temas…".to_owned(),
        Some(kind) => format!("Buscar en {}…", kind.label().to_lowercase()),
    }
}

/// Elemento visible: índice en `items` y caracteres de la etiqueta que
/// coinciden con la consulta.
#[derive(Clone, Debug)]
struct Visible {
    index: usize,
    highlights: Vec<usize>,
}

/// Vista de la paleta.
pub(crate) struct Palette {
    input: Entity<InputState>,
    items: Vec<Item>,
    /// Ámbito: un tipo, o todos (`None`).
    scope: Option<Kind>,
    /// Consulta sin el prefijo de ámbito.
    query: String,
    /// Elementos que pasan el filtro, ordenados.
    visible: Vec<Visible>,
    /// Coincidencias de la consulta por tipo (en el orden de [`Kind::ALL`]),
    /// sin contar el ámbito: los contadores de las píldoras.
    counts: [usize; 5],
    /// `true` sin consulta y en «Todo»: secciones con cabecera.
    grouped: bool,
    selected: usize,
    /// Tema en vista previa por la selección.
    previewing: Option<String>,
    /// Desplazamiento de la lista; sus hijos incluyen las cabeceras.
    scroll: ScrollHandle,
    focus: FocusHandle,
}

impl std::fmt::Debug for Palette {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Palette")
            .field("items", &self.items.len())
            .field("scope", &self.scope)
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
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder(None)));
        cx.subscribe_in(&input, window, |this, _, event, window, cx| match event {
            InputEvent::Change => this.on_input(window, cx),
            InputEvent::PressEnter { .. } => this.accept(cx),
            _ => {}
        })
        .detach();
        input.update(cx, |state, cx| state.focus(window, cx));
        let mut palette = Self {
            input,
            items: items::collect(model, cx),
            scope: None,
            query: String::new(),
            visible: Vec::new(),
            counts: [0; 5],
            grouped: true,
            selected: 0,
            previewing: None,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
        };
        palette.refilter(cx);
        palette
    }

    /// El campo cambió: un prefijo al principio fija el ámbito y se quita.
    fn on_input(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        let value = self.input.read(cx).value().to_string();
        if let Some((kind, rest)) = Kind::split_prefix(&value) {
            let rest = rest.to_owned();
            self.scope = Some(kind);
            self.input.update(cx, |input, cx| {
                input.set_placeholder(placeholder(Some(kind)), window, cx);
                input.set_value(rest, window, cx);
            });
        }
        self.refilter(cx);
    }

    /// Cambia el ámbito y devuelve el foco al campo.
    fn set_scope(&mut self, scope: Option<Kind>, window: &mut Window, cx: &mut Context<'_, Self>) {
        self.scope = scope;
        self.input.update(cx, |input, cx| {
            input.set_placeholder(placeholder(scope), window, cx);
            input.focus(window, cx);
        });
        self.refilter(cx);
    }

    /// Ámbito siguiente (`delta = 1`) o anterior, con «Todo» en el ciclo.
    fn cycle_scope(&mut self, delta: isize, window: &mut Window, cx: &mut Context<'_, Self>) {
        let scopes: Vec<Option<Kind>> = std::iter::once(None)
            .chain(Kind::ALL.into_iter().map(Some))
            .collect();
        let at = scopes
            .iter()
            .position(|scope| *scope == self.scope)
            .unwrap_or(0) as isize;
        let next = (at + delta).rem_euclid(scopes.len() as isize) as usize;
        self.set_scope(scopes[next], window, cx);
    }

    fn refilter(&mut self, cx: &mut Context<'_, Self>) {
        self.query = self.input.read(cx).value().trim().to_owned();
        let query = self.query.as_str();
        let mut counts = [0; 5];
        let mut scored: Vec<(i32, usize)> = Vec::new();
        for (index, item) in self.items.iter().enumerate() {
            let Some(found) = fuzzy::score(query, &item.haystack()) else {
                continue;
            };
            if let Some(slot) = Kind::ALL.iter().position(|kind| *kind == item.kind) {
                counts[slot] += 1;
            }
            if self.scope.is_none_or(|scope| scope == item.kind) {
                scored.push((found.score, index));
            }
        }
        self.counts = counts;
        self.grouped = query.is_empty() && self.scope.is_none();
        let indices: Vec<usize> = if query.is_empty() {
            // Orden de las fuentes; en «Todo», cada sección recortada.
            let mut shown = [0usize; 5];
            scored
                .iter()
                .map(|(_, index)| *index)
                .filter(|index| {
                    if !self.grouped {
                        return true;
                    }
                    let kind = self.items[*index].kind;
                    let slot = Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
                    shown[slot] += 1;
                    shown[slot] <= kind.group_limit()
                })
                .collect()
        } else {
            // Orden estable: a igual puntuación manda el orden de las fuentes.
            scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
            scored
                .iter()
                .take(MAX_RESULTS)
                .map(|(_, index)| *index)
                .collect()
        };
        self.visible = indices
            .into_iter()
            .map(|index| Visible {
                index,
                highlights: fuzzy::score(query, &self.items[index].label)
                    .map(|found| found.indices)
                    .unwrap_or_default(),
            })
            .collect();
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        self.sync_preview(cx);
        cx.notify();
    }

    /// Coincidencias de la consulta en un ámbito (`None`: todas).
    fn count(&self, scope: Option<Kind>) -> usize {
        match scope {
            None => self.counts.iter().sum(),
            Some(kind) => Kind::ALL
                .iter()
                .position(|k| *k == kind)
                .map_or(0, |slot| self.counts[slot]),
        }
    }

    fn selected_item(&self) -> Option<&Item> {
        self.visible
            .get(self.selected)
            .and_then(|visible| self.items.get(visible.index))
    }

    /// Un tema seleccionado se previsualiza; al salir de él vuelve el de
    /// siempre.
    fn sync_preview(&mut self, cx: &mut Context<'_, Self>) {
        let wanted = self.selected_item().and_then(|item| match &item.command {
            PaletteCommand::Theme(name) => Some(name.clone()),
            _ => None,
        });
        if wanted != self.previewing {
            self.previewing = wanted.clone();
            cx.emit(PaletteEvent::PreviewTheme(wanted));
        }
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

    fn select(&mut self, position: usize, cx: &mut Context<'_, Self>) {
        if self.selected != position {
            self.selected = position;
            self.sync_preview(cx);
            cx.notify();
        }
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
        self.sync_preview(cx);
        cx.notify();
    }

    fn accept(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(item) = self.selected_item() {
            cx.emit(PaletteEvent::Run(item.command.clone()));
        }
    }

    /// `Esc`: primero quita el ámbito; sin ámbito, cierra.
    fn cancel(&mut self, window: &mut Window, cx: &mut Context<'_, Self>) {
        if self.scope.is_some() {
            self.set_scope(None, window, cx);
        } else {
            cx.emit(PaletteEvent::Dismiss);
        }
    }
}
