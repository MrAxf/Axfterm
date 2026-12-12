//! Imágenes en línea: kitty graphics y Sixel a través del motor completo.

use axf_core::{EngineBench, GraphicsConfig, ImageId, ImageSpan, ScreenFrame, TerminalEvent};

/// Celda del arnés: 8×16 píxeles.
fn engine(cols: usize, rows: usize) -> EngineBench {
    EngineBench::new(cols, rows, 8, 16)
}

/// Comando kitty con una imagen RGB negra de `width`×`height` píxeles.
fn kitty_rgb(keys: &str, width: u32, height: u32) -> Vec<u8> {
    let bytes = (width * height * 3) as usize;
    // Bytes a cero en base64 son `A`: cada 3 bytes, 4 caracteres.
    let payload = "A".repeat(bytes.div_ceil(3) * 4);
    format!("\x1b_Gf=24,s={width},v={height},{keys};{payload}\x1b\\").into_bytes()
}

fn images(frame: &ScreenFrame, row: usize) -> Vec<ImageSpan> {
    frame
        .updates
        .iter()
        .find(|update| update.line == row)
        .expect("la fila está en el frame")
        .images
        .clone()
}

fn row_text(frame: &ScreenFrame, row: usize) -> String {
    frame
        .updates
        .iter()
        .find(|update| update.line == row)
        .expect("la fila está en el frame")
        .cells
        .iter()
        .map(|cell| cell.ch)
        .collect()
}

fn added(frame: &ScreenFrame) -> Vec<(ImageId, u32, u32, usize)> {
    frame
        .events
        .iter()
        .filter_map(|event| match event {
            TerminalEvent::ImageAdded(image) => {
                Some((image.id, image.width, image.height, image.bgra.len()))
            }
            _ => None,
        })
        .collect()
}

fn evicted(frame: &ScreenFrame) -> Vec<ImageId> {
    frame
        .events
        .iter()
        .flat_map(|event| match event {
            TerminalEvent::ImagesEvicted(ids) => ids.clone(),
            _ => Vec::new(),
        })
        .collect()
}

fn written(engine: &EngineBench) -> String {
    String::from_utf8_lossy(&engine.written()).into_owned()
}

#[test]
fn kitty_muestra_la_imagen_en_celdas_y_mueve_el_cursor() {
    let mut engine = engine(10, 5);
    engine.advance(&kitty_rgb("a=T", 16, 32));
    engine.advance(b"x");
    let frame = engine.frame();

    let added = added(&frame);
    assert_eq!(added.len(), 1);
    let (id, width, height, bytes) = added[0];
    assert_eq!((width, height, bytes), (16, 32, 16 * 32 * 4));

    let expected = |tile_row| ImageSpan {
        start: 0,
        end: 2,
        id,
        tile_row,
        col0: 0,
        width: 16,
        height: 32,
    };
    assert_eq!(images(&frame, 0), vec![expected(0)]);
    // El texto sigue tras la última celda de la última fila.
    assert_eq!(images(&frame, 1), vec![expected(1)]);
    assert_eq!(&row_text(&frame, 1)[..3], "  x");
    assert!(images(&frame, 2).is_empty());
    // Las celdas de imagen no son enlaces.
    assert!(frame.updates.iter().all(|update| update.links.is_empty()));
}

#[test]
fn kitty_responde_ok_solo_con_id_y_respeta_quiet() {
    let mut engine = engine(10, 5);
    engine.advance(&kitty_rgb("a=T", 8, 16));
    assert_eq!(written(&engine), "", "sin id no hay respuesta");

    engine.advance(&kitty_rgb("a=T,i=5", 8, 16));
    assert_eq!(written(&engine), "\x1b_Gi=5;OK\x1b\\");

    let mut quiet = self::engine(10, 5);
    quiet.advance(&kitty_rgb("a=T,i=5,q=1", 8, 16));
    assert_eq!(written(&quiet), "");
}

