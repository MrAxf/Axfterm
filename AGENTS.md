# AGENTS.md — Axfterm

Terminal workspace nativo, rápido y keyboard-first para Windows (macOS/Linux
después), en Rust 2024 sobre GPUI. Agrupa las terminales por proyecto en una
sidebar, con grupos de paneles divididos estilo VS Code (cada panel con sus
propias pestañas) y detecta agentes de IA (opencode, Copilot, Claude Code, agy,
Gemini, Codex y agentes definidos por el usuario) con su estado.

Es una reescritura de la Axfterm original (v0.1–v0.3), que se conserva en la
rama `legacy` y en los tags `v0.x`: se portaron las piezas sólidas (motor
PTY/VT, OSC, temas, iconos, `PaneTree`, config) y se reescribieron la app y la
UI. El código original es solo referencia; este workspace no depende de él.

## Regla de organización (no negociable)

1. **Módulos por responsabilidad, nunca por tamaño.** Prohibido `include!()`
   de código Rust y ficheros numerados (`01_foo.rs`). Si un fichero crece, se
   extrae un submódulo cuyo nombre diga lo que hace (`pane/tab_strip.rs`,
   `engine/frame.rs`). Guía blanda: 400–600 líneas; un fichero más largo con
   una sola responsabilidad clara es preferible a un corte artificial.
2. **Tests junto al módulo** en `#[cfg(test)] mod tests`; si son muy largos,
   `foo/tests.rs`. Código de test o benchmark nunca en rutas de producción:
   va tras `#[cfg(test)]` o la feature `testing`.
3. **Una vista GPUI = una `Entity` propia** con su estado (`WorkspaceView`,
   `SidebarView`, `PaneGroupView`, `PaneView`, `TerminalView`, `Palette`,
   `SshDialog`, `SshWizard`, `AskpassDialog`, `FolderBrowser`, `LauncherPopover`,
   `RightDockView`, `ExplorerView`, `ContainersView`, `PortsView`, `GitView`). Se
   comunican por eventos y por el modelo compartido. No existe un "Shell" dios.
4. **Tablas en vez de `match` disperso** para conocimiento de dominio (agentes,
   candidatos de perfiles, reglas de apertura de archivos, iconos por tipo).

## Crates

| Crate | Paquete | Responsabilidad | Puede depender de |
|---|---|---|---|
| `crates/core` | `axf_core` | PTY, motor VT (alacritty), OSC, snapshot/damage, paleta ANSI, paths | — |
| `crates/agents` | `axf_agents` | registro de agentes, escaneo de procesos, máquina de estados | — |
| `crates/config` | `axf_config` | rutas, esquema TOML, perfiles + descubrimiento, escritura atómica, watcher | — |
| `crates/files` | `axf_files` | árbol de archivos local/WSL, filtros, reglas de apertura por tipo, plantillas de comando, watcher | `config`, `core` |
| `crates/containers` | `axf_containers` | CLI de contenedores local/WSL, inspección, pertenencia a proyectos, árbol de Compose | `files` |
| `crates/git` | `axf_git` | CLI git local/WSL, estado porcelain, numstat, worktrees, instantáneas de agente, vigilancia de `.git` | `files` |
| `crates/ports` | `axf_ports` | puertos TCP en escucha (tabla de sockets del sistema), URL, pertenencia por árbol de procesos, cierre del proceso dueño, puertos dentro de WSL | `files` |
| `crates/ipc` | `axf_ipc` | named pipe local con DACL de dueño y tokens por pestaña | — |
| `crates/control` | `axf_control` | control desde las terminales: protocolo, servidor y cliente | `ipc` |
| `crates/cli` | `axf_cli` | binario `axf`: órdenes, salida y esperas | `control` |
| `crates/askpass` | `axf_askpass` | askpass de `ssh`: named pipe local con tokens por pestaña que lleva cada prompt de contraseña/passphrase al modal y la respuesta de vuelta, sin guardarla; modo cliente del ejecutable | `ipc` |
| `crates/workspace` | `axf_workspace` | proyectos, `PaneTree`, paneles, pestañas, foco, sesión | `config`, `core` |
| `crates/ui` | `axf_ui` | **único que declara `gpui-kit`**; temas, métricas, iconos, componentes | — |
| `crates/term_view` | `axf_term_view` | `TerminalView`/`TerminalElement`, input, IME, ratón, selección | `core`, `ui` |
| `crates/app` | `axfterm` | binario: ventana, sidebar, paneles, acciones, keymap, paleta | todos |

`core`, `agents`, `config`, `files`, `containers`, `git`, `ports`, `ipc`, `control`, `cli`, `askpass` y `workspace` no conocen GPUI. Todo GPUI se importa
como `axf_ui::gpui`.

## Restricciones de producto

1. UI y terminal comparten tema. Sin colores literales fuera de `crates/ui/src/theme/`.
2. Todo tamaño se deriva del tamaño base de fuente (`metrics.rs`).
3. El teclado manda: toda acción tiene atajo configurable.
4. Con una terminal enfocada, una tecla sin binding va al PTY.
5. Nunca bloquear el hilo de UI: PTY, disco, procesos y red fuera de él.
6. Windows primero; código de plataforma tras `cfg` o adaptadores.
7. Sin telemetría ni red. Detección de agentes local.
8. Cada proyecto tiene su propio layout de paneles; se ve el del proyecto actual y
   los demás siguen en marcha ocultos. Se elige en la sidebar (o con atajo); sin
   selector de proyecto en el área central.

## Convenciones

- `rustfmt` por defecto; crates con prefijo `axf_`.
- Errores tipados con `thiserror` en bordes; `anyhow` solo en `app` y tests.
- Sin `unwrap`/`expect` en runtime. Sin `unsafe` sin comentario `SAFETY:`.
- `tracing` para logs; nada de `println!`.
- `#[expect]` en vez de `#[allow]` cuando sea posible.
- Comentarios y docs en español.

## Calidad

```powershell
pwsh -File scripts/check.ps1                       # fmt + clippy -D warnings + test
pwsh -File scripts/cargo-low.ps1 build --release
pwsh -File scripts/cargo-low.ps1 test -p axf_core  # un crate
```

Usar siempre el wrapper `scripts/cargo-low.ps1` (prioridad baja, serializado),
ejecutado desde la raíz del repo.

## Control desde las terminales

`axf` solo funciona dentro de una terminal de Axfterm (`AXFTERM_ENV=1`). La app
lo busca junto a su ejecutable: en desarrollo, compilar también `-p axf_cli`. La
skill pública está en `skills/axfterm/`; si cambian las órdenes, se actualiza.
Ni tokens, ni prompts, ni texto de terminales van al log.

## Estado y plan

Plan e hitos en `docs/plan.md`; progreso en `docs/progress.md` (lo más
reciente arriba).
