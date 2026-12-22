//! Métricas derivadas del tamaño base de la fuente y de la escala global.
//!
//! La regla de producto es que ningún tamaño de la UI sea una constante en
//! píxeles fuera de este módulo (AGENTS.md). El único valor fijo es el grosor
//! mínimo de una línea de 1 px físico, que no puede expresarse como fracción de
//! la fuente sin desaparecer en pantallas de bajo DPI.

use std::time::Duration;

use crate::gpui::{BoxShadow, Hsla, Pixels, point, px};

/// Escala global mínima.
pub const MIN_SCALE: f32 = 0.8;
/// Escala global máxima.
pub const MAX_SCALE: f32 = 2.0;
/// Métricas de la UI derivadas del tamaño base de la fuente.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct UiMetrics {
    /// Tamaño base de la fuente de UI, ya escalado.
    pub font_size: Pixels,
    /// Escala global elegida por el usuario.
    pub scale: f32,
    /// Factor DPI del monitor activo (1.0 = 100 %).
    pub display_scale: f32,
    /// Altura de línea de la UI.
    pub line_height: Pixels,
}
impl UiMetrics {
    /// Métricas para un tamaño base ya resuelto (compatibilidad).
    pub fn new(font_size: Pixels) -> Self {
        let scale = 1.0;
        Self {
            font_size,
            scale,
            display_scale: 1.0,
            line_height: font_size * 1.35,
        }
    }

    /// Métricas a partir del tamaño base en píxeles lógicos y la escala global.
    pub fn scaled(base_font_px: f32, scale: f32, display_scale: f32) -> Self {
        let scale = scale.clamp(MIN_SCALE, MAX_SCALE);
        let display_scale = if display_scale.is_finite() && display_scale > 0.0 {
            display_scale
        } else {
            1.0
        };
        let font_size = px(base_font_px * scale);
        Self {
            font_size,
            scale,
            display_scale,
            line_height: font_size * 1.35,
        }
    }

    /// Recalcula solo el factor DPI (cambio de monitor o de escala del sistema).
    pub fn with_display_scale(self, display_scale: f32) -> Self {
        Self::scaled(self.unit() / self.scale, self.scale, display_scale)
    }

    /// Unidad tipográfica en píxeles lógicos.
    fn unit(self) -> f32 {
        f32::from(self.font_size)
    }

    /// Paso de espaciado más pequeño (separación entre icono y texto).
    pub fn spacing_xxs(self) -> Pixels {
        px(self.unit() * 0.125)
    }

    /// Espaciado compacto entre elementos pegados.
    pub fn spacing_xs(self) -> Pixels {
        px(self.unit() * 0.25)
    }

    /// Espaciado por defecto entre elementos de una fila.
    pub fn spacing_sm(self) -> Pixels {
        px(self.unit() * 0.5)
    }

    /// Espaciado interior de un control.
    pub fn spacing_md(self) -> Pixels {
        px(self.unit() * 0.75)
    }

    /// Espaciado de una sección.
    pub fn spacing_lg(self) -> Pixels {
        px(self.unit())
    }

    /// Separación entre bloques.
    pub fn spacing_xl(self) -> Pixels {
        px(self.unit() * 1.5)
    }

    /// Separación de página.
    pub fn spacing_xxl(self) -> Pixels {
        px(self.unit() * 2.0)
    }

    /// Altura de un control compacto (chips, botones xsmall).
    pub fn control_height_xs(self) -> Pixels {
        px(self.unit() * 1.25)
    }

    /// Altura de un control pequeño.
    pub fn control_height_sm(self) -> Pixels {
        px(self.unit() * 1.5)
    }

    /// Altura de un control medio.
    pub fn control_height_md(self) -> Pixels {
        px(self.unit() * 2.0)
    }

    /// Icono de un control extrapequeño.
    pub fn control_icon_xs(self) -> Pixels {
        px(self.unit() * 0.75)
    }