#[test]
fn kitty_informa_errores() {
    let mut engine = engine(10, 5);
    engine.advance(b"\x1b_Ga=T,f=24,s=4,v=4,i=9;AAAA\x1b\\");
    assert!(written(&engine).starts_with("\x1b_Gi=9;ENODATA:"));
    let frame = engine.frame();
    assert!(added(&frame).is_empty());
}

#[test]
fn kitty_consulta_no_guarda_ni_muestra() {
    let mut engine = engine(10, 5);
    engine.advance(&kitty_rgb("a=q,i=31", 1, 1));
    engine.advance(b"\x1b[c");
    // La respuesta gráfica llega antes que DA1: así detectan el soporte.
    assert_eq!(written(&engine), "\x1b_Gi=31;OK\x1b\\\x1b[?62;4;22c");
    let frame = engine.frame();
    assert!(added(&frame).is_empty());
    assert!(images(&frame, 0).is_empty());
}

#[test]
fn kitty_por_trozos() {
    let mut whole = engine(10, 5);
    whole.advance(&kitty_rgb("a=T,i=1", 8, 16));
    let reference = whole.frame();

    let mut engine = engine(10, 5);
    let payload = "A".repeat(8 * 16 * 3 / 3 * 4);
    let (first, second) = payload.split_at(256);
    engine.advance(format!("\x1b_Ga=T,f=24,s=8,v=16,i=1,m=1;{first}\x1b\\").as_bytes());
    assert_eq!(written(&engine), "", "aún no ha terminado");
    engine.advance(format!("\x1b_Gm=0;{second}\x1b\\").as_bytes());
    assert_eq!(written(&engine), "\x1b_Gi=1;OK\x1b\\");
    let frame = engine.frame();
    assert_eq!(images(&frame, 0), images(&reference, 0));
}

#[test]
fn kitty_transmite_y_muestra_despues() {
    let mut engine = engine(10, 5);
    engine.advance(&kitty_rgb("a=t,i=3,q=1", 8, 16));
    let frame = engine.frame();
    assert!(images(&frame, 0).is_empty(), "transmitir no muestra");

    engine.advance(b"\x1b_Ga=p,i=3\x1b\\\x1b_Ga=p,i=3,c=2,r=1\x1b\\");
    let frame = engine.frame();
    let spans = images(&frame, 0);
    assert_eq!(spans.len(), 2, "dos colocaciones: {spans:?}");
    assert_eq!((spans[0].start, spans[0].end), (0, 1));
    assert_eq!((spans[1].start, spans[1].end), (1, 3));
    assert_eq!(
        (spans[1].width, spans[1].height),
        (16, 16),
        "escalada a 2×1 celdas"
    );
    assert_eq!(added(&frame).len(), 1, "los píxeles viajan una sola vez");

    engine.advance(b"\x1b_Ga=p,i=99\x1b\\");
    assert!(written(&engine).contains("\x1b_Gi=99;ENOENT:"));
}

#[test]
fn kitty_columnas_ajustan_el_alto_conservando_proporcion() {
    let mut engine = engine(20, 10);
    engine.advance(&kitty_rgb("a=T,c=4", 16, 32));
    let frame = engine.frame();
    let span = images(&frame, 0)[0];
    assert_eq!((span.width, span.height), (32, 64));
    assert_eq!((span.start, span.end), (0, 4));
    assert_eq!(images(&frame, 3).len(), 1);
    assert!(images(&frame, 4).is_empty());
}

#[test]
fn kitty_c1_deja_el_cursor() {
    let mut engine = engine(10, 5);
    engine.advance(b"ab");
    engine.advance(&kitty_rgb("a=T,C=1", 16, 32));
    engine.advance(b"c");
    let frame = engine.frame();
    assert_eq!(&row_text(&frame, 0)[..3], "abc");
    assert_eq!(images(&frame, 0)[0].start, 3, "la c pisa la primera celda");
}

