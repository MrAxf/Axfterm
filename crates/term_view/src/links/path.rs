//! Rutas en texto plano, con su posición (`línea`, `columna`) si la llevan.
//!
//! La detección es optimista: marca lo que *parece* una ruta y la vista solo
//! lo subraya si existe (`resolve`). Por eso una palabra suelta con extensión
//! (`Cargo.toml`) cuenta, y la comprobación en disco descarta `example.com`.

use super::{LinkKind, LinkMatch, PathLink};

/// Caracteres que parten un token en trozos candidatos (`Update(src/x.rs)`,
/// `--out=dir/x`, `a.rs,b.rs`).
fn splits_token(ch: char) -> bool {
    matches!(
        ch,
        '(' | ')' | '"' | '\'' | '`' | '<' | '>' | '=' | ',' | '|'
    )
}

/// Envolturas que se quitan al principio de un trozo.
fn is_leading_wrapper(ch: char) -> bool {
    matches!(ch, '[' | '{' | '«' | '“' | '‘')
}

/// Puntuación que se quita al final de un trozo.
fn is_trailing_punctuation(ch: char) -> bool {
    matches!(
        ch,
        '.' | ',' | ';' | ':' | '!' | '?' | '…' | '»' | '”' | '’'
    )
}

/// Caracteres que nunca aparecen en una ruta que se quiera abrir.
fn is_forbidden(ch: char) -> bool {
    ch.is_control() || matches!(ch, '*' | '?' | '|' | '<' | '>' | '"' | '$')
}

/// Busca rutas en `chars`. Las coincidencias pueden solaparse con URLs; quien
/// llama decide la prioridad.
pub(super) fn find_paths(chars: &[char]) -> Vec<LinkMatch> {
    let mut found = find_python_frames(chars);
    let mut index = 0;
    while index < chars.len() {
        while index < chars.len() && chars[index].is_whitespace() {
            index += 1;
        }
        let start = index;
        while index < chars.len() && !chars[index].is_whitespace() {
            index += 1;
        }
        if start < index {
            scan_token(chars, start, index, &mut found);
        }
    }
    found
}

/// `File "x.py", line 42` de los tracebacks de Python: la ruta va entre
/// comillas y puede llevar espacios.
fn find_python_frames(chars: &[char]) -> Vec<LinkMatch> {
    const OPEN: &str = "File \"";
    const LINE: &str = "\", line ";
    let mut found = Vec::new();
    let mut index = 0;
    while let Some(open) = find(chars, index, OPEN) {
        let start = open + OPEN.chars().count();
        let Some(close) = (start..chars.len()).find(|&at| chars[at] == '"') else {
            break;
        };
        index = close + 1;
        if !matches_at(chars, close, LINE) {
            continue;
        }
        let digits = close + LINE.chars().count();
        let (line, _) = parse_number(chars, digits);
        let raw: String = chars[start..close].iter().collect();
        if line.is_some() && !raw.is_empty() && !raw.starts_with('<') {
            found.push(LinkMatch {
                start,
                end: close,
                kind: LinkKind::Path(PathLink {
                    raw,
                    line,
                    column: None,
                }),
            });
        }
    }
    found
}

/// Analiza un token separado por espacios.
fn scan_token(chars: &[char], start: usize, end: usize, found: &mut Vec<LinkMatch>) {
    // Sufijo MSVC/tsc `x.rs(42,7)`: se mira antes de partir por paréntesis.
    let end_trimmed = trim_end(chars, start, end, is_trailing_punctuation);
    if let Some((path_end, line, column)) = msvc_suffix(chars, start, end_trimmed) {
        let piece_start = (start..path_end)
            .rev()
            .find(|&at| splits_token(chars[at]))
            .map_or(start, |at| at + 1);
        let piece_start = trim_start(chars, piece_start, path_end, is_leading_wrapper);
        push_candidate(
            chars,
            piece_start,
            path_end,
            end_trimmed,
            line,
            column,
            found,
        );
        return;
    }

    let mut piece_start = start;
    for at in start..=end {
        if at == end || splits_token(chars[at]) {
            scan_piece(chars, piece_start, at, found);
            piece_start = at + 1;
        }
    }
}

/// Analiza un trozo sin separadores: recorta envolturas y busca `:42:7`.
fn scan_piece(chars: &[char], start: usize, end: usize, found: &mut Vec<LinkMatch>) {
    let start = trim_start(chars, start, end, is_leading_wrapper);
    let mut end = trim_end(chars, start, end, is_trailing_punctuation);
    // Cierres sin abrir dentro del trozo (`x.rs]`); `app/[id]/page.tsx` se
    // conserva porque está equilibrado.
    while end > start && is_unbalanced_closer(chars, start, end) {
        end = trim_end(chars, start, end - 1, is_trailing_punctuation);
    }
    if end <= start {
        return;
    }
    let (path_end, line, column) = colon_suffix(chars, start, end);
    push_candidate(chars, start, path_end, end, line, column, found);
}

fn push_candidate(
    chars: &[char],
    start: usize,
    path_end: usize,
    end: usize,
    line: Option<u32>,
    column: Option<u32>,
    found: &mut Vec<LinkMatch>,
) {
    if path_end <= start {
        return;
    }
    let raw = &chars[start..path_end];
    if !looks_like_path(raw, line.is_some()) {
        return;
    }
    found.push(LinkMatch {
        start,
        end,
        kind: LinkKind::Path(PathLink {
            raw: raw.iter().collect(),
            line,
            column,
        }),
    });
}