    /// Icono de un control pequeño.
    pub fn control_icon_sm(self) -> Pixels {
        px(self.unit() * 0.875)
    }

    /// Icono de un control medio.
    pub fn control_icon_md(self) -> Pixels {
        px(self.unit() * 1.0)
    }

    /// Padding horizontal de un control medio.
    ///
    /// A diferencia de `spacing_md`, este valor sigue la escala de gpui-kit
    /// (`px_2p5`) para que un `ControlSize::Md` propio y un `Size::Medium`
    /// proyectado midan exactamente lo mismo.
    pub fn control_padding_md(self) -> Pixels {
        px(self.unit() * 0.625)
    }

    /// Separación icono‑texto de un control compacto.
    pub fn control_icon_gap_sm(self) -> Pixels {
        px(self.unit() * 0.25)
    }

    /// Separación icono‑texto de una acción principal.
    pub fn control_icon_gap_md(self) -> Pixels {
        px(self.unit() * 0.5)
    }

    /// Altura de la tab strip.
    pub fn tab_height(self) -> Pixels {
        px(self.unit() * 2.0)
    }

    /// Ancho objetivo de una pestaña antes de comprimirse.
    pub fn tab_width(self) -> Pixels {
        px(self.unit() * 16.0)
    }

    /// Ancho mínimo de una pestaña: las de nombre corto se ajustan a su
    /// contenido para que el estado quede junto al nombre y quepan más antes
    /// de hacer scroll.
    pub fn tab_min_width(self) -> Pixels {
        px(self.unit() * 6.0)
    }

    /// Ancho de un aviso flotante. Es fijo para que el texto tenga un límite
    /// donde envolver y todos los avisos compartan la misma columna.
    pub fn toast_width(self) -> Pixels {
        px(self.unit() * 26.0)
    }

    /// Borde visible de cada aviso apilado detrás del primero (pila plegada).
    pub fn toast_peek(self) -> Pixels {
        px(self.unit() * 0.6)
    }

    /// Lado del icono tintado de un aviso; `compact` para las filas del
    /// historial.
    pub fn notice_icon(self, compact: bool) -> Pixels {
        if compact {
            self.control_height_sm()
        } else {
            self.control_height_md()
        }
    }

    /// Grosor de la barra de vida de un aviso (2 px físicos a 14 px).
    pub fn toast_life(self) -> Pixels {
        self.phys((self.unit() / 7.0).max(1.0))
    }

    /// Ancho de las muestras de temas: hasta tres por fila, las que quepan.
    pub fn settings_theme_card_width(self, available: Pixels) -> Pixels {
        let gap = self.spacing_sm();
        let min = self.font_size * 11.5;
        let columns = (1..=3u8)
            .rev()
            .map(f32::from)
            .find(|columns| min * *columns + gap * (*columns - 1.0) <= available)
            .unwrap_or(1.0);
        ((available - gap * (columns - 1.0)) / columns)
            .floor()
            .max(px(0.0))
    }

    /// Ancho del panel de ajustes, acotado al viewport.
    pub fn settings_width(self, viewport: Pixels) -> Pixels {
        px(self.unit() * 58.0).min(viewport - self.spacing_xxl() * 2.0)
    }

    /// Alto del panel de ajustes: deja visible la barra de título y un
    /// margen inferior.
    pub fn settings_height(self, viewport: Pixels) -> Pixels {
        px(self.unit() * 41.0)
            .min(viewport - self.titlebar_height() * 2.5 - self.spacing_xxl())
            .max(self.control_height_md() * 6.0)
    }

    /// Ancho del raíl de secciones del panel de ajustes.
    pub fn settings_rail_width(self) -> Pixels {
        px(self.unit() * 12.5)
    }

    /// Alto mínimo de una fila de ajuste.
    pub fn settings_row_height(self) -> Pixels {
        px(self.unit() * 2.9)
    }

    /// Ancho de un slider de ajuste con su valor.
    pub fn settings_slider_width(self) -> Pixels {
        px(self.unit() * 18.0)
    }

