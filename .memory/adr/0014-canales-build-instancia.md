# ADR 0014 — Canales de build y una instancia por directorio de estado

- **Estado**: Aceptado
- **Fecha**: 2026-11-26
- **Decidores**: Juan Andrés

## Contexto

La instancia única usa un mutex y un named pipe con nombres fijos, y todas las
builds comparten `%APPDATA%\axfterm`. En desarrollo eso significa que abrir
`cargo run` mientras la app instalada está en marcha reenvía las carpetas a
producción y termina. Studio sufre el mismo problema: su perfil aislado no sirve
si el pipe pertenece a otra ventana.

A la vez, permitir dos procesos sobre el mismo directorio de estado sería peor
que impedir el arranque: ambos escribirían `session.json`, `scrollback/`,
`config.toml` y logs, con pérdida de sesiones o historial.

Restricciones:

- Windows primero; el MSI sigue siendo una sola instancia y conserva
  `%APPDATA%\axfterm`.
- Sin red, sin telemetría y sin dependencias nuevas.
- El reenvío desde Explorer debe seguir apuntando a la instancia instalada.
- Los artefactos publicados no pueden compartir estado con builds locales.

## Decisión

### Canales

- `axf_config::Channel` distingue `Stable` y `Dev`.
- La feature `stable` de `axfterm` (que activa `axf_config/stable`) marca el
  canal estable. Solo `scripts/package.ps1` la activa al compilar los artefactos
  publicados.
- Sin la feature, toda build local —debug o release— es `Dev`.
- `default_config_dir(channel)` resuelve:
  - `Stable`: `%APPDATA%\axfterm` (macOS/Linux con sus rutas nativas).
  - `Dev`: `%APPDATA%\axfterm-dev` en la misma raíz.
- `AXFTERM_CONFIG_DIR` absoluto sigue teniendo prioridad y se usa en tests,
  diagnóstico y Studio.

### Instancia única

- El ámbito se deriva del **directorio de estado efectivo**, no de un nombre
  fijo.
- El directorio estable por defecto conserva los nombres históricos
  (`Local\Axfterm.SingleInstance` y `\\.\pipe\axfterm-single-instance`) para no
  romper actualizaciones ni el reenvío del MSI.
- Cualquier otro directorio (dev, `AXFTERM_CONFIG_DIR`, Studio) usa
  `dir-<fnv1a64>` sobre una clave normalizada de la ruta (canonicalización si
  existe, sin `\\?\`, minúsculas y sin separador final en Windows). Así el
  ámbito depende solo del directorio, también cuando dos ejecuciones cambian
  `APPDATA`.
- Si el directorio no se puede resolver, dev cae al sufijo `dev` y producción a
  los nombres históricos.
- `acquire()` y `forward()` calculan el mismo ámbito. Si el directorio no se
  puede resolver, se cae al ámbito del canal.
- Si una build dev apunta explícitamente al directorio estable, se considera la
  misma instancia y reenvía en vez de competir por sus archivos.

## Consecuencias

### Positivas

- Producción y desarrollo pueden estar abiertos a la vez, cada uno con su
  sesión, historial, config y logs.
- Studio funciona con la app instalada abierta porque su `AXFTERM_CONFIG_DIR`
  obtiene un ámbito propio.
- La invariante es simple y verificable: como máximo un proceso por directorio
  de estado.
- No hay dependencias nuevas; el hash es FNV-1a de 64 bits.

### Negativas y riesgos

- Una build dev arranca sin los proyectos ni ajustes de producción; hay que
  copiarlos o configurar `AXFTERM_CONFIG_DIR` (con la contrapartida de no poder
  convivir con la instancia que use ese mismo directorio).
- Cambiar la ruta de estado cambia el nombre del pipe; no hay migración de
  nombres internos porque no es estado de usuario.
- El hash debe ser estable entre ejecuciones; se cubre con tests y se evita
  depender del hasher aleatorio de la biblioteca estándar.

## Alternativas

- **Solo cambiar los nombres del mutex/pipe por canal, compartiendo
  `%APPDATA%\axfterm`**: abre dos ventanas, pero dos procesos escriben la misma
  sesión, historial y config. Rechazado por riesgo de corrupción.
- **Ámbito por ruta del ejecutable**: permite convivir con cualquier binario,
  pero dos ejecutables distintos siguen compartiendo el mismo estado. Rechazado
  por la misma razón.
- **Un directorio por versión**: rompe la continuidad de ajustes y sesión entre
  actualizaciones. Rechazado.
- **Canal beta separado**: fuera de alcance mientras no exista un proceso de
  beta; la feature `stable` deja la puerta abierta a más canales.

## Referencias

- ADR 0004 — configuración, rutas y versionado.
- `crates/config/src/paths.rs` — canales y directorios.
- `crates/app/src/single_instance.rs` y `single_instance/scope.rs` — ámbito del
  mutex y del pipe.
- `scripts/package.ps1` — build con la feature `stable`.
- `docs/config.md`, `docs/troubleshooting.md` y `docs/release.md`.