#[test]
fn la_imagen_se_recorta_en_el_borde_derecho() {
    let mut engine = engine(4, 5);
    engine.advance(b"ab");
    engine.advance(&kitty_rgb("a=T", 40, 16));
    let frame = engine.frame();
    let span = images(&frame, 0)[0];
    assert_eq!((span.start, span.end, span.col0), (2, 4, 2));
    assert_eq!(span.width, 40, "la vista recorta, el tamaño es el real");
}

#[test]
fn el_scroll_conserva_la_fila_de_cada_celda() {
    let mut engine = engine(10, 4);
    engine.advance(b"\x1b[4;1H");
    // Dos filas desde la última línea: la pantalla sube una.
    engine.advance(&kitty_rgb("a=T", 8, 32));
    let frame = engine.frame();
    assert_eq!(images(&frame, 2)[0].tile_row, 0);
    assert_eq!(images(&frame, 3)[0].tile_row, 1);

    engine.advance(b"\r\n\n\n\n");
    let frame = engine.frame();
    assert!(
        (0..4).all(|row| images(&frame, row).is_empty()),
        "salió de la pantalla"
    );

    // En el historial sigue entera.
    engine.scroll(3);
    let frame = engine.frame();
    let rows: Vec<usize> = (0..4)
        .flat_map(|row| images(&frame, row))
        .map(|span| span.tile_row)
        .collect();
    assert_eq!(rows, vec![0, 1]);
}

#[test]
fn el_texto_pisa_la_imagen_y_el_borrado_la_quita() {
    let mut engine = engine(10, 5);
    engine.advance(&kitty_rgb("a=T", 32, 16));
    engine.advance(b"\x1b[1;1Hab");
    let frame = engine.frame();
    let span = images(&frame, 0)[0];
    assert_eq!((span.start, span.end, span.col0), (2, 4, 0));

    engine.advance(b"\x1b[2J");
    let frame = engine.frame();
    assert!(images(&frame, 0).is_empty());
}

#[test]
fn kitty_borra_por_id_y_todo() {
    let mut engine = engine(10, 5);
    engine.advance(&kitty_rgb("a=T,i=1,q=1", 8, 16));
    engine.advance(&kitty_rgb("a=T,i=2,q=1", 8, 16));
    let frame = engine.frame();
    assert_eq!(images(&frame, 0).len(), 2);

    engine.advance(b"\x1b_Ga=d,d=i,i=1\x1b\\");
    let frame = engine.frame();
    let spans = images(&frame, 0);
    assert_eq!(spans.len(), 1);
    assert_eq!(spans[0].start, 1);

    engine.advance(b"\x1b_Ga=d\x1b\\");
    let frame = engine.frame();
    assert!(images(&frame, 0).is_empty());
}

#[test]
fn sixel_se_coloca_y_deja_el_cursor_en_su_ultima_fila() {
    let mut engine = engine(10, 5);
    engine.advance(b"ab");
    // 16×12 px en rojo: dos bandas de seis filas, dos celdas de ancho.
    engine.advance(b"\x1bP0;1q#1;2;100;0;0#1!16~-!16~\x1b\\");
    engine.advance(b"c");
    let frame = engine.frame();
    let added = added(&frame);
    assert_eq!(added.len(), 1);
    assert_eq!((added[0].1, added[0].2), (16, 12));
    let span = images(&frame, 0)[0];
    assert_eq!((span.start, span.end, span.col0), (3, 4, 2));
    assert_eq!(&row_text(&frame, 0)[..3], "abc", "la c pisa la imagen");
}

#[test]
fn secuencias_partidas_byte_a_byte() {
    let mut input = b"hola ".to_vec();
    input.extend(kitty_rgb("a=T,i=4", 8, 16));
    input.extend_from_slice(b" \x1bPq#0~\x1b\\ fin");

    let mut whole = engine(20, 5);
    whole.advance(&input);
    let reference = whole.frame();

    let mut engine = engine(20, 5);
    for byte in &input {
        engine.advance(std::slice::from_ref(byte));
    }
    let frame = engine.frame();
    assert_eq!(row_text(&frame, 0), row_text(&reference, 0));
    assert_eq!(images(&frame, 0), images(&reference, 0));
    assert_eq!(written(&engine), written(&whole));
}