    /// Ancho de un selector de ajuste.
    pub fn settings_select_width(self) -> Pixels {
        px(self.unit() * 15.0)
    }

    /// Ancho del buscador de la cabecera de ajustes.
    pub fn settings_search_width(self) -> Pixels {
        px(self.unit() * 18.0)
    }

    /// Ancho de la lista de cambios sin guardar.
    pub fn settings_changes_width(self) -> Pixels {
        px(self.unit() * 32.0)
    }

    /// Ancho de la paleta de comandos y búsqueda.
    pub fn palette_width(self) -> Pixels {
        px(self.unit() * 46.0)
    }

    /// Alto máximo de la lista de la paleta para un viewport dado.
    ///
    /// Reserva la barra de título, los márgenes, la cabecera (input y controles)
    /// y el pie, de modo que a 200 % de escala la paleta siga cabiendo. En
    /// Búsqueda se reserva además una fila extra por si los filtros envuelven.
    pub fn palette_list_max_height(self, viewport: Pixels, with_filters: bool) -> Pixels {
        let toolbar = self.control_height_sm()
            + if with_filters {
                self.control_height_sm()
            } else {
                px(0.0)
            };
        let header =
            self.spacing_sm() * 2.0 + self.control_height_sm() + self.spacing_sm() + toolbar;
        let list_wrapper = self.spacing_sm() * 2.0;
        let footer = self.spacing_xs() * 2.0 + self.control_height_xs();
        let reserved =
            self.titlebar_height() + self.spacing_xl() * 2.0 + header + list_wrapper + footer;
        (viewport - reserved)
            .max(self.font_size * 3.0)
            .min(self.font_size * 30.0)
    }

    /// Padding vertical de una fila de la paleta.
    pub fn palette_row_padding(self) -> Pixels {
        self.spacing_sm()
    }

    /// Padding horizontal de una fila de la paleta.
    ///
    /// Las filas compactas piden 8–12 px a tamaño de fuente normal; `spacing_sm`
    /// (≈7 px) dejaba el icono y el atajo pegados al borde de la tarjeta.
    pub fn palette_row_padding_x(self) -> Pixels {
        self.spacing_md()
    }

    /// Carril fijo del icono de una fila de la paleta.
    pub fn palette_icon_lane(self) -> Pixels {
        px(self.unit() * 1.5)
    }

    /// Tamaño del título de una fila de la paleta.
    pub fn palette_label_size(self) -> Pixels {
        px(self.unit())
    }

    /// Tamaño del subtítulo de una fila de la paleta.
    pub fn palette_detail_size(self) -> Pixels {
        self.text_sm()
    }

    /// Tamaño de la etiqueta de tipo de una fila de la paleta.
    pub fn palette_meta_size(self) -> Pixels {
        self.text_xs()
    }

    /// Altura de una fila de la sidebar.
    pub fn row_height(self) -> Pixels {
        px(self.unit() * 1.75)
    }

    /// Altura de una fila de dos líneas del panel derecho.
    pub fn dock_row_height(self) -> Pixels {
        px(self.unit() * 3.0)
    }

    /// Cuadrado del icono de una fila de dos líneas del panel derecho.
    pub fn dock_row_icon(self) -> Pixels {
        px(self.unit() * 1.9)
    }

    /// Ancho de la pastilla con el número de un puerto (cinco cifras).
    pub fn port_chip_width(self) -> Pixels {
        px(self.unit() * 3.9)
    }

    /// Ancho máximo de la barra de estado de un stack.
    pub fn stack_meter_width(self) -> Pixels {
        px(self.unit() * 10.0)
    }

    /// Ancho visual de la sidebar a partir del valor guardado en sesión.
    ///
    /// La sesión conserva el ancho en la base histórica de 14 px; la UI lo
    /// proyecta con el tamaño de fuente activo para que la sidebar crezca en
    /// `rem` al cambiar la escala.
    pub fn sidebar_width(self, stored: f32) -> Pixels {
        px(stored * self.unit() / 14.0)
    }

