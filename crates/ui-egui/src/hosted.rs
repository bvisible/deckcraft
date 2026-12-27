// //// Neoffice — added file (no upstream equivalent): the presentations a hosting page sends, and its answers to the saves.

//! A page that frames the browser build (`?host=parent`: the Drive of the Suite, Neodesk's window) sends the
//! presentation to edit (`deckcraft:open`, [`open`]), is handed every file the editor would download
//! (`deckcraft:save`), and answers how storing it went (`deckcraft:saved {name, ok, error}`, Neoffice's addition to
//! upstream's bridge contract). `apps/deckcraft-web/src/host.rs` carries the messages; nothing here touches the browser.
//!
//! Each file the page is handed finishes later, as one in a save picker does: the app holds its ticket (a [`PickId`],
//! `SlideApp::pending_files`) and the page's answer ends it ([`HostSaves::take`], which the web shell's `Files` hands
//! the app). Until then the presentation reads as unsaved; a refusal leaves it so, and the status bar says why.
//!
//! The page has one answer a picker has not: after refusing a save (someone else saved the file since it was
//! opened), it may store those same bytes once the person has settled it there (replacing the other version, or
//! keeping a copy) and say `ok: true` again, with no save of that name still waiting. That records the presentation as
//! it was handed over ([`HostSaves::settle`]): saved again, unless it was changed since.

use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use craft::host::{PickId, Picked};

use crate::SlideApp;

/// The files handed to the hosting page and its answers, shared by the bridge, the shell's `Files` and the shell (a cheap clone).
#[derive(Clone, Default)]
pub struct HostSaves(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// Files handed to the page and not answered, oldest first.
    waiting: VecDeque<(PickId, String)>,
    /// The page's answers the app has not taken yet.
    answers: HashMap<PickId, Picked>,
    /// Names the page said it stored when none of them was waiting (a refused save the person then settled).
    confirmed: Vec<String>,
    /// Files the page refused when none of that name was waiting (an exported picture of several): (name, reason).
    refused: Vec<(String, String)>,
}

impl HostSaves {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `name` was handed to the page as the save `ticket`: it finishes when the page answers.
    pub fn handed(&self, ticket: PickId, name: &str) {
        self.state().waiting.push_back((ticket, name.to_string()));
    }

    /// The save `ticket` could not be handed to the page: it has failed.
    pub fn failed(&self, ticket: PickId, error: String) {
        self.state().answers.insert(ticket, Picked::Failed(error));
    }

    /// The page's answer for `name`: `Ok` when it stored it, the reason otherwise. It ends the oldest file of that name
    /// still waiting (an answer that names no file ends the oldest one). With none waiting, a stored file is the late
    /// answer of a save it refused before, and a refusal is only said (see [`Self::settle`]).
    pub fn answered(&self, name: &str, result: Result<(), String>) {
        let mut state = self.state();
        let at = if name.is_empty() { (!state.waiting.is_empty()).then_some(0) } else { state.waiting.iter().position(|(_, n)| n == name) };
        match (at.and_then(|at| state.waiting.remove(at)), result) {
            (Some((ticket, name)), Ok(())) => {
                state.answers.insert(ticket, Picked::Saved { path: PathBuf::from(name), file_type: None });
            }
            (Some((ticket, _)), Err(error)) => {
                state.answers.insert(ticket, Picked::Failed(error));
            }
            (None, Ok(())) => state.confirmed.push(name.to_string()),
            (None, Err(error)) => state.refused.push((name.to_string(), error)),
        }
    }

    /// How the save `ticket` ended, once.
    pub fn take(&self, ticket: PickId) -> Option<Picked> {
        self.state().answers.remove(&ticket)
    }

    /// The app no longer waits for `ticket`; whether it was a file handed to the page. The page still answers it, and
    /// that answer must not be another file's.
    pub fn forget(&self, ticket: PickId) -> bool {
        let mut state = self.state();
        state.answers.remove(&ticket).is_some() || state.waiting.iter().any(|(waiting, _)| *waiting == ticket)
    }

    /// Files handed to the page that it has not answered yet.
    pub fn waiting(&self) -> usize {
        self.state().waiting.len()
    }

    /// Called by the shell before each of the app's passes: records as saved the presentations whose refused save the page
    /// has stored since, as they were handed over. A later edit is not in those bytes, and stays unsaved.
    pub fn settle(&self, app: &mut SlideApp) {
        let (confirmed, refused) = {
            let mut state = self.state();
            (std::mem::take(&mut state.confirmed), std::mem::take(&mut state.refused))
        };
        for (name, error) in refused {
            app.set_status_message(crate::i18n::Message::Fmt("Couldn't save {name}: {error}", vec![("name", name), ("error", error)]));
        }
        for name in confirmed {
            let Some((uid, snapshot)) = app.refused_saves.remove(&name) else { continue };
            match deckcraft_engine::cmd::file::mark_saved_snapshot(&mut app.session, uid, snapshot, Some(name.clone())) {
                Ok(()) => app.set_status_message(crate::i18n::Message::Fmt("Saved {name}", vec![("name", name)])),
                Err(error) => log::warn!("{name} was stored, but its presentation is gone: {error}"),
            }
        }
    }
}

/// A file the hosting page sent: its name, its bytes, the page's own id for it (the Drive's file id, which the Nora pane tells
/// Nora) and whether the person may only read it.
#[derive(Clone, Debug, Default)]
pub struct PageFile {
    /// The file's name, with the extension that says how it is read.
    pub name: String,
    /// What the file holds.
    pub bytes: Vec<u8>,
    /// The page's name for the file.
    pub id: Option<String>,
    /// The presentation refuses every change; reading, finding, copying and exporting stay.
    pub read_only: bool,
}

/// Opens what the page sent. An `Err` says why it did not open, for the page (`deckcraft:failed`): a name that isn't a
/// presentation's, or a file the editor can't read. The editor then stays on what it had, and the person reads the same
/// words.
pub fn open(app: &mut SlideApp, file: &PageFile) -> Result<(), String> {
    if !crate::app::files::is_presentation_name(&file.name.to_ascii_lowercase()) {
        let why = could_not_open(&file.name, "it is not a presentation (.pptx, .potx, .ppsx, .ppt, .pot, .pps or .deckcraft)");
        app.set_status(why.clone());
        return Err(why);
    }
    app.opened_from_host(Some(&file.name), &file.bytes).map_err(|why| could_not_open(&file.name, &why))?;
    // Said with each file: the next one, sent without it, can be changed again.
    app.session.view_only = file.read_only;
    if let Some(uid) = app.session.active().map(|d| d.uid) {
        crate::nora_pane::name_file(app, uid, file.id.as_deref());
    }
    Ok(())
}

/// `Couldn't open <name>: <why>`, without the name twice when the editor's own words start with it.
pub fn could_not_open(name: &str, why: &str) -> String {
    let why = why.strip_prefix(name).and_then(|rest| rest.strip_prefix(": ")).unwrap_or(why);
    format!("Couldn't open {name}: {why}")
}

#[cfg(test)]
mod tests;