#[test]
fn da1_anuncia_sixel_y_responde_tamano_de_celda() {
    let mut engine = engine(80, 24);
    engine.advance(b"\x1b[c\x1b[16t\x1b[?2;1;0S");
    assert_eq!(
        written(&engine),
        "\x1b[?62;4;22c\x1b[6;16;8t\x1b[?2;0;640;384S"
    );
}

#[test]
fn desactivadas_no_se_anuncian_ni_se_muestran() {
    let config = GraphicsConfig {
        enabled: false,
        ..GraphicsConfig::default()
    };
    let mut engine = EngineBench::with_graphics(10, 5, 8, 16, config);
    engine.advance(b"\x1b[c");
    engine.advance(&kitty_rgb("a=T,i=1", 8, 16));
    engine.advance(b"\x1bPq#0~\x1b\\ok");
    assert_eq!(written(&engine), "\x1b[?6c");
    let frame = engine.frame();
    assert!(added(&frame).is_empty());
    assert!(images(&frame, 0).is_empty());
    assert_eq!(
        &row_text(&frame, 0)[..2],
        "ok",
        "la carga no se cuela como texto"
    );
}

#[test]
fn las_imagenes_que_ya_no_se_ven_se_liberan() {
    let mut engine = engine(10, 5);
    let mut first = None;
    let mut freed = Vec::new();
    for _ in 0..40 {
        engine.advance(&kitty_rgb("a=T", 8, 16));
        engine.advance(b"\x1b[2J\x1b[3J\x1b[H");
        let frame = engine.frame();
        if let Some((id, ..)) = added(&frame).first() {
            first.get_or_insert(*id);
        }
        freed.extend(evicted(&frame));
    }
    let first = first.expect("hubo imágenes");
    assert!(freed.contains(&first), "la primera se liberó: {freed:?}");

    // Una imagen visible nunca se libera.
    engine.advance(&kitty_rgb("a=T", 8, 16));
    let visible = added(&engine.frame())[0].0;
    for _ in 0..40 {
        engine.advance(b"\x1b[2;1H");
        engine.advance(&kitty_rgb("a=T", 8, 16));
        engine.advance(b"\x1b[2;1H\x1b[K");
        let frame = engine.frame();
        assert!(!evicted(&frame).contains(&visible));
    }
}

#[test]
fn presupuesto_de_memoria_expulsa_las_guardadas_mas_antiguas() {
    let config = GraphicsConfig {
        enabled: true,
        memory_limit: 8 * 16 * 4 * 3,
    };
    let mut engine = EngineBench::with_graphics(10, 5, 8, 16, config);
    for id in 1..=5 {
        engine.advance(&kitty_rgb(&format!("a=t,q=1,i={id}"), 8, 16));
    }
    let freed = evicted(&engine.frame());
    assert!(!freed.is_empty());
    engine.advance(b"\x1b_Ga=p,i=1\x1b\\");
    assert!(
        written(&engine).contains("i=1;ENOENT"),
        "la más antigua ya no está"
    );
    engine.advance(b"\x1b_Ga=p,i=5\x1b\\");
    assert!(written(&engine).contains("i=5;OK"));
}

/// Fila de placeholders como los escribe ratatui-image: diacríticos de fila,
/// columna y byte alto solo en la primera celda; el resto se hereda.
fn placeholder_row(kitty_id: u32, row_diacritic: char, cells: usize) -> String {
    let [high, r, g, b] = kitty_id.to_be_bytes();
    assert_eq!(high, 0);
    let mut text = format!("\x1b[38;2;{r};{g};{b}m\u{10EEEE}{row_diacritic}\u{305}\u{305}");
    for _ in 1..cells {
        text.push('\u{10EEEE}');
    }
    text.push_str("\x1b[39m");
    text
}

