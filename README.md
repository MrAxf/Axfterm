# Axfterm

Terminal workspace nativo, rápido y keyboard-first para Windows.

Axfterm agrupa las terminales por proyecto en una barra lateral. Cada proyecto
tiene sus propios paneles divididos (cada panel con sus pestañas), que siguen en
marcha al cambiar a otro, y detecta agentes de IA
—OpenCode, GitHub Copilot, Claude Code, Antigravity, Gemini, Codex y agentes
definidos por el usuario— con su estado.

## Instalación

- **MSI** (`Axfterm-<versión>-win-x64.msi`): instalación por usuario en
  `%LOCALAPPDATA%\Programs\Axfterm`, acceso en el menú Inicio y «Abrir con
  Axfterm» en el menú contextual de carpetas. Sustituye a cualquier versión
  anterior de Axfterm.
- **Zip portable** (`Axfterm-<versión>-win-x64.zip`): descomprimir y ejecutar
  `axfterm.exe`.

La configuración vive en `%APPDATA%\axfterm-next\config.toml`; el panel de
ajustes escribe en ese mismo archivo.

## Control desde la terminal (`axf`)

Toda terminal local o WSL que abre Axfterm tiene el CLI `axf` (`axf.exe` en WSL)
para manejar la ventana: ver proyectos, abrir, crear, leer y cerrar terminales,
ejecutar comandos en ellas y lanzar agentes.

```powershell
axf terminal list
axf terminal new --title dev --run "npm run dev"
axf agent start claude-code --prompt "Revisa el último commit" --wait
axf --help
```

Lo que se crea queda en segundo plano salvo con `--focus`. `axf` no funciona fuera
de Axfterm ni en perfiles SSH. Se desactiva con `enabled = false` en `[control]`.

### Skill para agentes

[`skills/axfterm`](skills/axfterm/SKILL.md) enseña a un agente a usar `axf`. Solo
actúa si corre dentro de Axfterm (`AXFTERM_ENV=1`). Axfterm no la instala: copia
la carpeta donde tu agente busque sus skills; en Claude Code,
`~/.claude/skills/axfterm`.

## Licencia

MIT OR Apache-2.0. Software y assets de terceros en `NOTICE`.
