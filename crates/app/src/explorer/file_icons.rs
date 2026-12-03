//! Icono de cada archivo del explorador, por nombre exacto o extensión.
//!
//! Tablas en vez de `match` disperso: primero nombres exactos (sin distinguir
//! mayúsculas), luego prefijos de nombre y por último la extensión.

use axf_ui::icons;

/// Nombres exactos.
const BY_NAME: &[(&str, &str)] = &[
    ("dockerfile", icons::CONTAINER),
    ("containerfile", icons::CONTAINER),
    (".dockerignore", icons::CONTAINER),
    ("cargo.toml", icons::BRAND_RUST),
    ("cargo.lock", icons::FILE_LOCK),
    ("package.json", icons::PACKAGE),
    ("package-lock.json", icons::FILE_LOCK),
    ("pnpm-lock.yaml", icons::FILE_LOCK),
    ("yarn.lock", icons::FILE_LOCK),
    ("go.mod", icons::PACKAGE),
    ("go.sum", icons::FILE_LOCK),
    ("makefile", icons::FILE_TERMINAL),
    ("justfile", icons::FILE_TERMINAL),
    (".gitignore", icons::BRAND_GIT),
    (".gitattributes", icons::BRAND_GIT),
    (".gitmodules", icons::BRAND_GIT),
    (".env", icons::FILE_LOCK),
    ("license", icons::FILE_TEXT),
];

/// Prefijos de nombre (`docker-compose.prod.yml`, `Dockerfile.dev`).
const BY_PREFIX: &[(&str, &str)] = &[
    ("docker-compose", icons::CONTAINER),
    ("compose.", icons::CONTAINER),
    ("dockerfile.", icons::CONTAINER),
    (".env.", icons::FILE_LOCK),
];

/// Extensiones.
const BY_EXTENSION: &[(&str, &str)] = &[
    ("rs", icons::BRAND_RUST),
    ("ps1", icons::BRAND_POWERSHELL),
    ("psm1", icons::BRAND_POWERSHELL),
    ("sh", icons::FILE_TERMINAL),
    ("bash", icons::FILE_TERMINAL),
    ("zsh", icons::FILE_TERMINAL),
    ("fish", icons::FILE_TERMINAL),
    ("cmd", icons::FILE_TERMINAL),
    ("bat", icons::FILE_TERMINAL),
    ("dockerfile", icons::CONTAINER),
    ("json", icons::FILE_BRACES),
    ("jsonc", icons::FILE_BRACES),
    ("toml", icons::FILE_BRACES),
    ("yaml", icons::FILE_BRACES),
    ("yml", icons::FILE_BRACES),
    ("xml", icons::FILE_BRACES),
    ("ini", icons::FILE_COG),
    ("cfg", icons::FILE_COG),
    ("conf", icons::FILE_COG),
    ("md", icons::FILE_TEXT),
    ("mdx", icons::FILE_TEXT),
    ("txt", icons::FILE_TEXT),
    ("rst", icons::FILE_TEXT),
    ("pdf", icons::FILE_TEXT),
    ("log", icons::FILE_TEXT),
    ("lock", icons::FILE_LOCK),
    ("pem", icons::FILE_LOCK),
    ("key", icons::FILE_LOCK),
    ("png", icons::FILE_IMAGE),
    ("jpg", icons::FILE_IMAGE),
    ("jpeg", icons::FILE_IMAGE),
    ("gif", icons::FILE_IMAGE),
    ("svg", icons::FILE_IMAGE),
    ("ico", icons::FILE_IMAGE),
    ("webp", icons::FILE_IMAGE),
    ("bmp", icons::FILE_IMAGE),
    ("zip", icons::FILE_ARCHIVE),
    ("gz", icons::FILE_ARCHIVE),
    ("tgz", icons::FILE_ARCHIVE),
    ("tar", icons::FILE_ARCHIVE),
    ("7z", icons::FILE_ARCHIVE),
    ("rar", icons::FILE_ARCHIVE),
    ("msi", icons::FILE_ARCHIVE),
    ("exe", icons::FILE_COG),
    ("dll", icons::FILE_COG),
    ("js", icons::FILE_CODE),
    ("mjs", icons::FILE_CODE),
    ("cjs", icons::FILE_CODE),
    ("ts", icons::FILE_CODE),
    ("tsx", icons::FILE_CODE),
    ("jsx", icons::FILE_CODE),
    ("py", icons::FILE_CODE),
    ("go", icons::FILE_CODE),
    ("java", icons::FILE_CODE),
    ("kt", icons::FILE_CODE),
    ("c", icons::FILE_CODE),
    ("h", icons::FILE_CODE),
    ("cpp", icons::FILE_CODE),
    ("hpp", icons::FILE_CODE),
    ("cs", icons::FILE_CODE),
    ("fs", icons::FILE_CODE),
    ("csproj", icons::PACKAGE),
    ("sln", icons::PACKAGE),
    ("rb", icons::FILE_CODE),
    ("php", icons::FILE_CODE),
    ("swift", icons::FILE_CODE),
    ("lua", icons::FILE_CODE),
    ("sql", icons::FILE_CODE),
    ("html", icons::FILE_CODE),
    ("css", icons::FILE_CODE),
    ("scss", icons::FILE_CODE),
    ("vue", icons::FILE_CODE),
    ("svelte", icons::FILE_CODE),
    ("wxs", icons::FILE_BRACES),
];

/// Icono de un archivo por su nombre.
pub(crate) fn for_file(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if let Some((_, icon)) = BY_NAME.iter().find(|(exact, _)| *exact == lower) {
        return icon;
    }
    if let Some((_, icon)) = BY_PREFIX
        .iter()
        .find(|(prefix, _)| lower.starts_with(prefix))
    {
        return icon;
    }
    lower
        .rsplit_once('.')
        .and_then(|(_, extension)| {
            BY_EXTENSION
                .iter()
                .find(|(known, _)| *known == extension)
                .map(|(_, icon)| *icon)
        })
        .unwrap_or(icons::FILE)
}

/// Icono de una carpeta.
pub(crate) fn for_dir(expanded: bool) -> &'static str {
    if expanded {
        icons::FOLDER_OPEN
    } else {
        icons::FOLDER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_prefixes_and_extensions() {
        assert_eq!(for_file("Dockerfile"), icons::CONTAINER);
        assert_eq!(for_file("docker-compose.prod.yml"), icons::CONTAINER);
        assert_eq!(for_file("Cargo.toml"), icons::BRAND_RUST);
        assert_eq!(for_file("config.toml"), icons::FILE_BRACES);
        assert_eq!(for_file("main.rs"), icons::BRAND_RUST);
        assert_eq!(for_file("README.MD"), icons::FILE_TEXT);
        assert_eq!(for_file("sin-extension"), icons::FILE);
        assert_eq!(for_file(".env.local"), icons::FILE_LOCK);
    }

    #[test]
    fn tables_have_no_duplicate_keys() {
        for table in [BY_NAME, BY_PREFIX, BY_EXTENSION] {
            let mut keys: Vec<_> = table.iter().map(|(key, _)| *key).collect();
            keys.sort_unstable();
            let before = keys.len();
            keys.dedup();
            assert_eq!(before, keys.len());
        }
    }
}
