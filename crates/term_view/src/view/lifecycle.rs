//! Ciclo de vida: arranque del PTY y del parser, bucle de frames, foco
//! (`DECSET 1004`), resize y cierre.

use super::TerminalView;
use crate::cursor_blink::CursorBlink;
use crate::debug::DebugRender;
use crate::element::{GridGeometry, Metrics};
use crate::ime::ImeState;
use crate::links::LinkCache;
use crate::options::{TerminalOptions, TerminalStyle};
use crate::palette::ansi_palette;
use crate::render_state::RenderState;
use axf_core::{
    GridSize, ParserHandle, ParserSetup, PtySizeSpec, PtyWriter, ResizeRequest, SpawnSpec,
    TerminalError, TerminalSession, TerminalSnapshot, spawn_parser,
};
use axf_ui::gpui::{Bounds, Context, FocusHandle, Modifiers, Pixels, Subscription, Task, Window};
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

impl TerminalView {
    /// Arranca el PTY con `spec` en `cwd` y el parser. Si falla, la vista
    /// muestra el error en vez de tumbar la ventana (`error()`).
    pub fn new(
        window: &mut Window,
        cx: &mut Context<'_, Self>,
        style: TerminalStyle,
        cwd: PathBuf,
        spec: &SpawnSpec,
        options: TerminalOptions,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        if options.focus {
            window.focus(&focus_handle, cx);
        }
        let metrics = Metrics::new(window, &style);
        let state = Rc::new(RefCell::new(RenderState::new()));
        state.borrow_mut().set_default_shape(style.cursor_shape);
        let blink = CursorBlink::new(style.cursor_blink);

        let mut view = Self {
            focus: focus_handle,
            session: None,
            parser: None,
            state,
            metrics,
            style,
            geometry: None,
            grid_bounds: None,
            requested_grid: None,
            error: None,
            notice: None,
            link_context: options.link_context.clone(),
            restart_label: options.restart_label,
            link_settings: options.links,
            link_cache: LinkCache::default(),
            hover_link: None,
            pending_open: None,
            pending_link_click: None,
            last_mouse: (None, Modifiers::default()),
            hints: None,
            find: None,
            title: None,
            cwd: None,
            pid: None,
            signals: Vec::new(),
            debug: DebugRender::from_env(),
            ime: ImeState::default(),
            selection_anchor: None,
            selection_dragging: false,
            selection_moved: false,
            drag_hover: false,
            blink,
            scrollbar: Default::default(),
            _blink: None,
            _scrollbar_fade: None,
            _focus_in: None,
            _focus_out: None,
            _pump: None,
        };

        let scale = window.scale_factor();
        match start(&view.metrics, scale, &view.state, cwd, spec, options, cx) {
            Ok((session, parser, pump)) => {
                let (focus_in, focus_out) = register_focus_listeners(
                    window,
                    cx,
                    &view.focus,
                    &view.state,
                    session.writer(),
                );
                view.pid = session.pid();
                view.session = Some(session);
                view.parser = Some(parser);
                view._pump = Some(pump);
                view._focus_in = focus_in;
                view._focus_out = focus_out;
                view._blink = Some(blink_ticker(window, cx));
            }
            Err(error) => {
                tracing::warn!(%error, "no se pudo arrancar la terminal");
                view.error = Some(error.to_string());
            }
        }
        view
    }

    /// Aplica el tamaño que ofrece el elemento de render. Solo el parser y el
    /// PTY cambian de tamaño; el estado sigue pintando el frame anterior hasta
    /// que llega el damage completo. Un mismo tamaño no se repite (debounce).
    ///
    /// `scale_factor` convierte la celda a píxeles de dispositivo: al mover la
    /// ventana a un monitor con otra escala se reenvía aunque el grid no cambie.
    pub(crate) fn observe_bounds(
        &mut self,
        bounds: Bounds<Pixels>,
        cols: usize,
        rows: usize,
        scale_factor: f32,
    ) {
        let cols = cols.max(1);
        let rows = rows.max(1);
        self.grid_bounds = Some(bounds);
        self.geometry = Some(GridGeometry {
            origin: bounds.origin,
            cell_width: self.metrics.cell_width,
            line_height: self.metrics.line_height,
        });
        let (cell_width, cell_height) = self.metrics.device_cell(scale_factor);
        if self.requested_grid == Some((cols, rows, cell_width, cell_height)) {
            return;
        }
        let Some(parser) = &self.parser else {
            return;
        };

        let request = ResizeRequest {
            cols,
            rows,
            cell_width,
            cell_height,
        };
        if !parser.resize(request) {
            // Cola llena: el siguiente frame volverá a intentarlo.
            return;
        }
        self.requested_grid = Some((cols, rows, cell_width, cell_height));

        if let Some(session) = &self.session {
            session.resize(PtySizeSpec::new(
                cols,
                rows,
                request.cell_width,
                request.cell_height,
            ));
        }
    }
}

impl Drop for TerminalView {
    fn drop(&mut self) {
        if let Some(mut parser) = self.parser.take() {
            parser.close();
        }
        if let Some(mut session) = self.session.take() {
            session.close();
        }
    }
}