    /// Altura de una tarjeta de terminal en la sidebar.
    pub fn sidebar_tab_height(self) -> Pixels {
        px(self.unit() * 3.0)
    }

    /// Botón redondo de agente en el pie de la sidebar: deja aire entre el
    /// icono y el anillo de cuota.
    pub fn quick_launch_button(self) -> Pixels {
        px(self.unit() * 1.75)
    }

    /// Ancho fijo de la ficha lateral de una terminal de la sidebar.
    pub fn sidebar_peek_width(self) -> Pixels {
        px(self.unit() * 21.5)
    }

    /// Columna de las claves («Perfil», «Directorio») de la ficha lateral.
    pub fn sidebar_peek_key_width(self) -> Pixels {
        px(self.unit() * 5.5)
    }

    /// Barra de cuota de la ficha lateral.
    pub fn sidebar_peek_meter_width(self) -> Pixels {
        px(self.unit() * 6.0)
    }

    /// Icono de perfil dentro de una tarjeta de terminal.
    pub fn sidebar_tab_icon(self) -> Pixels {
        px(self.unit() * 1.5)
    }

    /// Carril fijo para el icono o el chevron de una fila de la sidebar.
    pub fn sidebar_icon_lane(self) -> Pixels {
        px(self.unit() * 1.75)
    }

    /// Ancho mínimo para mostrar el atajo dentro del botón de nueva terminal.
    ///
    /// La fila de acciones incluye el botón de carpeta y su menú, y la etiqueta
    /// creció con la escala de controles: el atajo solo cabe cuando la sidebar
    /// deja sitio para el texto completo. Por debajo queda en el tooltip.
    pub fn sidebar_actions_compact_width(self) -> Pixels {
        px(self.unit() * 24.0)
    }

    /// Altura de la barra de título propia.
    ///
    /// Es la altura de la barra de título del SO (32 px lógicos en Windows) y
    /// no depende de la fuente de la UI.
    pub fn titlebar_height(self) -> Pixels {
        px(32.0)
    }

    /// Ancho de cada control de ventana (minimizar, maximizar, cerrar).
    ///
    /// Sigue la medida de la barra nativa de Windows (46 px lógicos).
    pub fn titlebar_control_width(self) -> Pixels {
        px(46.0)
    }

    /// Tamaño del texto de la barra de título, al estilo del SO.
    pub fn titlebar_font_size(self) -> Pixels {
        px(12.0)
    }

    /// Espaciado horizontal de la barra de título.
    pub fn titlebar_padding(self) -> Pixels {
        px(8.0)
    }

    /// Separación entre el icono de la app y su nombre.
    pub fn titlebar_gap(self) -> Pixels {
        px(8.0)
    }

    /// Icono de la app en la barra de título.
    pub fn titlebar_icon(self) -> Pixels {
        px(16.0)
    }

    /// Lado del botón que alterna la sidebar.
    pub fn titlebar_button(self) -> Pixels {
        px(24.0)
    }

    /// Icono del botón que alterna la sidebar.
    pub fn titlebar_button_icon(self) -> Pixels {
        px(14.0)
    }

    /// Icono de minimizar, maximizar y cerrar.
    pub fn titlebar_control_icon(self) -> Pixels {
        px(10.0)
    }

    /// Hueco reservado a los semáforos nativos de macOS.
    ///
    /// GPUI los coloca en `(9, 9)`: tres botones de 12 px con 8 px entre ellos
    /// más un margen hasta el logo. Son chrome del SO y no escalan con la fuente.
    pub fn titlebar_traffic_lights_width(self) -> Pixels {
        px(72.0)
    }

    /// Ancho máximo del título central `{proyecto}/{terminal}`.
    ///
    /// Es chrome de ventana, así que no depende de la fuente de la UI. Si el
    /// hueco libre es menor, el título se recorta por debajo de este tope.
    pub fn titlebar_title_max(self) -> Pixels {
        px(480.0)
    }

