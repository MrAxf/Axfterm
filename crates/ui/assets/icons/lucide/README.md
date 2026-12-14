# Iconos Lucide vendorizados

Subset mínimo de [Lucide](https://lucide.dev) para los tipos de archivo del
explorador, vendorizado para que el binario no dependa de la red ni del
catálogo completo de gpui-kit.

- Licencia: ISC (ver `LICENSE` en esta carpeta y `NOTICE` en la raíz).
- Origen: `gpui-kit-assets 0.10.0` (Lucide 1.43.0), copiados el 2026-12-03:
  `file`, `file-code`, `file-text`, `file-braces`, `file-image`, `file-lock`,
  `file-terminal`, `file-cog`, `file-archive`, `container`, `package`,
  `folder-tree`, `chevrons-down-up`.
- Añadidos el 2026-12-12 (panel Git), del mismo origen: `git-branch`,
  `git-commit-horizontal`, `git-merge-conflict`, `file-diff`, `undo-2`.
- Añadidos el 2026-12-13 (ramas y sync), del mismo origen: `refresh-cw`,
  `git-branch-plus`.

El subset, con su id estable (`ui/<nombre>`), está en `crates/ui/src/icons.rs`.
