// //// Neoffice — our own host bridge. Upstream's `host.rs` (v0.16 on) is a thin layer on `craft::web_host`, the bridge the Craft apps
// share; this file is the one the Neoffice hosts (the Suite's Drive, Neodesk's window) talk to, with the answers to a save, the page's
// file id and the read-only opening that the shared bridge has no equivalent for (NEOFFICE_FORK_MARKERS.md). Drop it when upstream's does.

//! The `postMessage` bridge to a same-origin parent page (`?host=parent`), for pages that embed DeckCraft in an
//! `<iframe>`. Messages are plain objects with a `type`:
//!
//! - `deckcraft:ready` (to the parent): `{ version }`, the app is listening; send the file now.
//! - `deckcraft:open` (from the parent): `{ name, bytes, id?, readOnly? }`, `bytes` an `ArrayBuffer` or `Uint8Array`.
//!   `name` is the file's name with its extension, which decides how it is read and what Save writes back. `id` is the
//!   page's own name for the file (the Drive's file id), which Nora's pane tells Nora with each message about that
//!   presentation. `readOnly: true`: the presentation refuses every change; reading, finding, copying and exporting
//!   stay. A page that sends neither changes nothing.
//! - `deckcraft:save` (to the parent): `{ name, bytes }` (a transferred `ArrayBuffer`) for every file DeckCraft would
//!   otherwise download: Save and Save As, and the exports (PDF, PNG…). The parent stores it, or offers it, by the
//!   file's extension. Save hands the presentation back in the format and under the name it came with; one made in the
//!   editor is `<title>.pptx`, and so is one opened from a `.ppt`, `.pot` or `.pps`, which the editor reads but does not
//!   write: the page keeps the old file and gets a new one.
//! - `deckcraft:saved` (from the parent): `{ name, ok, error }`: how storing `name` went. Until it comes the
//!   presentation has unsaved changes; `ok: false` leaves it so and the status bar says why
//!   ([`deckcraft_ui_egui::hosted`]). The Drive of the Suite and Neodesk answer every save.
//! - `deckcraft:dirty` (to the parent): `{ dirty }` whenever unsaved changes appear or go away.
//! - `deckcraft:failed` (to the parent): `{ error }` when the app couldn't start, or couldn't open a file the page
//!   sent (no bytes to read, a name that isn't a presentation's, a file the editor can't read). The editor then stays
//!   on what it had.
//!
//! Only the parent window on the page's own origin is heard or answered, and there is no bridge at all unless a page
//! of the same origin frames the editor. In host mode the editor starts on an empty presentation instead of the sample
//! (it makes way for the page's file), and `?author=<name>` is the name that signs comments.

// //// Neoffice — our bridge, in place of upstream's (see the head of the file).
/// Whether upstream's page API (`window.deckcraft`, a control channel over the whole editor) is installed: only on a page that
/// is neither framed by a hosting page (`hosted`, the bridge) nor connected to Nora (`nora`). The editor refuses control requests
/// while a page hosts it as well (`deckcraft_ui_egui::control::handle`), whatever this says.
pub fn page_api_allowed(hosted: bool, nora: bool) -> bool {
    !hosted && !nora
}

// //// Neoffice — our bridge, in place of upstream's (see the head of the file).
/// The largest file taken from the page, refused before it is copied into the app's memory (the length of the page's own
/// bytes, not a claim).
#[cfg(target_arch = "wasm32")]
const MAX_OPEN_BYTES: u32 = 512 << 20;

// //// Neoffice — our bridge, in place of upstream's (see the head of the file).
#[cfg(target_arch = "wasm32")]
pub use bridge::Bridge;