/// Decide si un trozo parece una ruta.
fn looks_like_path(raw: &[char], has_position: bool) -> bool {
    if raw.iter().any(|&ch| is_forbidden(ch)) || contains(raw, "://") {
        return false;
    }
    if raw
        .iter()
        .all(|ch| ch.is_ascii_digit() || ch.is_ascii_punctuation())
    {
        return false;
    }
    let separator = |ch: &char| *ch == '/' || *ch == '\\';
    match raw {
        // `C:\x`, `C:/x`
        [drive, ':', sep, ..] if drive.is_ascii_alphabetic() && separator(sep) => true,
        // UNC: `\\server\share`, `\\wsl.localhost\…`
        ['\\', '\\', rest @ ..] => !rest.is_empty(),
        // `~/x`, `./x`, `../x`
        ['~', sep, ..] | ['.', sep, ..] | ['.', '.', sep, ..] if separator(sep) => true,
        // Comentarios `//` y la raíz sola no son rutas.
        ['/', '/', ..] => false,
        ['/', next, ..] => next.is_alphanumeric() || matches!(next, '.' | '_' | '-' | '@'),
        ['/'] => false,
        _ => {
            let first = raw[0];
            if !(first.is_alphanumeric() || matches!(first, '.' | '_' | '@' | '-')) {
                return false;
            }
            let ends_with_separator = raw.last().is_some_and(separator);
            let has_separator = raw.iter().any(separator);
            has_position
                || has_extension(raw)
                || (has_separator && ends_with_separator && raw.len() > 1)
        }
    }
}

/// La última parte tiene extensión con alguna letra (`x.rs`, no `1.5`).
fn has_extension(raw: &[char]) -> bool {
    let name_start = raw
        .iter()
        .rposition(|&ch| ch == '/' || ch == '\\')
        .map_or(0, |at| at + 1);
    let name = &raw[name_start..];
    let Some(dot) = name.iter().rposition(|&ch| ch == '.') else {
        return false;
    };
    let extension = &name[dot + 1..];
    dot > 0
        && (1..=10).contains(&extension.len())
        && extension.iter().all(|ch| ch.is_alphanumeric())
        && extension.iter().any(|ch| ch.is_alphabetic())
}

/// `x.rs:42` o `x.rs:42:7`: devuelve el fin de la ruta y la posición.
fn colon_suffix(chars: &[char], start: usize, end: usize) -> (usize, Option<u32>, Option<u32>) {
    let mut numbers = Vec::new();
    let mut path_end = end;
    while numbers.len() < 2 {
        let digits_start = (start..path_end)
            .rev()
            .take_while(|&at| chars[at].is_ascii_digit())
            .last();
        let Some(digits_start) = digits_start else {
            break;
        };
        if digits_start <= start + 1 || chars[digits_start - 1] != ':' {
            break;
        }
        let (value, _) = parse_number(chars, digits_start);
        let Some(value) = value else {
            break;
        };
        numbers.push(value);
        path_end = digits_start - 1;
    }
    match numbers.as_slice() {
        [line] => (path_end, Some(*line), None),
        [column, line] => (path_end, Some(*line), Some(*column)),
        _ => (end, None, None),
    }
}

/// `x.rs(42)` o `x.rs(42,7)` de MSVC y tsc.
fn msvc_suffix(
    chars: &[char],
    start: usize,
    end: usize,
) -> Option<(usize, Option<u32>, Option<u32>)> {
    if end <= start + 3 || chars[end - 1] != ')' {
        return None;
    }
    let open = (start..end - 1).rev().find(|&at| chars[at] == '(')?;
    let inner: String = chars[open + 1..end - 1].iter().collect();
    let (line, column) = match inner.split_once(',') {
        Some((line, column)) => (line.trim().parse().ok()?, Some(column.trim().parse().ok()?)),
        None => (inner.parse().ok()?, None),
    };
    (open > start).then_some((open, Some(line), column))
}

fn parse_number(chars: &[char], start: usize) -> (Option<u32>, usize) {
    let end = (start..chars.len())
        .find(|&at| !chars[at].is_ascii_digit())
        .unwrap_or(chars.len());
    let text: String = chars[start..end].iter().collect();
    (text.parse().ok(), end)
}

fn is_unbalanced_closer(chars: &[char], start: usize, end: usize) -> bool {
    let (open, close) = match chars[end - 1] {
        ']' => ('[', ']'),
        '}' => ('{', '}'),
        _ => return false,
    };
    let slice = &chars[start..end];
    slice.iter().filter(|&&ch| ch == close).count() > slice.iter().filter(|&&ch| ch == open).count()
}

fn trim_start(chars: &[char], mut start: usize, end: usize, strip: fn(char) -> bool) -> usize {
    while start < end && strip(chars[start]) {
        start += 1;
    }
    start
}

fn trim_end(chars: &[char], start: usize, mut end: usize, strip: fn(char) -> bool) -> usize {
    while end > start && strip(chars[end - 1]) {
        end -= 1;
    }
    end
}

fn matches_at(chars: &[char], at: usize, pattern: &str) -> bool {
    (at..)
        .zip(pattern.chars())
        .all(|(index, expected)| chars.get(index) == Some(&expected))
}

fn find(chars: &[char], from: usize, pattern: &str) -> Option<usize> {
    (from..chars.len()).find(|&at| matches_at(chars, at, pattern))
}

fn contains(chars: &[char], pattern: &str) -> bool {
    find(chars, 0, pattern).is_some()
}
