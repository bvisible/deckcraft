// //// Neoffice — added file (no upstream equivalent): the browser's read of the system clipboard for the ribbon and menu Paste.

//! The ribbon and menu Paste in the browser.
//!
//! Ctrl+V's paste event carries the system clipboard's text; the ribbon's Paste and the menus'
//! Paste and Paste and Match Formatting run `edit.paste` / `edit.pasteText` with none, and the
//! engine pastes the presentation's own copy: text copied in another program never came in from
//! them. In the browser the clipboard can only be read asynchronously: here those commands ask the
//! host to read it ([`crate::Services::read_clipboard_async`]) and wait; when the read arrives, the
//! same command runs with its text and HTML, as Ctrl+V's does. A Paste of slides (the thumbnail
//! pane's) keeps pasting the presentation's copy. With no text read, the command runs as it did
//! before; when the browser refused to read and nothing was pasted, the status bar says to paste
//! with the keyboard, which the browser always allows.

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

use crate::SlideApp;

/// What the editor puts on the system clipboard for objects without text (`app/clipboard.rs`): pasted, it stands for the
/// presentation's own copy.
const OBJECTS_MARKER: &str = "\u{2060}";

/// The system clipboard as the browser read it for the ribbon or a menu's Paste.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ClipboardRead {
    /// Its plain text, when it held some.
    pub text: Option<String>,
    /// The HTML flavour that came with the text, when there was one.
    pub html: Option<String>,
    /// The browser did not read it: the person said no, or the browser or the page does not allow it.
    pub refused: bool,
}

/// Where the host puts what the browser read.
pub type ClipboardInbox = Arc<Mutex<Option<ClipboardRead>>>;

/// A Paste waiting for the browser's read: where the read arrives, and the command to run then.
pub struct Pending {
    inbox: ClipboardInbox,
    id: String,
    params: Value,
}

/// Said when the browser did not read the clipboard and nothing was pasted.
pub const CLIPBOARD_REFUSED: &str = "Paste with Ctrl+V (⌘V on a Mac): the browser did not let the editor read the clipboard.";

/// Start the browser's read for a Paste with no text (not a Paste of slides). `Some` when the
/// command now waits for the read (it runs from [`poll`]).
pub(crate) fn start(app: &mut SlideApp, id: &str, params: &Value) -> Option<Result<Value, String>> {
    if app.browser_paste_running || !matches!(id, "edit.paste" | "edit.pasteText") || params.get("text").is_some() || params.get("scope").is_some() {
        return None;
    }
    let read = app.services.read_clipboard_async.as_ref()?;
    let inbox = ClipboardInbox::default();
    read(inbox.clone());
    app.browser_paste = Some(Pending { inbox, id: id.to_string(), params: params.clone() });
    Some(Ok(json!({"pending": "clipboard"})))
}

/// Run the Paste whose read has arrived, once, with the text and HTML read.
pub(crate) fn poll(app: &mut SlideApp) {
    let Some(pending) = &app.browser_paste else { return };
    let Some(read) = pending.inbox.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    let Some(Pending { id, mut params, .. }) = app.browser_paste.take() else { return };
    let text = read.text.filter(|t| !t.is_empty());
    let pasted_text = text.is_some();
    if let (Some(text), Some(o)) = (text, params.as_object_mut()) {
        // Our own marker for objects without text: the presentation's copy is pasted, as Ctrl+V does.
        let text = if text == OBJECTS_MARKER { String::new() } else { text };
        o.insert("text".into(), Value::String(text));
        if id == "edit.paste"
            && let Some(html) = read.html.filter(|h| !h.trim().is_empty())
        {
            o.insert("html".into(), Value::String(html));
        }
    }
    let revision = app.session.active().map(|d| d.revision);
    app.browser_paste_running = true;
    let r = app.run(&id, params);
    app.browser_paste_running = false;
    // The engine pastes nothing, without an error, when the presentation has no copy of its own.
    let nothing_pasted = r.is_err() || app.session.active().map(|d| d.revision) == revision;
    if read.refused && !pasted_text && nothing_pasted {
        app.set_status(CLIPBOARD_REFUSED);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use deckcraft_engine::Session;
    use serde_json::json;

    use super::*;
    use crate::Services;

    type Reads = Rc<RefCell<Vec<ClipboardInbox>>>;

    /// An app whose browser clipboard hands each read's inbox to the test.
    fn app() -> (SlideApp, Reads) {
        let reads: Reads = Rc::new(RefCell::new(Vec::new()));
        let started = reads.clone();
        let services = Services { read_clipboard_async: Some(Box::new(move |inbox| started.borrow_mut().push(inbox))), ..Default::default() };
        (crate::test_harness::bare(Session::with_new(), services), reads)
    }

    fn answer(reads: &Reads, read: ClipboardRead) {
        let inbox = reads.borrow().last().cloned().unwrap();
        *inbox.lock().unwrap() = Some(read);
    }

    /// The text of every shape of the current slide.
    fn texts(a: &SlideApp) -> Vec<String> {
        let slide = a.session.doc().unwrap().current_slide().unwrap();
        slide.shapes.iter().filter_map(|s| s.text.as_ref().map(|t| t.text())).collect()
    }

    #[test]
    fn the_ribbon_paste_pastes_the_text_copied_in_another_program() {
        let (mut a, reads) = app();
        assert_eq!(a.run("edit.paste", json!({})).unwrap(), json!({"pending": "clipboard"}));
        assert_eq!(reads.borrow().len(), 1, "one read per Paste");
        assert!(!texts(&a).iter().any(|t| t.contains("from elsewhere")), "nothing is pasted before the browser answers");
        answer(&reads, ClipboardRead { text: Some("from elsewhere".into()), ..Default::default() });
        poll(&mut a);
        assert_eq!(texts(&a).iter().filter(|t| t.contains("from elsewhere")).count(), 1, "{:?}", texts(&a));
        // Pasted once.
        poll(&mut a);
        assert_eq!(texts(&a).iter().filter(|t| t.contains("from elsewhere")).count(), 1);
        assert_eq!(reads.borrow().len(), 1);
    }

    #[test]
    fn the_marker_of_copied_objects_pastes_the_presentation_s_copy() {
        let (mut a, reads) = app();
        a.session.execute("shape.insert", &json!({"preset": "rect", "rect": [10, 10, 50, 50]})).unwrap();
        let count = |a: &SlideApp| a.session.doc().unwrap().current_slide().unwrap().shapes.len();
        a.run("edit.copy", json!({})).unwrap();
        let before = count(&a);
        a.run("edit.paste", json!({})).unwrap();
        answer(&reads, ClipboardRead { text: Some(OBJECTS_MARKER.into()), ..Default::default() });
        poll(&mut a);
        assert_eq!(count(&a), before + 1, "a copy of the rectangle");
    }

    #[test]
    fn a_paste_of_slides_never_waits_for_the_browser() {
        let (mut a, reads) = app();
        let _ = a.run("edit.paste", json!({"scope": "slides"}));
        assert!(reads.borrow().is_empty());
    }

    #[test]
    fn a_refused_read_with_nothing_to_paste_says_to_use_the_keyboard() {
        let (mut a, reads) = app();
        a.run("edit.paste", json!({})).unwrap();
        answer(&reads, ClipboardRead { refused: true, ..Default::default() });
        poll(&mut a);
        assert_eq!(a.status.as_ref().map(|(m, _)| m.as_str()), Some(CLIPBOARD_REFUSED));
        assert_eq!(reads.borrow().len(), 1, "the Paste run after the read never asks again");
    }
}