    /// Icono extrapequeño (indicador de estado).
    pub fn icon_xs(self) -> Pixels {
        px(self.unit() * 0.625)
    }

    /// Icono pequeño (chevrons, cierre de pestaña).
    pub fn icon_sm(self) -> Pixels {
        px(self.unit() * 0.75)
    }

    /// Icono medio (filas, botones).
    pub fn icon_md(self) -> Pixels {
        px(self.unit() * 0.875)
    }

    /// Icono de la barra de pestañas; iguala el tamaño del texto para que el
    /// icono del shell no quede diminuto dentro del chip.
    pub fn tab_icon(self) -> Pixels {
        px(self.unit())
    }

    /// Icono grande (cabeceras, empty states).
    pub fn icon_lg(self) -> Pixels {
        px(self.unit() * 1.125)
    }

    /// Icono de empty state.
    pub fn icon_xl(self) -> Pixels {
        px(self.unit() * 1.5)
    }

    /// Radio pequeño (chips).
    pub fn radius_sm(self) -> Pixels {
        px(self.unit() * 0.25)
    }

    /// Radio medio (botones, filas).
    pub fn radius_md(self) -> Pixels {
        px(self.unit() * 0.375)
    }

    /// Radio grande (modales, paneles).
    pub fn radius_lg(self) -> Pixels {
        px(self.unit() * 0.5)
    }

    /// Radio de filas y tarjetas de las barras laterales: el mismo que el de
    /// los paneles, para que el resaltado case con sus esquinas.
    pub fn item_radius(self) -> Pixels {
        self.radius_lg()
    }

    /// Radio de píldora.
    pub fn radius_full(self) -> Pixels {
        px(9999.0)
    }

    /// Padding interior de un panel.
    pub fn panel_padding(self) -> Pixels {
        px(self.unit() * 0.5)
    }

    /// Hueco entre paneles.
    pub fn panel_gap(self) -> Pixels {
        px(self.unit() * 0.25)
    }

    /// Línea de 1 px físico para bordes y hairlines.
    pub fn hairline(self) -> Pixels {
        self.phys(1.0)
    }

    /// Grosor del indicador de la pestaña activa y de la tarjeta enfocada.
    pub fn tab_indicator(self) -> Pixels {
        px(self.unit() * 0.125).max(self.hairline())
    }

    /// Grosor del divisor entre paneles.
    pub fn splitter(self) -> Pixels {
        px(self.unit() * 0.125).max(self.hairline())
    }

    /// Desplazamiento de un chevron de overflow de pestañas.
    pub fn tab_scroll_step(self) -> Pixels {
        px(self.unit() * 7.5)
    }

    /// Banda junto al borde de la tab strip que activa el auto-scroll.
    pub fn drag_edge(self) -> Pixels {
        px(self.unit() * 1.75)
    }

    /// Paso de auto-scroll durante un drag de pestaña.
    pub fn drag_nudge(self) -> Pixels {
        px(self.unit() * 1.25)
    }

    /// Franja desde el borde de un panel en la que soltar una pestaña divide.
    pub fn tab_drop_edge_ratio(self) -> f32 {
        0.25
    }

    /// Grosor del indicador de inserción entre pestañas.
    pub fn tab_insert_width(self) -> Pixels {
        px(self.unit() * 0.125).max(self.hairline())
    }

    /// Diámetro del punto de estado de una pestaña o fila.
    pub fn status_dot(self) -> Pixels {
        px(self.unit() * 0.5)
    }

    /// Carril y diámetro del punto de estado ajustados a la rejilla física y
    /// con la misma paridad: así el punto cae justo en el centro del carril
    /// (y del anillo que late alrededor) en cualquier escala.
    pub fn status_dot_lane(self) -> (Pixels, Pixels) {
        let scale = self.display_scale;
        let lane = (self.unit() * 0.75 * scale).round().max(3.0);
        let mut dot = (f32::from(self.status_dot()) * scale).round().max(2.0);
        if (lane - dot) % 2.0 != 0.0 {
            dot -= 1.0;
        }
        (px(lane / scale), px(dot / scale))
    }

