# Plan: reescritura de Axfterm

> Nota: la reescritura se desarrolló en `axf-term/` y desde la 0.4.0 ocupa la
> raíz del repo; la Axfterm original está en la rama `legacy`.

## Contexto

Axfterm (v0.3.0, `C:\Proyectos\axfterm`) ya hace casi todo lo pedido, pero:
- **Organización deficiente**: `crates/app` es un único `Shell` de ~12 300 líneas troceado en 37 ficheros numerados pegados con `include!()` (`shell_parts/01_max_tabs.rs`, …), con nombres que no corresponden al contenido. El mismo patrón aparece en `terminal`, `agents`, `config` y `workspace`.
- **Fugas de dependencias**: `terminal` depende de `axf_ui` (GPUI) solo por `TerminalPalette`; `workspace` depende de `terminal` solo por `paths::normalize`.
- **Agentes hardcodeados**: solo opencode/copilot (`agents/src/process.rs:160`, `model_parts/01_agentsessionid.rs:10`, `config … AGENT_PROFILE_KEYS`).
- **Descubrimiento incompleto**: sin fish/zsh/MSYS en Windows, sin pwsh en Unix; el fallback de Git Bash cae en `System32\bash.exe` (WSL).
- **UI** que no convence al usuario (barra de título separada, botón grande «Nueva terminal», filas de 2 líneas, segmentado Todas/Agentes).

Decisiones del usuario: reescritura en la carpeta vacía `C:\Proyectos\axfterm\axf-term`; **portar lo sólido** y reescribir app/UI; UI **compacta tipo Zed/Linear** con **pestañas propias en cada panel** (grupos estilo VS Code); detectar **opencode, Copilot, Claude Code, agy (Antigravity), Gemini, Codex** y agentes definidos por el usuario; v1 incluye **restaurar sesión** (sin paleta grande ni MSI; config por `config.toml` con hot reload). El panel de ajustes visual se añadió después (ver «Panel de ajustes»).

## Principios de organización (la regla nueva)

1. **Módulos por responsabilidad, nunca por tamaño.** Prohibido `include!()` de código y ficheros numerados. Si un fichero crece, se extrae un submódulo con nombre de lo que hace (`pane/tab_strip.rs`, `pane/drop_zone.rs`). Guía blanda ~400–600 líneas, sin chequeo automático que fuerce cortes artificiales.
2. **Una vista GPUI = una `Entity` propia** con su estado: `WorkspaceView`, `SidebarView`, `PaneGroupView`, `PaneView`, `TerminalView`, `Palette`. Se comunican por eventos (`EventEmitter`) y el modelo compartido `Entity<Workspace>`; no hay un "Shell" dios.
3. **Núcleo sin GPUI**: `core`, `agents`, `config`, `workspace` compilan y se testean sin GPUI.
4. **Tablas en vez de `match` disperso**: agentes y perfiles se describen con datos.
5. Se mantienen las restricciones de producto de `AGENTS.md` (tema único UI+terminal, métricas derivadas de la fuente, teclado manda, foco decide, nunca bloquear UI, Windows primero, sin red).

## Estructura

Workspace Cargo propio en `axf-term/Cargo.toml` (resolver 3, edition 2024, MSRV 1.85, lints estrictos copiados del actual). El workspace padre usa `crates/*`, así que no lo captura; si Cargo protesta se añade `exclude = ["axf-term"]` al padre.

```
axf-term/
  Cargo.toml  rust-toolchain.toml  .cargo/config.toml  AGENTS.md  NOTICE
  scripts/check.ps1  scripts/cargo-low.ps1        (copiados, sin el chequeo de 500 líneas)
  crates/
    core/        axf_core      — PTY, motor VT, OSC, snapshot/damage, input encoding, paleta ANSI (sin GPUI)
    agents/      axf_agents    — registro de agentes, escaneo de procesos, máquina de estados, reconciliación
    config/      axf_config    — rutas, esquema, perfiles + descubrimiento, temas (datos), escritura atómica, watcher
    files/       axf_files     — árbol de archivos local/WSL, filtros, reglas de apertura, watcher (sin GPUI)
    workspace/   axf_workspace — proyectos, PaneTree, paneles, pestañas, foco, sesión
    ui/          axf_ui        — único que declara gpui-kit; tema→GPUI, métricas, iconos Tabler/simple-icons, componentes
    term_view/   axf_term_view — TerminalView + TerminalElement (render, IME, ratón, selección, pegado)
    app/         axfterm       — binario: ventana, sidebar, grupos de paneles, acciones, keymap, paleta mínima
```

Dependencias: `app → todo`; `term_view → {core, ui}`; `workspace → {config}`; `agents → {core}` (solo tipos de `ProgramStatus`); `ui → {config}` (tipos de tema); `core`, `config` sin dependencias internas. Utilidad común de escritura atómica/backup/timestamp vive en `config::fs_util` y la usa `workspace`.

## Qué se porta (copiar + reorganizar) desde `C:\Proyectos\axfterm\crates\`

