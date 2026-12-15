//! Códigos gitmoji (`:sparkles:`) a emoji (✨), para mostrar los mensajes
//! de commit como los ve GitHub o VS Code.

use std::borrow::Cow;

use crate::conventional::GITMOJIS;

/// Códigos de gitmoji.dev que no están en [`GITMOJIS`] (el asistente solo
/// ofrece los habituales, pero el historial puede traer cualquiera).
const EXTRA: &[(&str, &str)] = &[
    (":tada:", "🎉"),
    (":closed_lock_with_key:", "🔐"),
    (":bookmark:", "🔖"),
    (":rotating_light:", "🚨"),
    (":green_heart:", "💚"),
    (":arrow_down:", "⬇️"),
    (":pushpin:", "📌"),
    (":chart_with_upwards_trend:", "📈"),
    (":heavy_minus_sign:", "➖"),
    (":pencil:", "📝"),
    (":pencil2:", "✏️"),
    (":poop:", "💩"),
    (":twisted_rightwards_arrows:", "🔀"),
    (":alien:", "👽️"),
    (":truck:", "🚚"),
    (":page_facing_up:", "📄"),
    (":bento:", "🍱"),
    (":wheelchair:", "♿️"),
    (":bulb:", "💡"),
    (":beers:", "🍻"),
    (":speech_balloon:", "💬"),
    (":loud_sound:", "🔊"),
    (":mute:", "🔇"),
    (":busts_in_silhouette:", "👥"),
    (":children_crossing:", "🚸"),
    (":building_construction:", "🏗️"),
    (":iphone:", "📱"),
    (":clown_face:", "🤡"),
    (":egg:", "🥚"),
    (":see_no_evil:", "🙈"),
    (":camera_flash:", "📸"),
    (":alembic:", "⚗️"),
    (":mag:", "🔍️"),
    (":wheel_of_dharma:", "☸️"),
    (":goal_net:", "🥅"),
    (":dizzy:", "💫"),
    (":wastebasket:", "🗑️"),
    (":passport_control:", "🛂"),
    (":adhesive_bandage:", "🩹"),
    (":monocle_face:", "🧐"),
    (":coffin:", "⚰️"),
    (":test_tube:", "🧪"),
    (":necktie:", "👔"),
    (":stethoscope:", "🩺"),
    (":bricks:", "🧱"),
    (":technologist:", "🧑‍💻"),
    (":money_with_wings:", "💸"),
    (":thread:", "🧵"),
    (":safety_vest:", "🦺"),
    (":airplane:", "✈️"),
    (":lock_with_ink_pen:", "🔏"),
    (":heavy_check_mark:", "✔️"),
];

/// Emoji de un código `:nombre:` (con los dos puntos), si se conoce.
pub fn lookup(code: &str) -> Option<&'static str> {
    GITMOJIS
        .iter()
        .find(|gitmoji| gitmoji.code == code)
        .map(|gitmoji| gitmoji.emoji)
        .or_else(|| {
            EXTRA
                .iter()
                .find(|(known, _)| *known == code)
                .map(|(_, emoji)| *emoji)
        })
}

/// Sustituye los códigos conocidos de `text` por su emoji; los desconocidos
/// (`:foo:`, horas como `10:30:`) se quedan tal cual.
pub fn emojify(text: &str) -> Cow<'_, str> {
    if !text.contains(':') {
        return Cow::Borrowed(text);
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut changed = false;
    while let Some(start) = rest.find(':') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let name_len = after
            .find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-')))
            .unwrap_or(after.len());
        let closes = after[name_len..].starts_with(':');
        let emoji = (name_len > 0 && closes)
            .then(|| lookup(&rest[start..start + name_len + 2]))
            .flatten();
        match emoji {
            Some(emoji) => {
                out.push_str(emoji);
                rest = &after[name_len + 1..];
                changed = true;
            }
            None => {
                out.push(':');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    if changed {
        Cow::Owned(out)
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_known_codes_only() {
        assert_eq!(emojify("fix: :bug: arregla"), "fix: 🐛 arregla");
        assert_eq!(emojify(":tada: inicio :sparkles:"), "🎉 inicio ✨");
        assert_eq!(emojify("feat(api): sin icono"), "feat(api): sin icono");
        assert_eq!(
            emojify("a las 10:30: :nope: y ::"),
            "a las 10:30: :nope: y ::"
        );
        assert_eq!(emojify("fix::bug:"), "fix:🐛");
        assert!(matches!(emojify("nada"), Cow::Borrowed(_)));
    }

    #[test]
    fn extra_codes_do_not_repeat_the_assistant_table() {
        for (code, _) in EXTRA {
            assert!(
                GITMOJIS.iter().all(|gitmoji| gitmoji.code != *code),
                "{code} ya está en GITMOJIS"
            );
        }
    }
}
