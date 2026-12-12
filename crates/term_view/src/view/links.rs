//! Enlaces con el ratón: qué hay bajo el puntero, resolución de rutas fuera
//! del hilo de UI, resaltado con `Ctrl`, tooltip y apertura.
//!
//! La vista solo detecta y comprueba; qué significa abrir (navegador, editor,
//! aplicación del sistema, explorador) lo decide la app al recibir
//! [`TerminalViewEvent::OpenLink`].

use super::TerminalView;
use crate::links::{
    CacheKey, CellSpan, LinkKind, LinkSettings, LogicalLine, PathLink, candidates, check,
    find_links, uri_kind,
};
use crate::signal::{LinkTarget, OpenLink, TerminalViewEvent};
use axf_core::{ExecutableKind, MouseMode, executable_kind};
use axf_ui::gpui::{Context, Modifiers, Pixels, Point};
use std::path::PathBuf;
use std::time::Instant;

/// Enlace detectado bajo una celda, aún sin resolver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FoundLink {
    pub(crate) spans: Vec<CellSpan>,
    pub(crate) kind: LinkKind,
}

/// Enlace resaltado bajo el ratón.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HoverLink {
    pub(crate) spans: Vec<CellSpan>,
    pub(crate) target: LinkTarget,
    /// `Mayús` pulsada: el clic revela en vez de abrir.
    pub(crate) reveal: bool,
}

/// Clic sobre una ruta aún sin comprobar: se abre cuando llegue el resultado.
#[derive(Clone, Debug)]
pub(super) struct PendingOpen {
    key: CacheKey,
    link: PathLink,
    reveal: bool,
}

impl TerminalView {
    /// Fija dónde se resuelven las rutas relativas (raíz y distro WSL).
    pub fn set_link_context(&mut self, context: crate::LinkContext) {
        self.link_context = context;
    }

    /// Aplica la configuración de enlaces (`[terminal]` y `[files] editor`).
    pub fn set_link_settings(&mut self, settings: LinkSettings, cx: &mut Context<'_, Self>) {
        if self.link_settings != settings {
            self.link_settings = settings;
            self.hover_link = None;
            cx.notify();
        }
    }

    /// `true` si los modificadores activan los enlaces con el ratón.
    pub(super) fn link_gesture(&self, modifiers: Modifiers) -> bool {
        modifiers.control || !self.link_settings.require_ctrl
    }

    /// Enlace bajo la celda: primero `OSC 8`, después el texto de la línea
    /// lógica (filas unidas por ajuste).
    pub(super) fn link_under(&self, column: usize, row: usize) -> Option<FoundLink> {
        let state = self.state.borrow();
        let paths = self.link_settings.paths;
        if let Some(link) = state
            .links
            .get(row)?
            .iter()
            .find(|link| column >= link.start && column < link.end)
        {
            let kind =
                uri_kind(&link.uri).filter(|kind| paths || matches!(kind, LinkKind::Url(_)))?;
            return Some(FoundLink {
                spans: vec![CellSpan {
                    row,
                    start: link.start,
                    end: link.end,
                }],
                kind,
            });
        }
        let line = LogicalLine::build(&state, row);
        let index = line.char_at(row, column)?;
        find_links(&line.text, paths)
            .into_iter()
            .find(|found| found.start <= index && index < found.end)
            .map(|found| FoundLink {
                spans: line.spans(found.start, found.end),
                kind: found.kind,
            })
    }

    /// Todos los enlaces visibles, en orden de lectura.
    pub(super) fn links_in_view(&self) -> Vec<FoundLink> {
        let state = self.state.borrow();
        let paths = self.link_settings.paths;
        let mut found: Vec<FoundLink> = Vec::new();
        for (row, links) in state.links.iter().enumerate() {
            for link in links {
                if let Some(kind) =
                    uri_kind(&link.uri).filter(|kind| paths || matches!(kind, LinkKind::Url(_)))
                {
                    found.push(FoundLink {
                        spans: vec![CellSpan {
                            row,
                            start: link.start,
                            end: link.end,
                        }],
                        kind,
                    });
                }
            }
        }
        let hyperlinks = found.len();
        let mut row = 0;
        while row < state.rows {
            let line = LogicalLine::build(&state, row);
            for link in find_links(&line.text, paths) {
                let spans = line.spans(link.start, link.end);
                let covered = found[..hyperlinks]
                    .iter()
                    .any(|hyperlink| overlaps(&hyperlink.spans, &spans));
                if !covered && !spans.is_empty() {
                    found.push(FoundLink {
                        spans,
                        kind: link.kind,
                    });
                }
            }
            row = line.last_row.max(row) + 1;
        }
        found.sort_by_key(|link| link.spans.first().map(|span| (span.row, span.start)));
        found
    }

