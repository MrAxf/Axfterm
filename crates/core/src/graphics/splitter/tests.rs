use super::*;

/// Segmento propio, sin préstamos, para comparar en los tests.
#[derive(Debug, PartialEq, Eq)]
enum Out {
    Text(Vec<u8>),
    Sixel(Vec<u8>),
    Kitty(Vec<u8>),
    Query(Query),
}

/// Alimenta los bloques y junta los segmentos, fusionando texto contiguo.
fn split(chunks: &[&[u8]]) -> Vec<Out> {
    let mut splitter = Splitter::default();
    let mut out: Vec<Out> = Vec::new();
    for chunk in chunks {
        splitter.advance(chunk, &mut |segment| match segment {
            Segment::Text(text) => match out.last_mut() {
                Some(Out::Text(previous)) => previous.extend_from_slice(text),
                _ => out.push(Out::Text(text.to_vec())),
            },
            Segment::Sixel(data) => out.push(Out::Sixel(data)),
            Segment::Kitty(data) => out.push(Out::Kitty(data)),
            Segment::Query(query) => out.push(Out::Query(query)),
        });
    }
    out
}

fn text(bytes: &[u8]) -> Out {
    Out::Text(bytes.to_vec())
}

#[test]
fn texto_sin_escapes_pasa_entero() {
    assert_eq!(split(&[b"hola mundo"]), vec![text(b"hola mundo")]);
}

#[test]
fn otras_secuencias_llegan_intactas_a_vte() {
    let input = b"a\x1b[31mrojo\x1b]0;titulo\x07\x1bPdcs\x1b\\\x1b_X\x1b\\fin";
    assert_eq!(split(&[input]), vec![text(input)]);
}

#[test]
fn recorta_sixel_y_conserva_el_texto_alrededor() {
    let out = split(&[b"antes\x1bP0;1;0q#0~~-\x1b\\despues"]);
    assert_eq!(
        out,
        vec![
            text(b"antes"),
            Out::Sixel(b"#0~~-".to_vec()),
            text(b"despues"),
        ]
    );
}

#[test]
fn recorta_kitty() {
    let out = split(&[b"x\x1b_Ga=T,f=24;AAAA\x1b\\y"]);
    assert_eq!(
        out,
        vec![
            text(b"x"),
            Out::Kitty(b"a=T,f=24;AAAA".to_vec()),
            text(b"y")
        ]
    );
}

#[test]
fn secuencias_partidas_en_cualquier_byte() {
    let input: &[u8] = b"ab\x1b_Gi=1;QUJD\x1b\\cd\x1bPq#1!3~\x1b\\ef";
    let expected = split(&[input]);
    for cut in 1..input.len() {
        let (left, right) = input.split_at(cut);
        assert_eq!(split(&[left, right]), expected, "corte en {cut}");
    }
    let bytes: Vec<&[u8]> = input.chunks(1).collect();
    assert_eq!(split(&bytes), expected);
}

#[test]
fn esc_final_de_bloque_que_no_abre_imagen_se_entrega_despues() {
    let out = split(&[b"hola\x1b", b"[1mx"]);
    assert_eq!(out, vec![text(b"hola\x1b[1mx")]);
}

#[test]
fn esc_dentro_de_la_imagen_la_cancela_y_reprocesa() {
    let out = split(&[b"\x1b_Ga=T;AA\x1b[2Jz"]);
    assert_eq!(out, vec![text(b"\x1b[2Jz")]);
}

#[test]
fn can_cancela_la_imagen() {
    let out = split(&[b"\x1bPq#0~\x18tras"]);
    assert_eq!(out, vec![text(b"tras")]);
}

#[test]
fn dcs_que_no_es_sixel_se_devuelve() {
    let input = b"\x1bP$qm\x1b\\\x1bP1000p\x1b\\";
    assert_eq!(split(&[input]), vec![text(input)]);
}

#[test]
fn detecta_consultas_sin_consumirlas() {
    let out = split(&[b"\x1b[16t\x1b[?2;1;0S\x1b[?1;4S\x1b[14t"]);
    assert_eq!(
        out,
        vec![
            text(b"\x1b[16t"),
            Out::Query(Query::CellSize),
            text(b"\x1b[?2;1;0S"),
            Out::Query(Query::Graphics { item: 2, action: 1 }),
            text(b"\x1b[?1;4S"),
            Out::Query(Query::Graphics { item: 1, action: 4 }),
            text(b"\x1b[14t"),
        ]
    );
}
