# Progreso

Lo más reciente arriba.

- 2026-12-03: Barra de título en tres zonas. Izquierda, con el ancho de la
  sidebar: semáforos de macOS o botones de Linux a la izquierda (según
  `button_layout`), logo y «Axfterm»; pegados al borde de la sidebar, la lupa
  que abre la paleta y el toggle de la sidebar. Centro: `{proyecto} / {terminal}` arrastrable.
  Derecha: alertas, ajustes y controles de ventana. Se quita la búsqueda de la
  sidebar (lupa, campo, `/` y `sidebar.filter`/`Ctrl+Shift+F`): la paleta ya
  busca terminales.

- 2026-12-03: Sidebar: `IconButton` detiene la propagación del clic, así que
  «+» (nueva terminal) ya no pliega el proyecto y cerrar/quitar no activa la
  fila. Un solo acceso de añadir proyecto en la cabecera: icono de carpeta que
  abre directamente una carpeta local y, pegado, un chevron estrecho con hover
  propio que despliega «Carpeta local…» y, en Windows, «Carpeta de WSL…»; se
  elimina el pie.
  Búsqueda y añadir pasan a tamaño `Sm`.

- 2026-12-03: Elementos de bloque (U+2580–U+259F) pintados como quads en
  `term_view/element/block_glyph.rs` en vez de por la fuente: los logos de
  opencode y Claude Code ya no muestran líneas verticales entre celdas
  (antialiasing en x fraccionaria). Incluye sombras `░▒▓` con alfa y el bloque
  invertido bajo el cursor.

- 2026-12-03: Panel de ajustes (`Ctrl+,`, engranaje en la barra de título):
  Apariencia, Terminal, Perfiles, Atajos y Agentes, con vista previa en vivo,
  guardado con `Ctrl+S` que conserva comentarios (`write_config_checked` en
  segundo plano) y banda de conflicto ante cambios externos. `config.open`
  queda sin atajo por defecto. Componente `SliderField`, `fonts::families` y
  rangos compartidos en `axf_config::ranges`. Escenas `settings*` en Studio.
  `check.ps1` verde.

- 2026-12-03: Fix de Enter en la paleta de comandos: `Keymap::install` hacía
  `clear_key_bindings` y borraba los atajos de `gpui-kit` (Enter, Backspace,
  flechas de los campos de texto). Ahora se capturan en la primera instalación
  y se reponen antes de los atajos de la app. `check.ps1` verde.

- 2026-12-03: Rediseño visual «capas con profundidad» (fases 0–5 del plan).
  Tokens de capa derivados del tema (`chrome`, `accent_soft`, `shadow`…),
  métricas de elevación y movimiento, paneles como tarjetas, tira de pestañas
  en píldora, titlebar con buscador, paleta con secciones y resaltado, sidebar
  con resumen de agentes, búsqueda y tarjetas ricas, barra de estado,
  bienvenida en paneles vacíos, cursor con parpadeo/hueco y scrollbar overlay
  arrastrable. Studio mínimo (`scripts/studio.ps1`) con capturas de 10
  escenas. `check.ps1` verde y build release OK.

- 2026-12-03: Fix del panic «this method can only be called during paint» al
  ejecutar opencode: el cursor de ratón de `OSC 22` se guarda en
  `RenderState` y se aplica en `paint` sobre el hitbox del grid. Fix de los
  overlays (paleta, diálogo WSL): el fondo ocluye el ratón y cierra con clic
  fuera, y la terminal ignora teclas y texto si no tiene el foco.

- 2026-12-02: M0–M6 implementados en código. `scripts/check.ps1` verde
  (fmt, clippy `-D warnings`, 366 tests). Verificado a mano: ventana con barra
  de título propia, sidebar con filtro, arranque que abre las carpetas de la
  línea de comandos o una terminal nueva, y pwsh funcionando en un panel.
  Pendiente de verificar a mano: splits y drag & drop, paleta, diálogo WSL,
  hot reload de tema, restaurar sesión y el spike de agentes con los CLIs
  reales (claude, opencode, copilot, gemini, codex, agy).
- 2026-12-02: M0 iniciado — workspace, toolchain, scripts y crates portados
  (aplanados desde Axfterm).
