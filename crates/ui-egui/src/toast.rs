//! Missing-font notices posted once per opened presentation.

use crate::SlideApp;

/// The notice for fonts a presentation uses that aren't installed, or `None` when all are.
pub fn missing_fonts_message(fonts: &[String]) -> Option<String> {
    // //// Neoffice — whole sentences in the person's language: upstream builds the English sentence from its parts
    // (`format!("{names} {it} installed on this computer. Text that uses {them} is shown in a similar font.")`).
    use crate::i18n::fmt;
    let names = match fonts {
        [] => return None,
        [a] => a.clone(),
        // //// Neoffice — the names joined in the person's language (see above).
        [a, b] => fmt(tl!("{a} and {b}"), &[("a", a.as_str()), ("b", b.as_str())]),
        [a, b, c] => fmt(tl!("{a}, {b} and {c}"), &[("a", a.as_str()), ("b", b.as_str()), ("c", c.as_str())]),
        [a, b, c, rest @ ..] => {
            let more = rest.len().to_string();
            fmt(tl!("{a}, {b}, {c} and {n} more"), &[("a", a.as_str()), ("b", b.as_str()), ("c", c.as_str()), ("n", more.as_str())])
        }
    };
    // //// Neoffice — the whole sentence in the person's language (see above).
    Some(if fonts.len() == 1 {
        fmt(tl!("{font} isn't installed on this computer. Text that uses it is shown in a similar font."), &[("font", names.as_str())])
    } else {
        fmt(tl!("{fonts} aren't installed on this computer. Text that uses them is shown in a similar font."), &[("fonts", names.as_str())])
    })
}

/// Notify about the active presentation's missing fonts, once per opened document.
pub fn note_missing_fonts(app: &mut SlideApp) {
    let Some(d) = app.session.active() else { return };
    if !app.fonts_noted.insert(d.uid) {
        return;
    }
    if let Some(text) = missing_fonts_message(&d.missing_fonts) {
        app.notify(text);
    }
}
