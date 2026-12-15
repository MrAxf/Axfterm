use super::{MAX_MATCHES, MatchSpan, SearchDirection, SearchQuery, escape_literal};
use crate::EngineBench;
use crate::engine::{ScreenFrame, SearchFrame};

fn literal(text: &str) -> SearchQuery {
    SearchQuery {
        text: text.into(),
        ..SearchQuery::default()
    }
}

fn search(frame: &ScreenFrame) -> &SearchFrame {
    frame.search.as_ref().expect("búsqueda abierta")
}

/// `n` líneas `linea <i>` con salto real.
fn lines(n: usize) -> Vec<u8> {
    (0..n)
        .map(|index| format!("linea {index}\r\n"))
        .collect::<String>()
        .into_bytes()
}

#[test]
fn escapa_metacaracteres() {
    assert_eq!(escape_literal("a.b*c"), r"a\.b\*c");
    assert_eq!(escape_literal("(x)[y]{z}"), r"\(x\)\[y\]\{z\}");
    assert_eq!(escape_literal("sin nada"), "sin nada");
}

#[test]
fn patron_segun_opciones() {
    assert_eq!(literal("").pattern(), None);
    assert_eq!(literal("a.b").pattern().as_deref(), Some(r"(?i)a\.b"));
    let query = SearchQuery {
        text: "a.b".into(),
        case_sensitive: true,
        whole_word: true,
        regex: true,
    };
    assert_eq!(
        query.pattern().as_deref(),
        Some(r"(?-i)(?-u:\b)(?:a.b)(?-u:\b)")
    );
}

#[test]
fn encuentra_y_cuenta_en_pantalla() {
    let mut engine = EngineBench::new(20, 4, 8, 16);
    engine.advance(b"error uno\r\nok\r\nerror dos");
    engine.search(&literal("error"));
    let frame = engine.frame();
    let found = search(&frame);
    assert_eq!(found.matches.len(), 2);
    let status = found.status.as_ref().expect("recuento");
    assert_eq!(status.total, 2);
    assert!(!status.capped);
    // Al abrir se enfoca la más reciente (la de abajo).
    assert_eq!(status.index, Some(1));
    assert_eq!(
        found.active,
        Some(MatchSpan {
            start_line: 2,
            start_col: 0,
            end_line: 2,
            end_col: 4,
        })
    );
    // Sin recuento pedido, el siguiente frame no repite el estado.
    assert!(search(&engine.frame()).status.is_none());
}

#[test]
fn mayusculas_y_palabra_completa() {
    let mut engine = EngineBench::new(30, 3, 8, 16);
    engine.advance(b"Error error errores");
    engine.search(&literal("error"));
    assert_eq!(
        search(&engine.frame()).status.as_ref().map(|s| s.total),
        Some(3)
    );

    engine.search(&SearchQuery {
        case_sensitive: true,
        ..literal("Error")
    });
    assert_eq!(
        search(&engine.frame()).status.as_ref().map(|s| s.total),
        Some(1)
    );

    engine.search(&SearchQuery {
        whole_word: true,
        ..literal("error")
    });
    assert_eq!(
        search(&engine.frame()).status.as_ref().map(|s| s.total),
        Some(2)
    );
}

#[test]
fn regex_invalida_da_error_sin_panico() {
    let mut engine = EngineBench::new(20, 3, 8, 16);
    engine.advance(b"abc");
    engine.search(&SearchQuery {
        regex: true,
        ..literal("(abc")
    });
    let frame = engine.frame();
    let found = search(&frame);
    assert!(found.matches.is_empty());
    let status = found.status.as_ref().expect("recuento");
    assert!(status.error.is_some());
    assert_eq!(status.total, 0);
}

#[test]
fn coincidencia_partida_por_ajuste_de_linea() {
    let mut engine = EngineBench::new(10, 4, 8, 16);
    // «needle» cae entre la columna 7 y la 2 de la fila siguiente.
    engine.advance(b"abcdefgneedle");
    engine.search(&literal("needle"));
    let frame = engine.frame();
    let found = search(&frame);
    assert_eq!(
        found.matches,
        vec![MatchSpan {
            start_line: 0,
            start_col: 7,
            end_line: 1,
            end_col: 2,
        }]
    );
}