    /// Destino de un enlace si ya se sabe. Una ruta sin comprobar lanza la
    /// comprobación y devuelve `None`; al terminar se recalcula el hover.
    pub(super) fn link_target(
        &mut self,
        kind: &LinkKind,
        cx: &mut Context<'_, Self>,
    ) -> Option<LinkTarget> {
        match kind {
            LinkKind::Url(url) => Some(LinkTarget::Url(url.clone())),
            LinkKind::Path(link) => {
                let key = self.link_key(link);
                match self.link_cache.get(&key, Instant::now()) {
                    Some(resolved) => resolved.map(|resolved| LinkTarget::Path {
                        path: resolved.path,
                        line: link.line,
                        column: link.column,
                        is_dir: resolved.is_dir,
                    }),
                    None => {
                        self.request_check(key, link, cx);
                        None
                    }
                }
            }
        }
    }

    fn link_key(&self, link: &PathLink) -> CacheKey {
        (self.cwd.clone(), link.raw.clone())
    }

    /// Comprueba en segundo plano si existe la ruta del enlace.
    fn request_check(&mut self, key: CacheKey, link: &PathLink, cx: &mut Context<'_, Self>) {
        if !self.link_cache.begin(&key) {
            return;
        }
        let candidates = candidates(
            &link.raw,
            self.cwd.as_deref(),
            &self.link_context,
            home_dir().as_deref(),
        );
        cx.spawn(async move |this, cx| {
            let resolved = cx
                .background_executor()
                .spawn(async move { check(&candidates) })
                .await;
            this.update(cx, |this, cx| {
                this.link_cache.finish(key, resolved, Instant::now());
                this.links_resolved(cx);
            })
            .ok();
        })
        .detach();
    }

    /// Llegó una comprobación: completa un clic pendiente y refresca el
    /// resaltado y las pistas.
    fn links_resolved(&mut self, cx: &mut Context<'_, Self>) {
        if let Some(pending) = self.pending_open.take() {
            match self.link_cache.get(&pending.key, Instant::now()) {
                Some(Some(_)) => {
                    let kind = LinkKind::Path(pending.link);
                    if let Some(target) = self.link_target(&kind, cx) {
                        self.emit_open(target, pending.reveal, cx);
                    }
                }
                Some(None) => {}
                None => self.pending_open = Some(pending),
            }
        }
        self.refresh_hover(cx);
        self.refresh_hints(cx);
    }

    /// Recalcula el enlace resaltado con la última posición y modificadores.
    pub(super) fn refresh_hover(&mut self, cx: &mut Context<'_, Self>) {
        let (position, modifiers) = self.last_mouse;
        self.update_hover(position, modifiers, cx);
    }

    /// Resalta el enlace bajo el ratón si el gesto está activo.
    pub(super) fn update_hover(
        &mut self,
        position: Option<Point<Pixels>>,
        modifiers: Modifiers,
        cx: &mut Context<'_, Self>,
    ) {
        self.last_mouse = (position, modifiers);
        let mouse_mode = self.state.borrow().mode.mouse_mode;
        let active = self.link_gesture(modifiers)
            && mouse_mode == MouseMode::Off
            && self.hints.is_none()
            && !(self.selection_dragging && self.selection_moved);
        let found = position
            .filter(|_| active)
            .and_then(|position| self.mouse_cell(position))
            .and_then(|(column, row)| self.link_under(column, row));
        let hover = found.and_then(|found| {
            let target = self.link_target(&found.kind, cx)?;
            Some(HoverLink {
                spans: found.spans,
                target,
                reveal: modifiers.control && modifiers.shift,
            })
        });
        if hover != self.hover_link {
            self.hover_link = hover;
            cx.notify();
        }
    }

