# Marcas simple-icons vendorizadas

Subset mínimo de [simple-icons](https://github.com/simple-icons/simple-icons)
para las marcas de agentes, shells y del stack, vendorizado para que el binario
no dependa de la red.

- Licencia: CC0 1.0 (ver `LICENSE` en esta carpeta y `NOTICE` en la raíz).
- Origen: `https://cdn.jsdelivr.net/npm/simple-icons@16.39.0/icons/<slug>.svg`
  (`rust`, `opencode` y `githubcopilot`: descarga anterior del 2026-11-21).
- Fecha de descarga: 2026-12-02.

| Archivo | Marca | Id del registro | Color (`brand.rs`) |
|---|---|---|---|
| `claude.svg` | Claude | `brand/claude` | `#D97757` |
| `anthropic.svg` | Anthropic | `brand/anthropic` | monocroma |
| `googlegemini.svg` | Google Gemini | `brand/gemini` | `#8E75B2` |
| `openai.svg` | OpenAI (Codex) | `brand/openai` | monocroma |
| `opencode.svg` | OpenCode | `brand/opencode` | monocroma |
| `githubcopilot.svg` | GitHub Copilot | `brand/copilot` | monocroma |
| `rust.svg` | Rust | `brand/rust` | `#F74C00` |
| `git.svg` | Git | `brand/git` | `#F03C2E` |
| `ubuntu.svg` | Ubuntu | `brand/ubuntu` | `#E95420` |
| `debian.svg` | Debian | `brand/debian` | `#A81D33` |
| `linux.svg` | Linux (Tux) | `brand/linux` | monocroma |
| `fishshell.svg` | fish shell | `brand/fish` | `#34C534` |
| `gnubash.svg` | GNU Bash | `brand/bash` | `#4EAA25` |
| `nushell.svg` | Nushell | `brand/nushell` | `#4E9A06` |
| `zsh.svg` | Zsh | `brand/zsh` | `#F15A24` |

Google Antigravity no está en simple-icons: `brand/antigravity` usa el icono
Tabler `rocket` (MIT).

Estos SVG son de un solo path: GPUI los pinta con el color que recibe el
elemento `svg`. El color de marca no es un token del tema (identifica a un
producto externo); vive en `crates/ui/src/brand.rs`.

Al añadir o actualizar un icono, actualiza esta tabla, `crates/ui/src/icons.rs`
y, si tiene color, `crates/ui/src/brand.rs`.