| Origen | Destino | Nota |
|---|---|---|
| `terminal/src/session_parts/01_spawnspec.rs` | `core/src/pty/{spawn,reader,waiter,kill}.rs` | hilos lector/waiter, `taskkill /T` |
| `terminal/src/engine_parts/01–02` | `core/src/engine/{core,frame,parser_thread}.rs` | canal `bounded(2)` de frames, `BATCH_LIMIT`, back-pressure |
| `terminal/src/engine_parts/03` | `core/src/osc/{scanner,program_status,notify}.rs` | `OscScanner` + parser OSC 7501/9/777/1337/7 |
| `engine_parts/04` (`EngineBench`, `CaptureWriter`) | `core/src/testing.rs` tras feature `testing` | fuera del código de producción |
| `terminal/src/{snapshot,input,mouse,paste,paths,ime}.rs` | `core/` (snapshot, input, paste, paths) y `term_view/` (mouse, ime) | se copian casi tal cual |
| `terminal/src/view_parts/*` | `term_view/src/{view,element,paint,cache,drop}.rs` | reorganizado por responsabilidad |
| `ui::theme::TerminalPalette` | `config::theme::AnsiPalette` | rompe la fuga GPUI |
| `agents/src/process.rs` (`agents_for`, BFS con poda) | `agents/src/process/{scan,tree}.rs` | matcher pasa a usar el registro |
| `agents/src/model_parts/01` | `agents/src/session.rs` | `AgentSession` y transiciones; reglas propias de cada agente vía registro |
| `app/.../08_reconcile_agents.rs` | `agents/src/reconcile.rs` | sin `truncate(1)`: varias sesiones por pestaña de verdad |
| `config/src/{paths,watch}.rs`, `write_parts/*`, tokenizer y WSL de `profiles_parts/` | `config/src/{paths,watch,write,profiles/{tokenize,discover,wsl}}.rs` | |
| `workspace/src/{ids,layout,tab}.rs`, `session_parts/*` | `workspace/src/...` | `PaneTree` intacto + vecino direccional nuevo; `SidebarState` sale del modelo a `app` |
| `ui/assets/themes/*.toml` (6 temas), `ui/theme/document_parts` (tokens derivados + tests WCAG) | `ui/assets/themes/`, `config/src/theme/` | One Dark, Monokai, Cobalt2 + variantes light |
| `ui/assets/icons/tabler/*`, `simple/*`, `ui/src/assets.rs`, `metrics_parts/` | `ui/` | se añaden iconos de marca para Claude, Gemini, Codex/OpenAI y Antigravity si existen en simple-icons; si no, Tabler |
| `terminal/tests/fixtures/fake-agent.{sh,ps1}`, `tests/vt.rs`, tests de `layout.rs`, tokenizer, WSL, migraciones | mismos crates | |

Lo que **no** se porta: `Shell`/`shell_parts`, Studio, galería, instancia única, migraciones v1→v2 (esquema nuevo empieza en v1).

El empaquetado (icono embebido, zip portable y MSI con el mismo `UpgradeCode` que la original) sí se porta desde 0.4.0: ver `docs/release.md`.

## Diseño de funcionalidades nuevas

### Registro de agentes (`agents/src/registry.rs`)
```rust
pub struct AgentSpec {
    id: &'static str, label: &'static str, icon: IconRef,
    binaries: &'static [&'static str],        // claude, agy, gemini, codex, opencode, copilot…
    script_markers: &'static [&'static str],  // "@anthropic-ai/claude-code", "@google/gemini-cli", "@openai/codex"…
    helpers: &'static [&'static str],         // procesos a podar (opencode-pty, copilot-runtime)
    resume_args: &'static [&'static str],     // --continue / resume
    title_hints: TitleHints,                  // patrones de título OSC 0/2 que indican trabajando/espera
}
```
- Built-ins: opencode, copilot, claude-code, agy, gemini, codex. Extensible por `[[agents.custom]]` en `config.toml` (id, label, binaries, script_markers, icon).
- Señales por prioridad: OSC 7501 → OSC 9/777 (notificación = `NeedsAttention`) → BEL → título de ventana (spinner/indicadores de cada CLI) → tasa de salida/quiescencia → salida del proceso. Los patrones exactos de título/notificación de Claude Code, agy, Gemini y Codex se validan en un **spike** con los CLIs reales antes de fijarlos en la tabla.
- Estados igual que ahora (`Idle, Working, NeedsAttention, Finished, Error, Stopped`, misma prioridad); el escaneo `sysinfo` corre en un hilo de fondo cada ~1 s y publica por canal.

### Perfiles y autodetección (`config/src/profiles/discover.rs`)
Tabla de candidatos por plataforma, en segundo plano y escrita una sola vez:
- Windows: pwsh (PATH + `%ProgramFiles%\PowerShell\7`), Windows PowerShell, cmd, Git Bash (registro `HKLM\SOFTWARE\GitForWindows`, `Program Files`, `(x86)`, `%LOCALAPPDATA%`; **nunca** `System32\bash.exe`), MSYS2 bash/zsh/fish (`C:\msys64`), nu, distros WSL (`wsl -l -q`, UTF-16, timeout).
- Unix: `$SHELL`, bash, zsh, fish, nu, pwsh, sh.
- Icono: marca simple-icons/Tabler por id conocido; extracción de icono de `.exe` aplazada.