// //// Neoffice — our bridge, in place of upstream's (see the head of the file).
/// The browser's half: the page's side of the contract.
#[cfg(target_arch = "wasm32")]
mod bridge {
    use std::cell::{Cell, RefCell};
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::Arc;

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    use craft::host::{FileError, Files, PendingPick, PickId, PickRequest, Picked, WriteIntent};
    use craft::platform::browser_files::BrowserFiles;
    use deckcraft_ui_egui::SlideApp;
    use deckcraft_ui_egui::hosted::{self, HostSaves, PageFile};
    use wasm_bindgen::{JsCast as _, JsValue, closure::Closure};

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    use super::MAX_OPEN_BYTES;

    /// The longest user name taken from `?author=`.
    const MAX_AUTHOR_CHARS: usize = 200;

    /// The name of a file that came, or goes, without one.
    const DEFAULT_NAME: &str = "Presentation.pptx";

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    thread_local! {
        /// The page's bridge, for [`HostedFiles`]: `Files` is `Send + Sync` but the page's windows are not. The browser
        /// runs everything on one thread, so a save, called in the pass of the person's gesture, reaches it here.
        static BRIDGE: RefCell<Option<Bridge>> = const { RefCell::new(None) };
    }

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    #[derive(Clone)]
    pub struct Bridge {
        window: web_sys::Window,
        parent: web_sys::Window,
        origin: String,
        /// The files handed to the page and its answers.
        saves: HostSaves,
        /// What the page sent, opened before the app's next pass; an `Err` is a message that held no file to open.
        arrived: Rc<RefCell<Vec<Result<PageFile, String>>>>,
        /// The unsaved-changes state last reported to the parent.
        reported: Rc<Cell<Option<bool>>>,
    }

    impl Bridge {
        /// The bridge, when the page asked for it (`?host=parent`) and a page of its own origin
        /// frames it; `None` otherwise, and the editor then behaves as it always did.
        pub fn requested() -> Option<Self> {
            if query_param("host").as_deref() != Some("parent") {
                return None;
            }
            let window = web_sys::window()?;
            let parent = window.parent().ok().flatten()?;
            if js_sys::Object::is(&parent, &window) {
                return None;
            }
            // An opaque origin ("null") can't be addressed, and a parent whose origin can't be read
            // is on another one: neither is a host.
            let origin = window.location().origin().ok().filter(|o| o != "null")?;
            if parent.location().origin().ok().as_deref() != Some(origin.as_str()) {
                return None;
            }
            Some(Self { window, parent, origin, saves: HostSaves::default(), arrived: Rc::default(), reported: Rc::default() })
        }

        /// The files service of a hosted editor: the browser's, but what is saved goes to the page. From here on the page
        /// is heard.
        pub fn connect(&self, inner: BrowserFiles, ctx: egui::Context) -> Arc<HostedFiles> {
            self.listen(ctx);
            BRIDGE.with(|bridge| *bridge.borrow_mut() = Some(self.clone()));
            Arc::new(HostedFiles { inner, saves: self.saves.clone() })
        }

        /// `?author=`: the host's name for the user, which signs comments.
        pub fn author() -> Option<String> {
            let author: String = query_param("author")?.trim().chars().take(MAX_AUTHOR_CHARS).collect();
            (!author.is_empty()).then_some(author)
        }

        /// The editor listens: the page can send the file.
        pub fn post_ready(&self) {
            self.send(&[("type", "deckcraft:ready".into()), ("version", env!("CARGO_PKG_VERSION").into())]);
        }
        // //// Neoffice — our bridge, in place of upstream's (see the head of the file).

        pub fn post_failed(&self, error: &str) {
            self.send(&[("type", "deckcraft:failed".into()), ("error", error.into())]);
        }

        /// Before each pass: the page's files open, and what it said of the saves reaches the app.
        pub fn before_pass(&self, app: &mut SlideApp) {
            for file in std::mem::take(&mut *self.arrived.borrow_mut()) {
                if let Err(error) = file.and_then(|file| hosted::open(app, &file)) {
                    log::error!("{error}");
                    self.post_failed(&error);
                }
            }
            self.saves.settle(app);
        }