#[test]
fn busca_en_el_historial_y_lo_muestra() {
    let mut engine = EngineBench::new(20, 4, 8, 16);
    engine.advance(b"objetivo\r\n");
    engine.advance(&lines(30));
    engine.search(&literal("objetivo"));
    let frame = engine.frame();
    assert!(
        frame.display_offset > 0,
        "el viewport sube hasta la coincidencia"
    );
    let found = search(&frame);
    assert_eq!(found.status.as_ref().map(|s| s.total), Some(1));
    assert!(found.active.is_some());
    let markers: Vec<f32> = found
        .status
        .as_ref()
        .expect("recuento")
        .marker_positions()
        .collect();
    assert_eq!(markers.len(), 1);
    assert!(markers[0] < 0.1, "la marca está arriba: {}", markers[0]);
}

#[test]
fn navega_con_vuelta() {
    let mut engine = EngineBench::new(20, 3, 8, 16);
    engine.advance(b"x\r\nx\r\nx");
    engine.search(&literal("x"));
    let index = |engine: &mut EngineBench| {
        engine.search_recount();
        search(&engine.frame())
            .status
            .as_ref()
            .and_then(|s| s.index)
    };
    assert_eq!(index(&mut engine), Some(2));
    engine.search_step(SearchDirection::Next);
    assert_eq!(index(&mut engine), Some(0));
    engine.search_step(SearchDirection::Previous);
    assert_eq!(index(&mut engine), Some(2));
    engine.search_step(SearchDirection::Previous);
    assert_eq!(index(&mut engine), Some(1));
}

#[test]
fn tope_de_coincidencias() {
    let mut engine = EngineBench::new(100, 5, 8, 16);
    let line = "a".repeat(100);
    let count = MAX_MATCHES / 100 + 5;
    let body: String = (0..count).map(|_| format!("{line}\r\n")).collect();
    engine.advance(body.as_bytes());
    engine.search(&literal("a"));
    let frame = engine.frame();
    let status = search(&frame).status.clone().expect("recuento");
    assert_eq!(status.total, MAX_MATCHES);
    assert!(status.capped);
}

#[test]
fn la_enfocada_sigue_anclada_con_salida_nueva() {
    let mut engine = EngineBench::new(20, 4, 8, 16);
    engine.advance(b"objetivo\r\n");
    engine.advance(&lines(20));
    engine.search(&literal("objetivo"));
    let before = search(&engine.frame()).active;
    assert!(before.is_some());
    // Llega más salida: el viewport (fijado en el historial) no se mueve y la
    // coincidencia sigue enfocada en el mismo sitio de la pantalla.
    engine.advance(&lines(5));
    engine.search_recount();
    let frame = engine.frame();
    let found = search(&frame);
    assert_eq!(found.active, before);
    assert_eq!(found.status.as_ref().and_then(|s| s.index), Some(0));
}

#[test]
fn pantalla_alternativa_solo_ve_lo_visible() {
    let mut engine = EngineBench::new(20, 4, 8, 16);
    engine.advance(b"oculto\r\n");
    engine.advance(&lines(10));
    // Entra en la pantalla alternativa (sin historial).
    engine.advance(b"\x1b[?1049h\x1b[Hvisible oculto");
    engine.search(&literal("oculto"));
    let frame = engine.frame();
    assert!(frame.mode.alt_screen);
    assert_eq!(search(&frame).status.as_ref().map(|s| s.total), Some(1));
}

#[test]
fn cerrar_quita_la_busqueda_del_frame() {
    let mut engine = EngineBench::new(20, 3, 8, 16);
    engine.advance(b"abc");
    assert!(engine.frame().search.is_none());
    engine.search(&literal("b"));
    assert!(engine.frame().search.is_some());
    engine.search_clear();
    assert!(engine.frame().search.is_none());
}