    /// Píldora de paso («1 Perfil»): alto de la píldora y diámetro de su
    /// insignia numerada. Todo en píxeles físicos enteros, con el mismo
    /// hueco entre el borde (un píxel físico) y la insignia arriba y abajo:
    /// así el círculo queda centrado a cualquier escala.
    pub fn step_pill(self) -> (Pixels, Pixels) {
        let scale = self.display_scale;
        let badge = (self.unit() * scale).round().max(6.0);
        let inset = (self.unit() * 0.25 * scale).round().max(1.0);
        let border = scale.round().max(1.0);
        let pill = badge + 2.0 * (inset + border);
        (px(pill / scale), px(badge / scale))
    }

    /// Sangría por nivel de una fila de lista (sidebar en árbol).
    pub fn list_indent(self) -> Pixels {
        px(self.unit())
    }

    /// Ancho de un carril del grafo de git.
    pub fn graph_lane(self) -> Pixels {
        px(self.unit() * 0.875)
    }

    /// Radio del nodo de un commit en el grafo de git.
    pub fn graph_node(self) -> Pixels {
        px(self.unit() * 0.25)
    }

    /// Grosor de las líneas del grafo de git.
    pub fn graph_stroke(self) -> Pixels {
        self.phys((self.unit() / 8.0).max(1.0))
    }

    /// Ancho y alto de la pista de un switch.
    pub fn switch_track(self) -> (Pixels, Pixels) {
        (px(self.unit() * 2.0), px(self.unit() * 1.125))
    }

    /// Margen entre la pista de un switch y su botón.
    pub fn switch_inset(self) -> Pixels {
        px(self.unit() * 0.125)
    }