        /// After each pass: the page hears when unsaved changes appear or go away.
        pub fn after_pass(&self, app: &SlideApp) {
            let dirty = app.session.documents().iter().any(|d| d.is_dirty());
            if self.reported.get() != Some(dirty) && self.send(&[("type", "deckcraft:dirty".into()), ("dirty", dirty.into())]) {
                self.reported.set(Some(dirty));
            }
        }

        /// Hands a file to the page; the name it goes under, which the page's answer names.
        fn post_save(&self, path: &Path, bytes: &[u8]) -> Result<String, String> {
            let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| DEFAULT_NAME.to_string());
            let buffer = js_sys::Uint8Array::from(bytes).buffer();
            let message = message(&[("type", "deckcraft:save".into()), ("name", name.as_str().into()), ("bytes", buffer.clone().into())])
                .ok_or_else(|| "couldn't build the message".to_string())?;
            self.parent
                .post_message_with_transfer(&message, &self.origin, &js_sys::Array::of1(&buffer))
                .map_err(|e| e.as_string().unwrap_or_else(|| format!("{e:?}")))?;
            Ok(name)
        }

        fn listen(&self, ctx: egui::Context) {
            let parent = self.parent.clone();
            let origin = self.origin.clone();
            let saves = self.saves.clone();
            let arrived = self.arrived.clone();
            let on_message = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |event: web_sys::MessageEvent| {
                if event.origin() != origin || !event.source().is_some_and(|s| js_sys::Object::is(&s, &parent)) {
                    return;
                }
                let data = event.data();
                match string(&data, "type").as_deref() {
                    Some("deckcraft:open") => {
                        let name = string(&data, "name").filter(|n| !n.trim().is_empty()).unwrap_or_else(|| DEFAULT_NAME.to_string());
                        arrived.borrow_mut().push(match bytes(&data) {
                            // Only an explicit `true` is read-only: a page that does not know the field changes nothing.
                            Ok(bytes) => Ok(PageFile { name, bytes, id: string(&data, "id"), read_only: boolean(&data, "readOnly") == Some(true) }),
                            Err(why) => Err(hosted::could_not_open(&name, &why)),
                        });
                    }
                    Some("deckcraft:saved") => {
                        let name = string(&data, "name").unwrap_or_default();
                        if boolean(&data, "ok") != Some(false) {
                            saves.answered(&name, Ok(()));
                        } else {
                            let error =
                                string(&data, "error").filter(|e| !e.trim().is_empty()).unwrap_or_else(|| "the page did not say why".to_string());
                            log::error!("the hosting page could not save {name}: {error}");
                            saves.answered(&name, Err(error));
                        }
                    }
                    _ => return,
                }
                ctx.request_repaint();
            });
            if self.window.add_event_listener_with_callback("message", on_message.as_ref().unchecked_ref()).is_ok() {
                // The listener lives as long as the page.
                on_message.forget();
            }
        }

        /// Posts a message to the parent; false if it couldn't be sent.
        fn send(&self, fields: &[(&str, JsValue)]) -> bool {
            message(fields).is_some_and(|m| self.parent.post_message(&m, &self.origin).is_ok())
        }
    }

    /// The files of a hosted editor: a picture, a sound or an outline is still picked in the browser; a save, and every file
    /// that would be downloaded, goes to the page and stays unanswered until the page says how storing it went
    /// ([`HostSaves`]). Upstream's says "saved" as soon as the file is handed over.
    pub struct HostedFiles {
        inner: BrowserFiles,
        saves: HostSaves,
    }

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    fn post(path: &Path, bytes: &[u8]) -> Result<String, String> {
        BRIDGE.with(|bridge| match bridge.borrow().as_ref() {
            Some(bridge) => bridge.post_save(path, bytes),
            None => Err("no hosting page".to_string()),
        })
    }

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    impl Files for HostedFiles {
        fn pick(&self, request: PickRequest) -> PickId {
            self.inner.pick(request)
        }

        fn take_answer(&self, id: PickId) -> Option<Picked> {
            self.saves.take(id).or_else(|| self.inner.take_answer(id))
        }

        fn forget(&self, id: PickId) {
            if !self.saves.forget(id) {
                self.inner.forget(id);
            }
        }

        fn pending_pick(&self) -> Option<PendingPick> {
            self.inner.pending_pick()
        }

        fn read(&self, path: &Path) -> Result<Vec<u8>, FileError> {
            self.inner.read(path)
        }

        /// A file of an export of several (pictures of every slide): handed to the page with no ticket; a refusal shows in the
        /// status bar when it comes ([`HostSaves::settle`]).
        fn write(&self, path: &Path, bytes: &[u8], _intent: WriteIntent) -> Result<bool, FileError> {
            post(path, bytes).map(|_| true).map_err(FileError::Other)
        }

        fn last_folder(&self, purpose: &str) -> Option<PathBuf> {
            self.inner.last_folder(purpose)
        }

        fn save(&self, request: PickRequest, bytes: Vec<u8>) -> PickId {
            let name = request.file_name.clone().unwrap_or_else(|| DEFAULT_NAME.to_string());
            // The browser's files own the id space: a Folder pick opens no picker there and only yields an id, released and
            // reused for this save.
            let id = self.inner.pick(PickRequest::folder("hosted-save"));
            self.inner.forget(id);
            match post(Path::new(&name), &bytes) {
                Ok(name) => self.saves.handed(id, &name),
                Err(error) => self.saves.failed(id, error),
            }
            id
        }

        fn can_pick(&self) -> bool {
            self.inner.can_pick()
        }

        fn browser_saves(&self) -> bool {
            true
        }

        fn saves_to_page(&self) -> bool {
            true
        }
    }

    fn query_param(key: &str) -> Option<String> {
        let search = web_sys::window()?.location().search().ok()?;
        web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(key)
    }

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    fn message(fields: &[(&str, JsValue)]) -> Option<js_sys::Object> {
        let m = js_sys::Object::new();
        for (key, value) in fields {
            js_sys::Reflect::set(&m, &JsValue::from_str(key), value).ok()?;
        }
        // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
        Some(m)
    }

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    fn string(data: &JsValue, key: &str) -> Option<String> {
        js_sys::Reflect::get(data, &JsValue::from_str(key)).ok()?.as_string()
    }

    // //// Neoffice — our bridge, in place of upstream's (see the head of the file).
    fn boolean(data: &JsValue, key: &str) -> Option<bool> {
        js_sys::Reflect::get(data, &JsValue::from_str(key)).ok()?.as_bool()
    }

    /// `bytes` as an `ArrayBuffer` or `Uint8Array`, unless it is over [`MAX_OPEN_BYTES`].
    fn bytes(data: &JsValue) -> Result<Vec<u8>, String> {
        let none = || "the page sent no bytes to read (an ArrayBuffer or a Uint8Array)".to_string();
        let bytes = js_sys::Reflect::get(data, &JsValue::from_str("bytes")).map_err(|_| none())?;
        let array = if let Some(array) = bytes.dyn_ref::<js_sys::Uint8Array>() {
            array.clone()
        } else if bytes.is_instance_of::<js_sys::ArrayBuffer>() {
            js_sys::Uint8Array::new(&bytes)
        } else {
            return Err(none());
        };
        if array.length() > MAX_OPEN_BYTES {
            return Err(format!("it is over {} MiB", MAX_OPEN_BYTES >> 20));
        }
        Ok(array.to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::page_api_allowed;

    /// Upstream's page API (`window.deckcraft`) is a control channel over the whole editor: it is installed only on a page that no page hosts
    /// and that is not connected to Nora (and the editor refuses control requests while a page hosts it, whatever this says).
    #[test]
    fn the_page_api_is_installed_only_without_a_host() {
        assert!(page_api_allowed(false, false));
        assert!(!page_api_allowed(true, false), "a page frames the editor");
        assert!(!page_api_allowed(true, true));
        assert!(!page_api_allowed(false, true), "the page connects Nora");
    }
}
