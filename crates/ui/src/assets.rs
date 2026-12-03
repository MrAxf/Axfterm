//! Fuente de assets embebida.
//!
//! Sirve primero los iconos propios del registro de [`crate::icons`] y delega
//! en los assets de gpui-kit, para que los componentes de la librería sigan
//! encontrando sus iconos.

use std::borrow::Cow;

use crate::gpui::{AssetSource, SharedString};
use crate::icons;

/// Fuente de assets de Axfterm. Registrar con `Application::with_assets`.
#[derive(Debug, Default, Clone, Copy)]
pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<Cow<'static, [u8]>>> {
        // Los assets propios van primero: el `load` de gpui-kit devuelve error
        // para rutas desconocidas y cortaría el fallback.
        if let Some(entry) = icons::REGISTRY.iter().find(|entry| entry.path == path) {
            return Ok(Some(Cow::Borrowed(entry.bytes)));
        }
        gpui_kit::assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        let mut paths: Vec<SharedString> = icons::all_paths()
            .filter(|asset| asset.starts_with(path))
            .map(SharedString::from)
            .collect();
        paths.extend(gpui_kit::assets::Assets.list(path)?);
        paths.sort();
        paths.dedup();
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_registered_icon_is_served() {
        for path in icons::all_paths() {
            let bytes = Assets.load(path).expect("asset propio debe cargar");
            assert!(bytes.is_some(), "falta el asset {path}");
        }
    }

    #[test]
    fn lists_vendored_icons_under_their_prefix() {
        let icons_listed = Assets.list("icons/").expect("listado de iconos propios");
        let brand = Assets.list("brand/").expect("listado de la marca");
        for path in icons::all_paths() {
            let listed = if path.starts_with("brand/") {
                &brand
            } else {
                &icons_listed
            };
            assert!(
                listed.iter().any(|candidate| candidate == path),
                "no lista {path}"
            );
        }
    }

    #[test]
    fn unknown_asset_is_not_served() {
        assert!(Assets.load("icons/tabler/no-existe.svg").is_err());
    }
}
