# Iconos Tabler vendorizados

Subset mínimo de [Tabler Icons](https://github.com/tabler/tabler-icons),
vendorizado para que el binario no dependa de la red ni del catálogo completo
de gpui-kit.

- Licencia: MIT (ver `LICENSE` en esta carpeta y `NOTICE` en la raíz).
- Origen: `https://github.com/tabler/tabler-icons/tree/85e870dbe8680c2d6deefd062122d30ef1544a41/icons/outline`
  (subset inicial, 2026-11-21; `brand-powershell` el 2026-11-22).
- Añadidos el 2026-12-02 desde `https://cdn.jsdelivr.net/npm/@tabler/icons@3.55.0/icons/outline/`:
  `layout-sidebar-left-collapse`, `layout-sidebar-left-expand`, `dots`,
  `circle-check`, `circle-x`, `alert-circle`, `robot`, `terminal`, `filter`,
  `folder-plus`, `command`, `columns-2`, `rocket`, `sparkles`; y
  `circle-filled.svg` desde `icons/filled/circle.svg`.
- `layout-sidebar-right-collapse` y `layout-sidebar-right-expand` (2026-12-03):
  reflejo horizontal de sus equivalentes `left` (misma geometría que los de
  Tabler).

- `git-branch` (2026-12-19), desde
  `https://cdn.jsdelivr.net/npm/@tabler/icons@3.55.0/icons/outline/`.

- `plug-connected` (2026-12-05), desde
  `https://cdn.jsdelivr.net/npm/@tabler/icons@3.55.0/icons/outline/`.

El subset completo, con su id estable (`ui/<nombre>`), está en
`crates/ui/src/icons.rs`. Al añadir o actualizar un icono, actualiza también
este archivo y el registro.