    /// Abre el enlace bajo `position`. Devuelve `true` si había uno (aunque la
    /// ruta aún se esté comprobando).
    pub(super) fn open_link_at(
        &mut self,
        position: Point<Pixels>,
        reveal: bool,
        cx: &mut Context<'_, Self>,
    ) -> bool {
        let Some((column, row)) = self.mouse_cell(position) else {
            return false;
        };
        let Some(found) = self.link_under(column, row) else {
            return false;
        };
        match self.link_target(&found.kind, cx) {
            Some(target) => self.emit_open(target, reveal, cx),
            None => {
                if let LinkKind::Path(link) = found.kind {
                    let key = self.link_key(&link);
                    // `Some(None)`: la ruta no existe; el clic no hace nada.
                    if self.link_cache.get(&key, Instant::now()).is_none() {
                        self.pending_open = Some(PendingOpen { key, link, reveal });
                    }
                }
            }
        }
        true
    }

    /// Publica la petición de apertura para la app.
    pub(super) fn emit_open(
        &mut self,
        target: LinkTarget,
        reveal: bool,
        cx: &mut Context<'_, Self>,
    ) {
        self.hover_link = None;
        cx.emit(TerminalViewEvent::OpenLink(OpenLink { target, reveal }));
        cx.notify();
    }
}

/// Texto del tooltip: qué hará el clic.
pub(super) fn tooltip_text(
    hover: &HoverLink,
    settings: LinkSettings,
) -> (String, Option<&'static str>) {
    match &hover.target {
        LinkTarget::Url(url) => (
            format!("Abrir en el navegador · {}", ellipsize(url, 80)),
            None,
        ),
        LinkTarget::Path {
            path, is_dir: true, ..
        } => (
            format!("Revelar {} en el explorador", file_name(path)),
            None,
        ),
        LinkTarget::Path {
            path, line, column, ..
        } => {
            let name = file_name(path);
            if hover.reveal {
                return (format!("Revelar {name}"), None);
            }
            let kind = executable_kind(path);
            let blocked = match kind {
                Some(ExecutableKind::Binary) => true,
                Some(ExecutableKind::Script) => !settings.editor,
                None => false,
            };
            if blocked {
                return (format!("Revelar {name} (no se ejecuta con un clic)"), None);
            }
            let position = match (line, column) {
                (Some(line), Some(column)) => format!(":{line}:{column}"),
                (Some(line), None) => format!(":{line}"),
                _ => String::new(),
            };
            let action = if settings.editor {
                format!("Abrir {name}{position} en el editor")
            } else {
                format!("Abrir {name} con su aplicación")
            };
            (action, Some("Ctrl+Mayús+clic: revelar"))
        }
    }
}

fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

fn ellipsize(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_owned();
    }
    let mut short: String = text.chars().take(max.saturating_sub(1)).collect();
    short.push('…');
    short
}

fn overlaps(left: &[CellSpan], right: &[CellSpan]) -> bool {
    left.iter().any(|a| {
        right
            .iter()
            .any(|b| a.row == b.row && a.start < b.end && b.start < a.end)
    })
}

/// Carpeta personal del usuario para `~/`.
fn home_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .filter(|home| !home.is_empty())
        .map(PathBuf::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hover(path: &str, is_dir: bool, reveal: bool) -> HoverLink {
        HoverLink {
            spans: Vec::new(),
            target: LinkTarget::Path {
                path: PathBuf::from(path),
                line: Some(4),
                column: Some(2),
                is_dir,
            },
            reveal,
        }
    }

    #[test]
    fn tooltip_says_what_the_click_does() {
        let plain = LinkSettings::default();
        let editor = LinkSettings {
            editor: true,
            ..plain
        };
        assert_eq!(
            tooltip_text(&hover("x/a.rs", false, false), editor).0,
            "Abrir a.rs:4:2 en el editor"
        );
        assert_eq!(
            tooltip_text(&hover("x/a.rs", false, false), plain).0,
            "Abrir a.rs con su aplicación"
        );
        assert_eq!(
            tooltip_text(&hover("x/a.rs", false, true), plain).0,
            "Revelar a.rs"
        );
        assert_eq!(
            tooltip_text(&hover("x/src", true, false), plain).0,
            "Revelar src en el explorador"
        );
        assert!(
            tooltip_text(&hover("run.ps1", false, false), plain)
                .0
                .contains("no se ejecuta")
        );
        assert!(
            tooltip_text(&hover("run.ps1", false, false), editor)
                .0
                .contains("en el editor")
        );
        assert!(
            tooltip_text(&hover("setup.exe", false, false), editor)
                .0
                .contains("no se ejecuta")
        );
    }
}