    /// Sombra de las tarjetas de lienzo (paneles): corta y suave.
    pub fn elevation_canvas(self, color: Hsla) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color: color.opacity(0.6),
                offset: point(px(0.0), self.hairline()),
                blur_radius: px(self.unit() * 0.15),
                spread_radius: px(0.0),
                inset: false,
            },
            BoxShadow {
                color,
                offset: point(px(0.0), px(self.unit() * 0.15)),
                blur_radius: px(self.unit() * 0.75),
                spread_radius: px(0.0),
                inset: false,
            },
        ]
    }

    /// Sombra de overlays (paleta, menús, diálogos, avisos): profunda.
    pub fn elevation_overlay(self, color: Hsla) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                color,
                offset: point(px(0.0), px(self.unit() * 0.25)),
                blur_radius: px(self.unit() * 0.75),
                spread_radius: px(0.0),
                inset: false,
            },
            BoxShadow {
                color,
                offset: point(px(0.0), px(self.unit() * 1.0)),
                blur_radius: px(self.unit() * 2.5),
                spread_radius: px(-self.unit() * 0.25),
                inset: false,
            },
        ]
    }

    /// Halo exterior del panel enfocado.
    pub fn focus_glow(self, color: Hsla) -> BoxShadow {
        BoxShadow {
            color,
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(self.unit() * 0.6),
            spread_radius: px(0.0),
            inset: false,
        }
    }

    /// Transición corta (hover, aparición de acciones).
    pub fn motion_fast(self) -> Duration {
        Duration::from_millis(120)
    }

    /// Transición base (overlays, cambios de estado).
    pub fn motion_base(self) -> Duration {
        Duration::from_millis(180)
    }

    /// Entrada escalonada de pantallas completas (bienvenida).
    pub fn motion_entrance(self) -> Duration {
        Duration::from_millis(560)
    }

    /// Medio periodo del parpadeo del cursor.
    pub fn cursor_blink(self) -> Duration {
        Duration::from_millis(530)
    }

    /// Canal de chrome entre paneles y alrededor del área central.
    pub fn canvas_gap(self) -> Pixels {
        px(self.unit() * 0.375)
    }

    /// Barra de acento de la fila seleccionada (2 px físicos a 14 px).
    pub fn selection_bar(self) -> Pixels {
        self.phys((self.unit() / 7.0).max(1.0))
    }

    /// Altura de la barra de estado.
    pub fn statusbar_height(self) -> Pixels {
        px(self.unit() * 1.625)
    }

    /// Altura de un elemento (píldora) de la barra de estado.
    pub fn statusbar_item_height(self) -> Pixels {
        px(self.unit() * 1.3)
    }

    /// Ancho del lanzador de terminales y agentes.
    pub fn launcher_width(self) -> Pixels {
        px(self.unit() * 20.0)
    }

    /// Ancho de la barra de cuota de un agente en el lanzador.
    pub fn launcher_quota_width(self) -> Pixels {
        px(self.unit() * 3.25)
    }

    /// Ancho de la ficha de agentes que abre la barra de estado.
    pub fn statusbar_agents_width(self) -> Pixels {
        px(self.unit() * 24.0)
    }

    /// Ancho máximo del contenido de la pantalla de bienvenida.
    pub fn welcome_width(self) -> Pixels {
        px(self.unit() * 40.0)
    }

    /// Grosor del anillo de cuota de los botones de agente.
    pub fn quota_ring_width(self) -> Pixels {
        self.phys((self.unit() * 0.15).max(2.0))
    }

    /// Grosor de la barra de progreso fina.
    pub fn progress_height(self) -> Pixels {
        self.phys((self.unit() * 0.15).max(2.0))
    }

    /// Alto de la primera línea de una tarjeta de la sidebar (icono, título,
    /// estado): cabe el botón de cierre extrapequeño.
    pub fn sidebar_card_title_line(self) -> Pixels {
        self.control_height_xs()
    }

    /// Alto de las líneas secundarias de una tarjeta de la sidebar.
    pub fn sidebar_card_line(self) -> Pixels {
        px(self.unit() * 1.0625)
    }

    /// Alto fijo de una tarjeta de terminal o de agente: siempre dos líneas
    /// (título; estado, contexto y tiempo), para que la lista no salte al
    /// cambiar de estado.
    pub fn sidebar_card_height(self) -> Pixels {
        self.spacing_xs() * 2.0
            + self.sidebar_card_title_line()
            + self.sidebar_card_line()
            + self.spacing_xxs()
            + self.hairline() * 2.0
    }

    /// Lado de un botón de los raíles laterales.
    pub fn rail_button(self) -> Pixels {
        self.control_height_sm()
    }

    /// Ancho de los raíles de iconos (sidebar plegada y panel derecho).
    pub fn rail_width(self) -> Pixels {
        self.rail_button() + self.spacing_xs() * 2.0
    }

    /// Ancho del popover de notificaciones.
    pub fn notifications_width(self) -> Pixels {
        px(self.unit() * 27.0)
    }

    /// Alto máximo de la lista del popover de notificaciones para un
    /// viewport dado (sin cabecera, filtros ni pie).
    pub fn notifications_max_height(self, viewport: Pixels) -> Pixels {
        (viewport - self.titlebar_height() - self.statusbar_height() - self.spacing_xxl() * 4.0)
            .min(px(self.unit() * 32.0))
            .max(self.control_height_md() * 3.0)
    }

    /// Ancho de la scrollbar overlay en reposo y en hover.
    pub fn scrollbar_width(self, hovered: bool) -> Pixels {
        px(self.unit() * if hovered { 0.5 } else { 0.3 })
    }

    /// Hit-area del divisor entre paneles (el canal de chrome completo).
    pub fn splitter_hit(self) -> Pixels {
        self.canvas_gap()
    }

    /// Redondea una medida lógica a la rejilla del monitor.
    pub fn phys(self, logical: f32) -> Pixels {
        px((logical * self.display_scale).round() / self.display_scale)
    }
}

mod overlay;
mod type_scale;

#[cfg(test)]
mod tests;