/// Abre el PTY, arranca el parser y el bucle que aplica frames en la UI.
fn start(
    metrics: &Metrics,
    scale_factor: f32,
    state: &Rc<RefCell<RenderState>>,
    cwd: PathBuf,
    spec: &SpawnSpec,
    options: TerminalOptions,
    cx: &mut Context<'_, TerminalView>,
) -> Result<(TerminalSession, ParserHandle, Task<()>), TerminalError> {
    let TerminalOptions {
        restore,
        scrollback,
        focus: _,
        graphics,
        links: _,
        link_context: _,
        restart_label: _,
    } = options;
    let (commands, inbox) = async_channel::bounded(64);
    // El PTY arranca con el mismo tamaño que la instantánea restaurada: si
    // arrancara en 80x24 y el grid restaurado fuese mayor, un shell que pide
    // la posición del cursor (DSR) recibiría una fila fuera de su vista y se
    // quedaría esperando sin dibujar el prompt (WSL).
    let (initial_cols, initial_rows) = initial_grid(restore.as_ref());
    let (cell_width, cell_height) = metrics.device_cell(scale_factor);

    let session = TerminalSession::spawn(
        &cwd,
        PtySizeSpec::new(initial_cols, initial_rows, cell_width, cell_height),
        commands.clone(),
        spec,
    )?;
    let writer = session
        .writer()
        .ok_or_else(|| TerminalError::Pty("el PTY no expuso un escritor".into()))?;
    // Dos frames en vuelo como mucho: el parser coalesce el resto y la UI
    // repinta una vez por frame recibido.
    let (frames, frame_inbox) = async_channel::bounded(2);
    let parser = spawn_parser(
        commands,
        inbox,
        frames,
        ParserSetup {
            writer,
            palette: ansi_palette(&metrics.palette),
            initial: GridSize::new(initial_cols, initial_rows),
            cell_width,
            cell_height,
            restore,
            scrollback,
            graphics,
        },
    )?;

    let state = Rc::clone(state);
    let pump = cx.spawn(async move |this, cx| {
        while let Ok(mut frame) = frame_inbox.recv().await {
            let events = std::mem::take(&mut frame.events);
            let had_output = frame.bytes > 0;
            {
                let mut state = state.borrow_mut();
                if had_output {
                    state.note_output(Instant::now());
                }
                state.apply(frame);
            }
            let updated = this.update(cx, |view, cx| {
                if had_output {
                    view.blink.reset(Instant::now());
                }
                view.handle_events(events, had_output, cx);
                view.sync_find(had_output, cx);
                cx.notify();
            });
            if updated.is_err() {
                break;
            }
        }
    });

    Ok((session, parser, pump))
}

/// Tamaño inicial `(columnas, filas)` del PTY y del grid restaurado.
///
/// Con instantánea se usa el tamaño guardado para que el shell y el motor
/// compartan dimensiones desde el primer byte; sin ella, 80x24. El primer
/// frame ajusta el grid al hueco real de la ventana.
fn initial_grid(restore: Option<&TerminalSnapshot>) -> (usize, usize) {
    restore
        .filter(|restore| restore.cols() > 0 && restore.rows() > 0)
        .map(|restore| (usize::from(restore.cols()), usize::from(restore.rows())))
        .unwrap_or((80, 24))
}

/// Temporizador del parpadeo: solo repinta cuando cambia la visibilidad.
fn blink_ticker(window: &mut Window, cx: &mut Context<'_, TerminalView>) -> Task<()> {
    cx.spawn_in(window, async move |this, cx| {
        let mut period = Duration::from_millis(500);
        loop {
            cx.background_executor().timer(period).await;
            let next = this.update_in(cx, |view, window, cx| {
                let active = view.focus.is_focused(window) && window.is_window_active();
                if view.blink.tick(Instant::now(), active) {
                    cx.notify();
                }
                view.blink.period()
            });
            match next {
                Ok(next) => period = next,
                Err(_) => break,
            }
        }
    })
}

/// Reporta foco al PTY (`CSI I` / `CSI O`) cuando la aplicación lo pidió.
fn register_focus_listeners(
    window: &mut Window,
    cx: &mut Context<'_, TerminalView>,
    focus: &FocusHandle,
    state: &Rc<RefCell<RenderState>>,
    writer: Option<PtyWriter>,
) -> (Option<Subscription>, Option<Subscription>) {
    let Some(writer) = writer else {
        return (None, None);
    };

    let focus_in_state = Rc::clone(state);
    let focus_in_writer = writer.clone();
    let focus_in = window.on_focus_in(focus, cx, move |_, _| {
        let mut state = focus_in_state.borrow_mut();
        if state.mode.focus_in_out {
            // La TUI suele redibujarse al recibir el foco: no es actividad.
            state.last_input = Some(Instant::now());
            let _ = focus_in_writer.write(b"\x1b[I");
        }
    });

    let focus_out_state = Rc::clone(state);
    let focus_out_writer = writer;
    let focus_out = window.on_focus_out(focus, cx, move |_, _, _| {
        let mut state = focus_out_state.borrow_mut();
        if state.mode.focus_in_out {
            state.last_input = Some(Instant::now());
            let _ = focus_out_writer.write(b"\x1b[O");
        }
    });

    (Some(focus_in), Some(focus_out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use axf_core::EngineBench;

    #[test]
    fn restore_starts_with_the_snapshot_size() {
        let mut engine = EngineBench::new(20, 5, 8, 16);
        engine.advance(b"hola");
        let snapshot = engine.snapshot();
        assert_eq!(initial_grid(Some(&snapshot)), (20, 5));
        assert_eq!(initial_grid(None), (80, 24));
    }
}
