// //// Neoffice — added file (no upstream equivalent): the browser's read of the system clipboard for the ribbon and menu Paste.

//! `Services::read_clipboard_async` of the browser build (`deckcraft_ui_egui::browser_clipboard`): upstream's web build
//! pastes from the ribbon only what was copied in the editor itself (Ctrl+V alone brought text in).

use deckcraft_ui_egui::browser_clipboard::{ClipboardInbox, ClipboardRead};
use wasm_bindgen::JsCast as _;

/// Reads the system clipboard for the ribbon or a menu's Paste: its plain text and the HTML that
/// came with it, or `refused` when the browser does not read it (the person said no, a page that
/// frames the editor without `clipboard-read`, a browser without the API). The read starts in the
/// frame of the click, while it still counts as the person's gesture; what was read arrives in
/// `inbox`, and a repaint pastes it.
pub fn read_clipboard(inbox: ClipboardInbox, ctx: egui::Context) {
    let deliver = move |read: ClipboardRead| {
        *inbox.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(read);
        ctx.request_repaint();
    };
    let refused = ClipboardRead { refused: true, ..Default::default() };
    let Some(clipboard) = web_sys::window().map(|w| w.navigator().clipboard()).filter(|c| !c.is_undefined() && !c.is_null()) else {
        return deliver(refused);
    };
    let has = |method: &str| js_sys::Reflect::get(&clipboard, &method.into()).is_ok_and(|f| f.is_function());
    // `read` gives the HTML flavour too; a browser that only has `readText` gives the text alone.
    let (all, text_only) = if has("read") {
        (Some(clipboard.read()), None)
    } else if has("readText") {
        (None, Some(clipboard.read_text()))
    } else {
        return deliver(refused);
    };
    wasm_bindgen_futures::spawn_local(async move {
        let read = match (all, text_only) {
            (Some(all), _) => match wasm_bindgen_futures::JsFuture::from(all).await {
                Ok(items) => clipboard_items(&items).await,
                Err(e) => {
                    log::warn!("The browser did not read the clipboard: {e:?}");
                    refused
                }
            },
            (None, Some(text)) => match wasm_bindgen_futures::JsFuture::from(text).await {
                Ok(text) => ClipboardRead { text: text.as_string(), ..Default::default() },
                Err(e) => {
                    log::warn!("The browser did not read the clipboard's text: {e:?}");
                    refused
                }
            },
            (None, None) => refused,
        };
        deliver(read);
    });
}

/// The first plain text and the first HTML among the clipboard's items.
async fn clipboard_items(items: &wasm_bindgen::JsValue) -> ClipboardRead {
    let mut read = ClipboardRead::default();
    for item in js_sys::Array::from(items).iter() {
        let Ok(item) = item.dyn_into::<web_sys::ClipboardItem>() else { continue };
        let types: Vec<String> = item.types().iter().filter_map(|t| t.as_string()).collect();
        for (mime, slot) in [("text/plain", &mut read.text), ("text/html", &mut read.html)] {
            if slot.is_none() && types.iter().any(|t| t == mime) {
                *slot = clipboard_text(&item, mime).await;
            }
        }
    }
    read
}

/// One flavour of a clipboard item, as text.
async fn clipboard_text(item: &web_sys::ClipboardItem, mime: &str) -> Option<String> {
    let blob = wasm_bindgen_futures::JsFuture::from(item.get_type(mime)).await.ok()?.dyn_into::<web_sys::Blob>().ok()?;
    wasm_bindgen_futures::JsFuture::from(blob.text()).await.ok()?.as_string()
}