### Workspace y UI
- **Ventana**: barra de título fina personalizada en tres zonas: a la izquierda, con el ancho de la sidebar, controles de ventana de ese lado (macOS, Linux configurado así), marca, nombre y, juntos en el borde de la sidebar, botón de la paleta y toggle; en el centro `{proyecto} / {terminal}`; a la derecha alertas, ajustes y controles de ventana. Sin pestañas en la barra de título. La búsqueda de terminales vive solo en la paleta.
- **Grupos de paneles estilo VS Code**: `PaneGroupView` renderiza el `PaneTree`; cada `PaneView` tiene **su propia tira de pestañas** (icono de perfil/agente, título, punto de estado, cerrar en hover, `+` con menú de perfiles). Split por atajo (`Ctrl+\`, `Ctrl+Shift+\`), por menú contextual y arrastrando una pestaña a los bordes (zonas 25 %, geometría pura testeada en `app/src/pane/drop_zone.rs`). Divisores redimensionables, foco con borde de acento sutil, navegación direccional `Alt+flechas`.
- **Paneles por proyecto**: cada proyecto tiene su `PaneTree` y su foco (`workspace/project_layout.rs`); solo se ve el del actual y los demás siguen en marcha ocultos. Una terminal no se mueve a los paneles de otro proyecto. Enfocar una pestaña (tarjeta, paleta, aviso, `Ctrl+Shift+A`) selecciona su proyecto. Sin terminales se ve la bienvenida, sin arrancar nada.
- **Sidebar densa**: el proyecto actual va resaltado y los demás atenuados; clic lo selecciona y, si ya es el actual, lo pliega (la flecha siempre pliega); `Ctrl+Alt+RePág`/`AvPág` pasan al anterior/siguiente. Proyectos plegables (`▾ atlas  +`), una línea por terminal: icono, título, punto/glifo de estado (spinner Working, ⚠ atención, ✓ terminado, ✕ error). Acciones en hover (renombrar, cerrar, mover). Filtro segmentado **Todo | Agentes | Shells** + campo de texto (`/` para enfocar). En «Agentes», orden por urgencia. Proyecto plegado muestra el estado más urgente. Pie: «Añadir proyecto» (carpeta local o, solo Windows, carpeta WSL con selector de distro).
- **Paleta mínima `Ctrl+K`**: acciones del registro + saltar a terminal; fuzzy portado de `app/src/fuzzy.rs`.
- **Atajos**: registro único de acciones (`app/src/actions.rs`) del que salen keymap, menú contextual y paleta; `[keymap]` en config con validación de teclas reservadas a la terminal.
- **Notificación**: pestaña/proyecto con atención → badge en sidebar + `Ctrl+Shift+A` salta al siguiente; toast in-app opcional.

### Config y sesión
- `config.toml` v1 nuevo: `[ui] theme, font_*`, `[terminal] default_profile, scrollback_lines`, `[[profiles]]`, `[agents] custom/overrides`, `[keymap]`. Directorio separado `%APPDATA%\axfterm-next\` (y `-dev` en debug) para no chocar con la Axfterm actual. Hot reload con `notify`; error conserva la última config válida.
- `session.json` v2 (la v1, con un árbol compartido, se reparte entre sus proyectos al leerla): proyectos (host Local/WSL, raíz, perfil), proyecto actual, un `PaneTree` por proyecto, paneles, pestañas (`profile_id`, título, cwd), foco, contadores de ID. Al reabrir se relanzan los perfiles en su cwd con su historial (`history/<epoch>-<terminal>.snap`), se vuelve a escribir el texto que quedó sin enviar y se reabre el agente que estaba abierto en su misma sesión (`Tab.resume`: id por OSC 7501, ficheros locales de Claude/Codex o argv). Se controla con `terminal.restore_history` y `agents.resume_on_restore`.

## Hitos (cada uno compila, tests verdes, clippy limpio)

1. **M0 Esqueleto**: workspace, toolchain, lints, `check.ps1`/`cargo-low.ps1`, `AGENTS.md` nuevo con la regla de módulos; `axf_ui` con tema, métricas e iconos portados; ventana vacía con barra de título propia.
2. **M1 Terminal**: `axf_core` + `axf_term_view` portados; una terminal pwsh funcional (IME, ratón, selección, pegado, resize). Tests `vt.rs` verdes.
3. **M2 Paneles y pestañas**: modelo `Workspace`, `PaneGroupView`/`PaneView` con tira de pestañas por panel, split, drag & drop, cerrar/colapsar, foco y navegación por teclado.
4. **M3 Perfiles y config**: esquema, descubrimiento nuevo, `+` con menú de perfiles, hot reload, temas intercambiables en caliente.
5. **M4 Sidebar y proyectos**: proyectos locales y WSL, sidebar densa, filtro Todo/Agentes/Shells.
6. **M5 Agentes**: spike con CLIs reales → registro, escaneo en fondo, reconciliación, estados en sidebar y pestañas, salto a atención.
7. **M6 Paleta, keymap y sesión**: `Ctrl+K`, `[keymap]`, guardar/restaurar sesión.
8. **M7 Lanzar agentes**: abrir el CLI de un agente en el proyecto actual
   (pestaña nueva con el shell del perfil + comando escrito al estar listo).
   Accesos: `agents.open_*` (`Ctrl+Alt+Shift+1…5`; no `Ctrl+Alt+N`, que es
   AltGr en teclados ES), paleta («Abrir agente: …», incluye agentes de
   usuario; Gemini solo se detecta, `launchable: false` en la tabla), sección «Agentes» en el menú del `+` del panel y lanzador del
   proyecto actual desde el pie de la sidebar (o `A` sobre una fila). Comandos: `[profiles.agent_commands]` por perfil y
   `command` en `[[agents.custom]]`. Cuota: anillo en el botón solo con datos
   locales del CLI (hoy Codex, `rate_limits` de sus sesiones JSONL), leída en
   fondo cada 60 s; `[agents] show_quota`. Sin red.

9. **M8 Dock derecho y explorador**: panel derecho abierto/cerrado con un botón en la barra de título alineado con
   su borde izquierdo y una fila de secciones arriba
   (`right_dock.rs`, tabla `PANELS` lista para más vistas) con un explorador
   de archivos del proyecto actual (`explorer/`). Árbol perezoso y
   virtualizado; local con `ignore` (respeta `.gitignore`) y watcher `notify`,
   WSL vía `wsl.exe find`. Arrastrar un archivo a una terminal usa el mismo
   payload `ExternalPaths` que un arrastre desde el Explorador de Windows (en
   Windows gpui no permite arrastrar fuera de la ventana). Reglas de apertura
   por tipo con varias acciones y una predeterminada (`[[files.rules]]` +
   tabla integrada: Docker, Compose, npm, cargo…), ejecutadas en una pestaña
   nueva con marcadores `{path}`, `{dir}`, `{tag}`…; sección «Archivos» en
   Ajustes. Estado (vista abierta, carpetas desplegadas) en la sesión.

10. **M9 Contenedores en el dock**: segunda sección del panel derecho
    (`containers/`) con los contenedores del proyecto actual, sobre el crate
    `axf_containers` (sin GPUI): CLI compatible con Docker (`docker`,
    `podman`) en local o dentro de la distro de un proyecto WSL, `ps` +
    `inspect` en JSON. Pertenencia «desde dónde se ejecutó»: el CLI visto
    colgando de la shell de una pestaña del proyecto (escaneo de procesos),
    la carpeta de Compose (`working_dir`) o un bind mount bajo la raíz; los
    stacks de Compose se muestran en árbol. Si Docker no responde, estado
    vacío con el motivo, Reintentar y espera creciente. Logs, shell, inspect
    y Compose up/down en pestañas nuevas; arrancar/detener/reiniciar/pausar/
    eliminar en segundo plano; puertos publicados en el navegador. Solo se
    consulta el CLI con la sección a la vista; `[containers]` en config y
    sección «Contenedores» en Ajustes.

11. **M10 Puertos en el dock**: tercera sección del panel derecho (`ports/`)
    con los puertos TCP en escucha, sobre el crate `axf_ports` (sin GPUI):
    tabla de sockets del sistema (`GetExtendedTcpTable` en Windows, IPv4 e
    IPv6) agrupada por `(pid, puerto)`. Un puerto es del proyecto si su
    proceso desciende de la shell de una de sus pestañas (directorio de
    procesos del escaneo compartido con los agentes) o, si no, si su
    directorio de trabajo está bajo la raíz; «todos» muestra el equipo entero
    sin los procesos del sistema. Abrir en el navegador (http/https), copiar
    URL o PID, ir a la terminal del proceso y cerrar el proceso y sus hijos
    (`taskkill /T /F`) tras confirmar; los relés (WSL, Docker) no se cierran.
    Solo se lee la tabla con la sección a la vista; `[ports]` en config y
    sección «Puertos» en Ajustes.

12. **M11 Imágenes en línea**: kitty graphics como protocolo principal y
    Sixel de respaldo (`core/src/graphics/`). Las secuencias se recortan antes
    de vte y la imagen se ancla con celdas de relleno que llevan un
    hipervínculo interno, de modo que hereda scroll, historial y borrados de
    alacritty sin estado paralelo. La vista pinta cada tramo recortado. En
    Windows se distribuye la ConPTY de microsoft/terminal: la del sistema
    filtra DCS/APC y contesta DA1 por su cuenta.

13. **M12 Enlaces clicables: URLs y rutas** (hecho, 2026-12-12). Decisiones
    al implementarlo: sin `[files] editor` una ruta se abre con la aplicación
    del sistema y nunca con las reglas (varias ejecutan comandos); Ctrl+clic
    abre sin la barra de confirmación (el tooltip muestra el destino); el
    atajo del modo pistas es `ctrl-shift-l`. Punto de partida: `term_view/src/url.rs`
    detecta `http(s)://` en una sola fila y `Ctrl+clic` lo abre, igual que los
    hipervínculos OSC 8 (`view/mouse.rs`: `link_at`, `url_at`). Falta:
    - **Detección** pura en `term_view/src/links/` (sustituye a `url.rs`):
      `url` (http/https/file), `path` (absolutas Windows `C:\…`, UNC y
      `\\wsl.localhost\…`, Unix `/…`, relativas `./x`, `src/x.rs`) con
      posición en los formatos habituales (`x.rs:42`, `x.rs:42:7`,
      `x.rs(42,7)` de MSVC, `--> x.rs:42:7` de rustc, `File "x.py", line 42`)
      y `logical_line`, que une las filas partidas por ajuste de línea para
      que una URL o ruta larga no se corte. Tests en tabla con salidas reales
      de rustc, cargo, tsc, eslint, pytest, git y Claude Code.
    - **Resolución fuera del hilo de UI**: las relativas contra el cwd de la
      pestaña (OSC 7, ya en `TerminalView::cwd`) y, si no, contra la raíz del
      proyecto. En proyectos WSL las rutas Linux se traducen con
      `axf_files::location`. Solo se marca la ruta si existe (comprobación en
      el executor de fondo, con caché por cwd y caducidad corta).
    - **Respuesta visual**: con `Ctrl` pulsado, la ruta o URL bajo el ratón se
      subraya y el cursor pasa a mano. El tooltip dice qué hará el clic.
    - **Apertura** por evento `TerminalEvent::OpenLink { Url | Path { path,
      line, column } }`, que resuelve `app`. Las URL van al navegador (como en
      Puertos). Las rutas usan la acción predeterminada de
      `axf_files::rules`, y la plantilla gana los marcadores `{line}` y
      `{column}`. `[files] editor` (p. ej. `code -g {path}:{line}:{column}`)
      manda sobre la regla. Una carpeta se revela en el explorador, igual que
      `Ctrl+Shift+clic` sobre cualquier ruta. Los ejecutables y scripts
      (`.exe`, `.bat`, `.ps1`, `.sh`…) nunca se ejecutan con un clic: se
      revelan.
    - **Teclado**: acción `terminal.select_link` (modo pistas, como los hints
      de kitty). Pone una etiqueta de una o dos letras sobre cada enlace
      visible; la letra lo abre y `Shift`+letra lo copia. Atajo
      configurable, elegido sin chocar con teclas que van al PTY.
    - **Config**: `[terminal] link_paths = true` y
      `link_require_ctrl = true`; interruptores en Ajustes › Terminal.

14. **M13 Ligaduras de fuente** (hecho, 2026-12-12). Resultado del spike:
    gpui-kit 0.10 usa `gpui-pre` 0.3.12, y su DirectWrite activa `liga`,
    `clig` y `calt` salvo que `FontFeatures` las ponga a 0. Por eso las
    ligaduras ya se veían con Cascadia Code, CaskaydiaCove o JetBrains Mono.
    Decisiones al implementarlo:
    - **Config** en `[terminal]`, donde vive la fuente del terminal, y no en
      `[ui]`: `font_ligatures = true` por defecto (conserva el aspecto) y
      `font_features = ["ss01", "cv05=2", "-calt"]`. «Desactivado» apaga
      `liga`/`clig`/`calt` de forma explícita, y las features de usuario mandan
      si repiten etiqueta. El interruptor está en Ajustes › Terminal, junto a
      la fuente, con vista previa en vivo.
    - **Pintado**: `GridRow` ya anclaba cada glifo a la columna de su byte. Un
      clúster de N celdas cae en la primera y conserva el *advance* del
      shaper; los tests fijan `calt` y `liga` con clústeres sintéticos.
    - **Cortes**: solo bajo el cursor de bloque. GPUI une los `TextRun` que
      tienen los mismos atributos, así que la fila del cursor se shapea en
      segmentos (antes / celda / después). La caché guarda la columna aislada
      y mover el cursor vuelve a shapear como mucho dos filas. Los cambios de
      color o estilo ya separan el shaping. La selección es un velo
      translúcido y no corta.
    - Studio: escenas `ligatures` y `ligatures-off` con Cascadia Code.

15. **M14 Panel Git en el dock** (hecho, 2026-12-12). Decisiones al
    implementarlo:
    - El estado (rama, archivos, decoraciones) vive en el modelo para todos
      los proyectos (`app/model/git/`): local con watcher de `.git` y del
      árbol (filtrado por el `.gitignore` de la raíz) y sondeo de respaldo
      de 30 s; WSL por sondeo (`refresh_ms` el proyecto actual, 60 s el
      resto). El panel solo añade `numstat` cuando está a la vista.
    - Toda consulta usa `--no-optional-locks` para no quitarle `index.lock` a
      un agente que trabaja, y las rutas van como pathspec
      `:(top,literal)`. En WSL, `wsl.exe -e git` (sin shell).
    - «Conflictos» es el primer grupo, por urgencia. Las carpetas enteras sin
      seguimiento se muestran como una fila.
    - La foto del agente es `git stash create` (un commit suelto, sin tocar
      refs ni árbol) más la lista de sin seguimiento; se toma al pasar a
      trabajando y se compara cada vez que deja de trabajar, de modo que la
      tarjeta acumula toda la sesión del agente.
    - El commit va por stdin (`commit -F -`); Enter en el campo confirma.
      Con nada preparado, el botón se desactiva (no hay «commit de todo»).
    - Ajustes › Git tiene los interruptores; `binary`, `pager` y
      `refresh_ms` se editan en `config.toml`, como en Contenedores.
    - Atajo `ctrl-alt-shift-g`; en la lista, Espacio prepara/quita, Supr
      descarta (con confirmación) y Enter abre el diff.
    - Ampliación (2026-12-13): selector de ramas en la cabecera (cambiar,
      seguir una remota con `switch --track`, crear con `switch -c`),
      «Sincronizar» en segundo plano (fetch, pull si va por detrás, push o
      `push -u`; sin prompts de credenciales, que siguen en pestaña) y
      commit guiado por pasos según Conventional Commits 1.0.0
      (`[git] conventional_commits`). El raíl del dock se reordena
      arrastrando y el orden vive en la sesión.

    Diseño de partida. Cuarta sección del panel derecho
    (`DockPanel::Git` en la tabla `PANELS` de `right_dock/mod.rs`) con su
    propia `Entity` (`app/src/git/`, `GitView`), sobre un crate nuevo
    `crates/git` (`axf_git`, sin GPUI, depende de `files`). Se añade a la
    tabla de crates de `AGENTS.md`.
    - **Backend**: el CLI `git`, en local o dentro de la distro de un proyecto
      WSL (como `axf_containers`), no libgit2. Se usa `status
      --porcelain=v2 -z --branch`, `diff --numstat -z` y `worktree list
      --porcelain`. Errores tipados, y estado vacío con el motivo si no hay
      repo o no hay git.
    - **Vista**: rama, upstream y adelanto/retraso. Los archivos se agrupan en
      «Preparados», «Cambios», «Sin seguimiento» y «Conflictos», con `+/−` por
      archivo, virtualizados. Clic abre el diff en una pestaña nueva
      (`git --no-pager diff --color=always`, o el *pager* de `[git] pager`,
      p. ej. `delta`). Preparar, quitar y descartar (con confirmación) van en
      segundo plano. El commit se escribe en un campo del panel. Push, pull y
      fetch se abren en una pestaña nueva para ver la salida y los prompts de
      credenciales.
    - **Refresco**: watcher sobre `.git/index`, `HEAD` y `refs` más el watcher
      de archivos, con *debounce*. En WSL se consulta con espera creciente.
      Solo se lee con la sección a la vista, salvo el resumen ligero que
      piden el explorador y la sidebar.
    - **Fuera del panel**: decoración git en el explorador (color y letra
      M/A/D/U/C; tokens `git_added`, `git_modified`, `git_deleted` y
      `git_conflict` derivados de `success`/`warning`/`danger`,
      sobrescribibles en el tema) y rama en la fila del proyecto de la
      sidebar.
    - **«¿Qué ha tocado el agente?»**: al lanzar un agente se anota `HEAD` y
      el estado. Al terminar, su tarjeta muestra «+N −M en K archivos», y un
      clic abre el panel Git filtrado a esos cambios.
    - **Acciones**: `git.focus`, `git.refresh`, `git.stage_all`, `git.commit`,
      `git.open_diff`. Config `[git]` (`enabled`, `binary`, `pager`,
      `explorer_decorations`) y sección «Git» en Ajustes.

16. **M15 Buscar en el scrollback** (hecho, 2026-12-15). Encontrar texto en
    la salida de una terminal, incluido el historial restaurado, sin salir
    del teclado. Decisiones al implementarlo:
    - **Motor** (`core/src/engine/search.rs`): `RegexSearch`, `search_next`
      y `RegexIter` de alacritty en el hilo parser, que ya unen las filas
      partidas por ajuste. Literal por defecto (se escapa); mayúsculas con
      bandera en línea `(?i)`/`(?-i)`, que anula el *smart case* de alacritty;
      palabra completa con el límite ASCII `(?-u:\b)`, porque el DFA perezoso
      no admite el de Unicode. Cada frame lleva las coincidencias visibles; el
      recuento (total, índice, marcas) solo viaja al cambiar la consulta, al
      navegar o cuando la vista lo pide. El tope es una constante
      (`MAX_MATCHES`, 10 000), no una opción de config.
    - **Anclaje**: la enfocada se guarda en coordenadas del grid y, tras cada
      lote, se desplaza lo que creció el historial (o lo que alacritty movió
      el viewport para fijarlo si el historial está lleno) y se comprueba que
      sigue coincidiendo; si no, o tras un resize, se reelige la primera
      visible. Al abrir se enfoca la más reciente por encima del final del
      viewport y la vista la centra a un tercio si estaba fuera.
    - **Vista**: `FindBar` (`term_view/src/find/`) es su propia entidad y se
      pinta fuera del árbol de la terminal, así que su campo no hereda el
      contexto `Terminal`. Consulta con *debounce* de 120 ms y recuento tras
      salida nueva cada 250 ms. Velos `search_match` (de `warning`) y
      `search_match_active` (de `accent`, con contorno), sobrescribibles en
      el tema; la scrollbar no se desvanece mientras la barra está abierta y
      lleva las marcas.
    - **Teclado**: `terminal.find` (`ctrl-shift-f`, también en el menú
      contextual) abre o reenfoca la barra con la selección como texto;
      `Intro`/`Mayús+Intro` y `F3`/`Mayús+F3` saltan; `Esc` cierra y, si el
      viewport estaba abajo al abrir, vuelve al cursor. Las teclas de la barra
      viven en el contexto `TerminalFind`: con la barra cerrada no quitan
      nada al PTY (regla 4).
    - **Pantalla alternativa**: sin historial; se busca en lo visible y la
      barra muestra «Solo pantalla visible».
    - Studio: escena `find`.

17. **M16 Perfiles SSH** (hecho). Abrir terminales en máquinas remotas con
    el `ssh` del sistema (OpenSSH de Windows), sin gestionar claves ni
    guardar contraseñas. Axfterm no abre conexiones por su cuenta; solo lanza
    el binario que el usuario ya usa (regla 7).
    - **Login con modal**: cada pestaña SSH lleva `SSH_ASKPASS` (el propio
      ejecutable), `SSH_ASKPASS_REQUIRE=force` y un token propio. `ssh` lanza
      el askpass con el prompt; este lo reenvía por un named pipe local
      (`axf_askpass`, DACL de dueño, sin clientes remotos) y la ventana lo
      muestra en un modal: contraseña, passphrase o confirmación del host.
      La respuesta se envía y se borra; nada se cachea, así que cada sesión
      nueva («Reconectar» en el aviso de fin, `ctrl-shift-r`) vuelve a
      preguntar. Fuera de Windows aún no hay canal y los prompts siguen en la
      terminal.
    - **Perfiles SSH guardados**: `[[profiles]]` con una tabla
      `[profiles.ssh]` (`host`, `user`, `port`, `identity`); el `command` no
      se escribe, se deriva al cargar (`ssh -t [-p N] [-i clave]
      [user@]host` con `[ssh] binary`). Se crean con el asistente «Nuevo
      perfil SSH…» (`ssh.new_profile`, `ssh_wizard/`): origen (a mano o un
      `Host` de `~/.ssh/config`, con `Include`, sin los de `[ssh] exclude`)
      → host → usuario → puerto → clave privada → nombre → resumen. Solo se
      guarda la ruta de la clave. Aparecen en el menú del `+` y en la
      bienvenida (grupo «SSH»), en la paleta y en Ajustes › Perfiles, donde
      «Editar» reabre el asistente.
    - **Proyectos remotos**: `ProjectHost::Ssh { profile }` apunta a un
      perfil SSH (varios proyectos pueden compartirlo) con raíz POSIX remota
      o `~`/`~/…`, desde «Añadir proyecto SSH…» (`project.add_ssh`), en dos
      pasos: elige perfil (o crea uno) y luego la carpeta con el explorador
      compartido con WSL (`folder_browser/`). Para explorar se abre **una**
      sesión `ssh -T … sh` sin ventana que recibe las órdenes por stdin con
      marcas de fin (el OpenSSH de Windows no tiene `ControlMaster`); su login
      va al mismo modal con una etiqueta askpass de exploración, y se corta al
      volver o cerrar. El proyecto se llama como la carpeta elegida (la raíz
      `/`, como el perfil). Las pestañas se lanzan
      con el perfil del proyecto y `"cd <raíz> && exec $SHELL -l"`; la
      restauración de sesión respeta el perfil. Las secciones del dock
      (explorador, Git, contenedores, puertos) muestran «No disponible en
      proyectos SSH» hasta que tengan un adaptador remoto como el de WSL, que
      queda fuera de este hito.
    - **Agentes**: el escaneo local de procesos solo ve `ssh.exe`, así que un
      agente remoto se detecta por OSC 7501 y título, no por proceso. La
      tarjeta indica el host.

18. **M17 Control por CLI** (hecho). `axf` maneja la ventana desde sus propias
    terminales, pensado para agentes de IA.
    - Binario de consola aparte (`crates/cli`): `axfterm.exe` es de subsistema
      gráfico. Canal: named pipe con token por pestaña (`axf_ipc`, compartido
      con askpass; `axf_control`). Sin canal fuera de Axfterm ni en SSH.
    - Entorno por pestaña: `AXFTERM_ENV=1`, ids, canal, token y `AXFTERM_CLI`;
      en WSL cruza por `WSLENV`. `[control] enabled` lo apaga.
    - Las esperas sondean desde el cliente. El prompt se pega en la TUI y solo
      se pulsa Enter si aparece en pantalla.
    - Skill en `skills/axfterm/`; la instala el usuario.
    - Fuera: añadir proyectos, dividir paneles, código de salida de un comando
      suelto (no hay integración de shell).

## Rediseño visual («capas con profundidad»)

Objetivo: que la UI deje de verse plana sin perder la regla de que todo color
sale del tema activo.

- **Tres capas** derivadas del tema (`UiTokens`): *chrome* (barra de título,
  sidebar, barra de estado y canal entre paneles), *lienzo* (cada panel es una
  tarjeta con el fondo de la terminal, radio y sombra) y *elevado* (paleta,
  menús, diálogos, toasts). Tokens nuevos: `chrome*`, `accent_soft`,
  `accent_muted`, `shadow`, `glow`; todos sobrescribibles en el TOML del tema.
- **Foco y selección** con acento translúcido (`accent_soft`) y barra lateral
  de acento; el panel enfocado lleva anillo y halo.
- **Piezas nuevas**: barra de estado (`statusbar.rs`), tarjetas de agente con
  tiempo, motivo de atención y progreso (`sidebar/agent_card.rs`), resumen de
  agentes y búsqueda en la sidebar, paleta con secciones y resaltado,
  bienvenida en paneles vacíos (`panes/welcome.rs`).
- **Terminal viva**: parpadeo del cursor (`terminal.cursor_blink`), bloque
  sólido con el glifo invertido y contorno hueco sin foco; scrollbar overlay
  que aparece con el scroll o el ratón, se arrastra y se desvanece.
- **Studio** (`scripts/studio.ps1`, feature `studio`): arranca la app con un
  fixture de 3 proyectos y agentes en todos los estados, captura escenas fijas
  (6 temas, fuente 12/17, paleta, panel derecho, bienvenida) en `target/studio/shots/` y
  sale. Nunca entra en release.

## Pulido de UI/UX (tras 0.7.0)

Revisión con capturas de Studio; correcciones sin funciones nuevas.

- **Escala tipográfica** con nombre (`metrics/type_scale.rs`: `text_xs` …
  `text_display`, `title_weight`) y anchos de diálogo en
  `metrics/overlay.rs`: las vistas no multiplican `font_size` a mano.
- **Tokens** `divider`, `ghost_hover`/`ghost_active`, `warning_soft` y
  `danger_soft` en lugar de alfas sueltas; `subtle` se aclara hasta 4,5:1
  sobre fondo, chrome y popovers (también en temas de usuario).
- **Estado sin depender del color**: «Terminado», «Error» y «Detenido» se
  pintan con su icono; las pestañas en segundo plano que piden atención se
  tiñen.
- **Encabezados en tipo oración** (`SectionHeader`), no en mayúsculas.
- **Foco**: el anillo del panel y el subrayado de la pestaña activa siguen
  al foco real del teclado, no solo al panel activo del modelo.

### Glosario de la UI

| Término | Qué es |
|---|---|
| terminal | una pestaña (shell o agente); «Nueva terminal», «Cerrar terminal» |
| panel | un grupo de pestañas del proyecto actual en el área central; «Dividir», «Cerrar panel» |
| barra lateral | la lista de proyectos de la izquierda |
| panel derecho | el dock de Archivos, Contenedores y Puertos |
| proyecto | una carpeta de la barra lateral; se añade con «Añadir proyecto…» |

## Panel de ajustes

Overlay centrado (`Ctrl+,`, engranaje de la barra de estado o paleta) con
seis secciones: Apariencia, Terminal, Perfiles, Atajos, Agentes y Archivos.

- **Borrador** puro en `app/src/settings/draft.rs` (sin GPUI ni disco, con
  tests): rangos compartidos con la validación (`axf_config::ranges`), reglas
  de perfiles (ni el último ni el predeterminado se borran) y de atajos
  (`validate_chord`, conflicto explicado con su dueño, `unbind` por id).
- **Vista previa en vivo**: `AppModel.preview` manda en la apariencia mientras
  el panel está abierto; Esc, Descartar o clic fuera la quitan.
- **Guardar** (`Ctrl+S`): `write_config_checked` en el executor de fondo, con
  `toml_edit` conservando comentarios. El modelo adopta lo escrito y, cuando el
  watcher lee el mismo texto, no se aplica dos veces.
- **Cambios externos**: con el borrador limpio se recarga; con cambios aparece
  la banda Recargar / Seguir editando / Sobrescribir y guardar. Nunca se pisa
  el archivo en silencio.
- Fuera del panel: `[[agents.custom]]` y `terminal.cursor_style`.

## Verificación

- `pwsh -File scripts/check.ps1` (fmt + clippy `-D warnings` + tests) y `cargo-low.ps1 build --release` en cada hito.
- Tests puros: `PaneTree` (split/colapso/vecinos), geometría de drop zones, tokenizer, descubrimiento con PATH/registro falsos (incluido el caso `System32\bash.exe`), matcher de agentes con árboles sintéticos para cada CLI (node + script, binario nativo, helpers), máquina de estados, OSC scanner, round-trip de sesión y config.
- Fixtures `fake-agent.{ps1,sh}` ampliados para emitir OSC 9/777, BEL y títulos de cada agente.
- Smoke tests de vistas con el test-support de gpui-kit (abrir pestaña, split, cerrar).
- Gate manual: `cargo run -p axfterm`, abrir pwsh, cmd, Git Bash y una distro WSL; split en 4; arrastrar pestañas entre paneles; abrir `claude`, `opencode`, `copilot`, `gemini`, `codex` y `agy` y comprobar Working → NeedsAttention → foco limpia; cambiar tema en `config.toml` y ver el cambio en caliente; cerrar y reabrir para restaurar la sesión.
