//! Tabla de salidas reales de herramientas y lo que debe detectarse en ellas.

use super::{LinkKind, find_links};

/// `(texto, enlaces esperados como (texto marcado, ruta, línea, columna))`.
/// Para una URL, `ruta` es la URL y no hay posición.
type Expected = (&'static str, &'static str, Option<u32>, Option<u32>);

const CASES: &[(&str, &[Expected])] = &[
    // rustc / cargo
    (
        "  --> crates/core/src/lib.rs:42:7",
        &[(
            "crates/core/src/lib.rs:42:7",
            "crates/core/src/lib.rs",
            Some(42),
            Some(7),
        )],
    ),
    (
        "   Compiling axf_core v0.8.6 (C:\\Proyectos\\axfterm\\crates\\core)",
        &[(
            "C:\\Proyectos\\axfterm\\crates\\core",
            "C:\\Proyectos\\axfterm\\crates\\core",
            None,
            None,
        )],
    ),
    (
        "error: could not compile `axf_core` (lib) due to 2 previous errors",
        &[],
    ),
    (
        "thread 'main' panicked at src/main.rs:10:5:",
        &[("src/main.rs:10:5", "src/main.rs", Some(10), Some(5))],
    ),
    // MSVC / tsc
    (
        "src\\app.ts(12,3): error TS2322: Type 'string' is not assignable",
        &[("src\\app.ts(12,3)", "src\\app.ts", Some(12), Some(3))],
    ),
    (
        "C:\\p\\main.cpp(7): warning C4100: 'x': unreferenced parameter",
        &[("C:\\p\\main.cpp(7)", "C:\\p\\main.cpp", Some(7), None)],
    ),
    (
        "src/index.ts:4:7 - error TS2304: Cannot find name 'foo'.",
        &[("src/index.ts:4:7", "src/index.ts", Some(4), Some(7))],
    ),
    // eslint (la ruta va sola en su línea)
    (
        "/home/u/web/src/App.tsx",
        &[(
            "/home/u/web/src/App.tsx",
            "/home/u/web/src/App.tsx",
            None,
            None,
        )],
    ),
    // pytest y Python
    (
        "tests/test_api.py:42: AssertionError",
        &[("tests/test_api.py:42", "tests/test_api.py", Some(42), None)],
    ),
    (
        "  File \"C:\\Users\\u\\My Project\\app.py\", line 12, in main",
        &[(
            "C:\\Users\\u\\My Project\\app.py",
            "C:\\Users\\u\\My Project\\app.py",
            Some(12),
            None,
        )],
    ),
    ("  File \"<stdin>\", line 1, in <module>", &[]),
    // git
    (
        "\tmodified:   crates/app/src/main.rs",
        &[(
            "crates/app/src/main.rs",
            "crates/app/src/main.rs",
            None,
            None,
        )],
    ),
    (
        " docs/plan.md | 12 +++++++-----",
        &[("docs/plan.md", "docs/plan.md", None, None)],
    ),
    (
        "+++ b/crates/ui/src/theme/mod.rs",
        &[(
            "b/crates/ui/src/theme/mod.rs",
            "b/crates/ui/src/theme/mod.rs",
            None,
            None,
        )],
    ),
    (
        "\tnew file:   app/[id]/page.tsx",
        &[("app/[id]/page.tsx", "app/[id]/page.tsx", None, None)],
    ),
    ("Untracked files:", &[]),
    // Claude Code
    (
        "● Update(crates/term_view/src/view/mouse.rs)",
        &[(
            "crates/term_view/src/view/mouse.rs",
            "crates/term_view/src/view/mouse.rs",
            None,
            None,
        )],
    ),
    (
        "  ⎿  Read Cargo.toml (42 lines)",
        &[("Cargo.toml", "Cargo.toml", None, None)],
    ),
    // URLs y rutas juntas
    (
        "Ver https://docs.rs/gpui/0.3.0/gpui/ y ./README.md.",
        &[
            (
                "https://docs.rs/gpui/0.3.0/gpui/",
                "https://docs.rs/gpui/0.3.0/gpui/",
                None,
                None,
            ),
            ("./README.md", "./README.md", None, None),
        ],
    ),
    (
        "Local:   http://localhost:5173/",
        &[(
            "http://localhost:5173/",
            "http://localhost:5173/",
            None,
            None,
        )],
    ),
    // Rutas de Windows, UNC y WSL
    (
        "copiado a \\\\wsl.localhost\\Ubuntu\\home\\u\\x.txt",
        &[(
            "\\\\wsl.localhost\\Ubuntu\\home\\u\\x.txt",
            "\\\\wsl.localhost\\Ubuntu\\home\\u\\x.txt",
            None,
            None,
        )],
    ),
    (
        "editar ~/.config/axfterm/config.toml",
        &[(
            "~/.config/axfterm/config.toml",
            "~/.config/axfterm/config.toml",
            None,
            None,
        )],
    ),
    // Texto que no es ruta
    ("versión 1.2.3, 12:30:45 y 3/4 de 100% // comentario", &[]),
    ("a la 1/2 y luego --release", &[]),
];

#[test]
fn real_tool_output_table() {
    for (text, expected) in CASES {
        let chars: Vec<char> = text.chars().collect();
        let found: Vec<(String, String, Option<u32>, Option<u32>)> = find_links(text, true)
            .into_iter()
            .map(|found| {
                let marked: String = chars[found.start..found.end].iter().collect();
                match found.kind {
                    LinkKind::Url(url) => (marked, url, None, None),
                    LinkKind::Path(path) => (marked, path.raw, path.line, path.column),
                }
            })
            .collect();
        let expected: Vec<(String, String, Option<u32>, Option<u32>)> = expected
            .iter()
            .map(|(marked, target, line, column)| {
                ((*marked).to_owned(), (*target).to_owned(), *line, *column)
            })
            .collect();
        assert_eq!(found, expected, "en {text:?}");
    }
}

#[test]
fn paths_can_be_disabled() {
    let found = find_links("ver https://a.test y src/main.rs:1", false);
    assert_eq!(found.len(), 1);
    assert!(matches!(found[0].kind, LinkKind::Url(_)));
}