#[test]
fn kitty_colocacion_virtual_se_muestra_en_los_placeholders() {
    let mut engine = engine(10, 5);
    // 32×32 en celdas de 8×16: recuadro de 4×2 exacto.
    engine.advance(&kitty_rgb("a=T,U=1,i=7,c=4,r=2,q=2", 32, 32));
    let frame = engine.frame();
    // La colocación virtual no escribe celdas ni mueve el cursor.
    let cursor = frame.cursor.expect("cursor visible");
    assert_eq!((cursor.line, cursor.column), (0, 0));
    assert!(images(&frame, 0).is_empty());
    let added = added(&frame);
    assert_eq!(added.len(), 1);
    let id = added[0].0;

    engine.advance(b"\x1b[1;3H");
    engine.advance(placeholder_row(7, '\u{305}', 4).as_bytes());
    engine.advance(b"\x1b[2;3H");
    engine.advance(placeholder_row(7, '\u{30D}', 4).as_bytes());
    let frame = engine.frame();
    let expected = |tile_row| ImageSpan {
        start: 2,
        end: 6,
        id,
        tile_row,
        col0: 2,
        width: 32,
        height: 32,
    };
    assert_eq!(images(&frame, 0), vec![expected(0)]);
    assert_eq!(images(&frame, 1), vec![expected(1)]);
    // Ni el placeholder ni sus diacríticos llegan al texto.
    assert_eq!(row_text(&frame, 0), " ".repeat(10));
    assert!(
        frame
            .updates
            .iter()
            .all(|update| update.combining.is_empty())
    );
    assert!(written(&engine).is_empty());
}

#[test]
fn kitty_colocacion_virtual_ajusta_sin_deformar() {
    let mut engine = engine(10, 5);
    // 64×32 en un recuadro de 4×4 celdas (32×64 px): manda el ancho.
    engine.advance(&kitty_rgb("a=T,U=1,i=8,c=4,r=4,q=2", 64, 32));
    engine.advance(placeholder_row(8, '\u{305}', 4).as_bytes());
    let spans = images(&engine.frame(), 0);
    assert_eq!(spans.len(), 1);
    assert_eq!((spans[0].width, spans[0].height), (32, 16));
}

#[test]
fn kitty_placeholders_sin_colocacion_o_borrada_no_muestran_nada() {
    let mut engine = engine(10, 5);
    engine.advance(placeholder_row(9, '\u{305}', 3).as_bytes());
    assert!(images(&engine.frame(), 0).is_empty());

    // Llega la colocación después de los placeholders.
    engine.advance(&kitty_rgb("a=T,U=1,i=9,c=3,r=1,q=2", 24, 16));
    assert_eq!(images(&engine.frame(), 0).len(), 1);

    engine.advance(b"\x1b_Ga=d,d=I,i=9,q=2\x1b\\");
    assert!(images(&engine.frame(), 0).is_empty());
}

#[test]
fn kitty_colocacion_virtual_de_imagen_guardada() {
    let mut engine = engine(10, 5);
    engine.advance(&kitty_rgb("a=t,i=4,q=2", 16, 16));
    engine.advance(b"\x1b_Ga=p,U=1,i=4,c=2,r=1,q=2\x1b\\");
    engine.advance(placeholder_row(4, '\u{305}', 2).as_bytes());
    let frame = engine.frame();
    let spans = images(&frame, 0);
    assert_eq!(spans.len(), 1);
    assert_eq!((spans[0].start, spans[0].end), (0, 2));
    // `a=p` con `U=1` tampoco mueve el cursor antes de los placeholders.
    let cursor = frame.cursor.expect("cursor visible");
    assert_eq!((cursor.line, cursor.column), (0, 2));
}
