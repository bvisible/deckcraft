// //// Neoffice — added file (no upstream equivalent): the Nora assistant pane, built on craft-nora and craft-nora-ui.

//! The Nora pane: Neoffice's assistant, in a pane at the right of the window. It is the pane NeoWrite (WordCraft)
//! has, so that the same Nora works in every editor.
//!
//! Nora (the agent, her memory and her tools) lives on the Neoffice server. This pane is her chat window: it keeps a
//! [`NoraSession`] (the conversation, from `craft-nora`) and draws it with [`NoraPanel`] (from `craft-nora-ui`). It is
//! off until Preferences › Assistant or the `ui.nora` command turns it on; the browser build turns it on when the
//! page that hosts it offers Nora.
//!
//! The pane never opens a connection itself. The host makes the HTTP calls with its own session and credentials
//! ([`crate::Services::nora_http`]) and delivers the answers ([`crate::Services::nora_inbox`]). Without a connection
//! the pane says that Nora isn't available and offers no text box.
//!
//! What Nora asks for in the presentation (the `doc_*` actions) is played with DeckCraft's own commands, through
//! [`SlideApp::run`], the way its MCP tools play them:
//! - **Observe**: every slide's title and text in order, the current slide marked, and the slide count; the text cut at
//!   a length that fits her; the selection.
//! - **Execute** and **Batch**: DeckCraft's commands by id. Not those that open, save or close a presentation or the
//!   application, not those that are the person's (the interface: views, panes, zoom, dark mode, the slide show, this
//!   pane; their undo history; their clipboard; media playback), and none with a parameter that reaches a file of the
//!   computer.
//! - **SelectText**: the n-th occurrence of a text on the current slide (its shapes in order, then its notes).
//! - **TypeText**: into the text being edited, else into the one selected shape that holds text (its text replaced, as
//!   typing on a selected shape does), else into the slide's empty body placeholder, else into a new text box below the
//!   title, where the slide has the most free room.
//! - **RenderPage**: a slide as a picture (`file.render`); the page number is the slide number.
//! - **Save**: the app's `file.save` (for a presentation without a file of its own, its Save As: the hosting page, a
//!   dialog, or a download).
//! - **Undo**: takes back Nora's last change whole, unless the presentation changed since.
//!
//! An action that fails leaves the presentation as it was, its undo history included, and what Nora changed can be
//! undone a whole action at a time.
//!
//! Once an action changed the presentation, the links it really wrote are read ([`guard`]): a link to a file or to a
//! program, which the server could not see in what Nora asked for, takes the whole action back, and Nora is told why.
//!
//! The page that hosts the editor names the file it opened (the Drive's file id, [`name_file`]): Nora is told it with
//! each message, and the server reads it again under the person's rights.

mod guard;

use std::sync::Arc;

use craft::platform::clock::monotonic_ms;
use craft::ui::runtime::windows::WindowHost;
use craft_nora::{
    AppKind, CommandCall, CommandPolicy, DocActionKind, DocumentCall, DocumentInfo, HttpRequest, HttpResponse, Input, NoraError, NoraSession, Output,
    PageContext, Selection, SessionConfig,
};
use craft_nora_ui::{
    ActivityWords, CorrectionWords, LauncherWords, NoraLabels, NoraPanel, PaneMemory, PaneWords, PanelAction, ResumeWords, VoiceWords, drive,
};
use deckcraft_engine::{DocState, History, Target};
use deckcraft_model::{PhType, Presentation, Shape, ShapeId, ShapeKind, TextBody};
use egui::Ui;
use serde_json::{Value, json};

use crate::SlideApp;
use crate::i18n::{fmt_plain as fmt, t};

/// The most characters of the selection told to Nora with a message; she reads the presentation herself when she needs
/// more.
const MAX_SELECTION_CHARS: usize = 2_000;

/// The most characters of the presentation told to Nora when she reads it (as in WordCraft).
const MAX_OBSERVED_CHARS: usize = 50_000;

/// Parameter names that would reach a file of the computer. A command given one is refused. (`dir` is a direction for
/// DeckCraft: Delete Text, Text Direction, Distribute, a shadow's; its commands read a file by `path` only.)
const FILE_KEYS: &[&str] = &["path", "paths", "file", "files", "filename", "folder", "directory"];

/// Engine commands that are the person's rather than the presentation's: the slide show and the switch to another open
/// presentation (the interface); their undo history (`edit.undo` and `edit.redo` take back the person's own work, and
/// the pane's Undo would then take back theirs as Nora's); their clipboard (`edit.copy`, `edit.cut`, and `edit.paste`
/// with `edit.pasteText` and `edit.pasteSpecial`: every open presentation shares it, so Nora would read what they copied
/// elsewhere); and the playback
/// of a presentation's media, which decodes a file's audio or video (`media.play`, `media.seek`, `media.toggle`, and
/// `media.posterFrame`, which decodes a frame): only the person's click does that; and the player of their screen
/// (`media.pause`, `media.stop`, and `media.gifPlay`, which pauses or plays a GIF's animation in their view), which the
/// server refuses as well (neoffice_theme `SERVER_REFUSED`).
const THE_PERSON_S: &[&str] = &[
    "show.fromStart",
    "show.fromCurrent",
    "window.",
    "edit.undo",
    "edit.redo",
    "edit.copy",
    "edit.cut",
    "edit.paste",
    "media.play",
    "media.seek",
    "media.toggle",
    "media.posterFrame",
    "media.pause",
    "media.stop",
    "media.gifPlay",
];

/// The height of a new text box of Nora's, before it grows to its text.
const NEW_BOX_HEIGHT: f64 = 36.0;

/// The room left above a new text box in the free strip it goes in.
const BAND_GAP: f64 = 12.0;

/// How deep groups are read (DeckCraft's own walks stop there too).
const MAX_DEPTH: usize = 64;

const NO_PRESENTATION: &str = "no presentation is open";

/// The files the hosting page named that are remembered, the oldest forgotten beyond.
const MAX_NAMED_FILES: usize = 32;

/// What Nora may play in a presentation: the editing commands. Not those that open, save or close a presentation or
/// the application (the default policy), and not those that belong to the person: the interface, Neoffice's (`ui.`,
/// this pane) and DeckCraft's views, panes, zoom, ribbon and dark mode ([`crate::app::catalog::UI_COMMANDS`]), and the others in
/// [`THE_PERSON_S`] (the slide show, their undo history, their clipboard, media playback).
fn policy() -> CommandPolicy {
    let theirs = crate::app::catalog::UI_COMMANDS.iter().map(|c| c.id).chain(THE_PERSON_S.iter().copied());
    theirs.fold(CommandPolicy::default().deny_prefix("ui."), |policy, id| policy.deny_prefix(id))
}

/// What the pane keeps between frames: the conversation, the panel that draws it, and what Nora changed.
pub struct NoraState {
    session: NoraSession,
    panel: NoraPanel,
    /// The changes of Nora's that Undo can take back, the newest last: one per change the conversation counts.
    changes: Vec<Change>,
    /// Nora's actions that wait for the pointer to let go of the presentation, or for the slides (see [`holds`]).
    waiting: Vec<Waiting>,
    /// The person is dragging something somewhere in the window ([`pointer_busy`]), as of the last pass.
    dragging: bool,
    /// Nora's saves the hosting page has not answered yet ([`settled`]).
    saving: Vec<Saving>,
    /// The file each presentation is, by its uid, as the page that hosts the editor named it ([`name_file`]).
    files: Vec<(u64, String)>,
}

/// One of Nora's actions that waits ([`holds`]): since when, and for which presentation.
struct Waiting {
    call: DocumentCall,
    since_ms: f64,
    uid: Option<u64>,
}

impl Waiting {
    fn new(app: &SlideApp, call: DocumentCall) -> Self {
        Waiting { call, since_ms: monotonic_ms(), uid: app.session.active().map(|d| d.uid) }
    }
}

/// A Save of Nora's that finishes when the hosting page (or the browser's picker) answers.
struct Saving {
    id: u64,
    uid: u64,
    /// The presentation as it was handed over: saved once the engine holds it as the saved one.
    handed: Arc<Presentation>,
    since_ms: f64,
}

/// How long an action may wait for the person to come back to the slides before it is not played: craft-nora's own
/// limit for a page that ran nothing ([`SessionConfig::frozen_ms`]). Nora asks again meanwhile, so an older one would
/// be played late, and twice.
const MAX_WAIT_MS: f64 = 60_000.0;

/// Why a waiting action was not played, for Nora.
const WAITED_TOO_LONG: &str =
    "not done: the File tab or a slide show covered the slides for more than a minute after this was asked; ask again if it is still wanted";
const OTHER_PRESENTATION: &str = "not done: another presentation became the active one while this waited; ask again if it is still wanted";

/// One change Nora made: in which presentation, how many undo steps it took, and the presentation as she left it.
struct Change {
    uid: u64,
    steps: usize,
    after: Arc<Presentation>,
}

impl Default for NoraState {
    fn default() -> Self {
        let context = PageContext::editor(AppKind::Deck, DocumentInfo::named(""));
        let config = SessionConfig { policy: policy(), ..SessionConfig::default() };
        // The panel draws its own head and close button (the pane's frame is empty: `pane`).
        let mut panel = NoraPanel::new();
        panel.closable = true;
        NoraState {
            session: NoraSession::new(config, context),
            panel,
            changes: Vec::new(),
            waiting: Vec::new(),
            dragging: false,
            saving: Vec::new(),
            files: Vec::new(),
        }
    }
}

/// The page that hosts the editor says which of its files presentation `uid` is (`id`, the Drive's file id sent with
/// the file), or that it names none. Nora is told the id with each message about that presentation
/// ([`DocumentInfo::file_id`] keeps only what reads as one); the server never believes it as it comes, it reads the
/// file again under the person's rights. A host that names no file changes nothing.
pub fn name_file(app: &mut SlideApp, uid: u64, id: Option<&str>) {
    let files = &mut app.nora.files;
    files.retain(|(named, _)| *named != uid);
    if let Some(id) = id.and_then(DocumentInfo::file_id) {
        files.push((uid, id));
        let excess = files.len().saturating_sub(MAX_NAMED_FILES);
        files.drain(..excess);
    }
}

/// The file the hosting page named presentation `uid` ([`name_file`]), if it named one.
pub fn named_file(app: &SlideApp, uid: u64) -> Option<&str> {
    app.nora.files.iter().find(|(named, _)| *named == uid).map(|(_, id)| id.as_str())
}

/// The name the pane's state is remembered under in the browser (craft-nora-ui `PaneMemory`).
const MEMORY: &str = "deckcraft";

/// Opens the pane where the page offers Nora, unless the person closed it on an earlier visit (remembered in the browser,
/// open when nothing is).
pub fn open_as_remembered(app: &mut SlideApp) -> Result<Value, String> {
    app.run("ui.nora", json!({"on": PaneMemory::new(MEMORY).open()}))
}

/// Nora's button in the title bar, whatever tab of the ribbon is in view, where the page offers Nora (craft-nora-ui
/// `launcher`, NeoMail's « Ask Nora »): the first of the bar's controls at the right, with its words where the window has the
/// room and her sphere alone where it has not. A click opens or closes the pane on the same conversation, and the person's
/// choice is remembered in the browser. Lit while the pane is open. Returns whether it was clicked: [`toggle`] does the rest.
pub fn top_button(app: &SlideApp, ui: &mut Ui) -> bool {
    if app.services.nora_http.is_none() {
        return false;
    }
    let words = LauncherWords { label: t("Ask Nora").to_string(), tip: t("Nora, the Neoffice assistant").to_string() };
    let open = app.ui.nora_pane;
    let compact = ui.ctx().content_rect().width() < COMPACT_BELOW;
    let response = craft_nora_ui::launcher::button_sized(ui, &words, open, compact);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, &words.label));
    response.clicked()
}

/// Opens or closes the pane, the person's choice remembered for their next visit.
pub fn toggle(app: &mut SlideApp) {
    let open = app.ui.nora_pane;
    if app.run("ui.nora", json!({"on": !open})).is_ok() {
        PaneMemory::new(MEMORY).remember(!open);
    }
}

/// The window width below which Nora's button is her sphere alone: the title bar's other controls need the rest.
const COMPACT_BELOW: f32 = 900.0;

/// The pane at the right of the window. The panel draws its own canvas and head (her sphere and her name, a new
/// conversation, a close button; the Neoffice design system's, `craft_nora_ui`), so the frame has no fill and no margin: the
/// panel's separator line, which every side panel has, is the only line.
pub fn pane(app: &mut SlideApp, ui: &mut Ui) {
    egui::Panel::right("nora_pane").resizable(true).default_size(340.0).size_range(280.0..=560.0).frame(egui::Frame::NONE).show(ui, |ui| {
        show(app, ui);
        // The close button is the panel's: it runs the command the title row's cross ran.
        if app.nora.panel.take_close_request() {
            let _ = app.run("ui.nora", json!({"on": false}));
            PaneMemory::new(MEMORY).remember(false);
        }
    });
}

/// The pane is closed: a dictation under way is given up, its microphone closed and its words, on their way or not, dropped
/// (craft-nora-ui `NoraPanel::cancel_dictation`, craft-nora `Input::CancelDictation`). Called on each frame the pane is off,
/// whatever closed it and whatever the window shows ([`pump_hidden`]); without a dictation it does nothing.
fn let_go(app: &mut SlideApp) {
    app.nora.panel.cancel_dictation();
    if app.nora.session.dictating() || app.nora.session.dictation().is_some() {
        app.nora.session.handle(Input::CancelDictation);
    }
}

/// The conversation's frame while the pane is on but not drawn: the File tab (or the start screen) or a slide show
/// covers the window. Its clock goes on, Nora's answers are read and her calls made, so a turn is not taken for one lost
/// to a tab in the background when the person comes back; her actions in the presentation wait for the slides to be on
/// screen again ([`holds`]).
pub fn keep_up(app: &mut SlideApp, ctx: &egui::Context) {
    let mut outputs = drive(ctx, &mut app.nora.session);
    outputs.extend(incoming(app, ctx));
    perform(app, outputs, ctx);
}

/// Nora's pump while the window is hidden: with the window behind another (or the tab in the background) the browser
/// draws no frame and eframe runs only `logic`, so neither the pane's pump ([`show`]) nor [`keep_up`] ever runs and Nora's
/// actions wait in the queue, the server asking again every fifteen seconds. Called from `SlideApp::logic`, it reads her
/// queue, plays her actions and sends the answers while nothing is drawn; where a frame is drawn nothing changes. As for
/// [`keep_up`], only while the pane is on (the conversation is the person's to close).
///
/// As it runs on every frame, drawn or not, it is also where a pane that is off gives its dictation up (`let_go`): the
/// pane is closed by its close button, Nora's button, Preferences or the page, and the window may show the File tab or a
/// slide show when it is.
pub fn pump_hidden(app: &mut SlideApp, ctx: &egui::Context) {
    if !app.ui.nora_pane {
        let_go(app);
    }
    if !app.ui.nora_pane || app.services.nora_http.is_none() || !app.nora.session.is_busy() || WindowHost::of(ctx).visible() {
        return;
    }
    keep_up(app, ctx);
}

/// Draws the pane's content (inside the pane's frame) and moves the conversation along.
pub fn show(app: &mut SlideApp, ui: &mut Ui) {
    // The frame's tick first, then the answers: after a gap without frames (a tab in the background) the session knows it
    // before it reads an answer that waited in the page, whose action it then refuses rather than plays late, and offers
    // to resume the request (craft-libs ed1cb40, 1f01bcc).
    let mut outputs = drive(ui.ctx(), &mut app.nora.session);
    outputs.extend(incoming(app, ui.ctx()));
    app.nora.panel.labels = labels();
    let filed = app.session.active().is_some_and(|d| named_file(app, d.uid).is_some());
    app.nora.panel.pane_words = pane_words(filed);
    app.nora.panel.activity_words = activity_words();
    app.nora.panel.voice_words = voice_words();
    app.nora.panel.resume_words = resume_words();
    app.nora.panel.correction_words = correction_words();
    // The panel takes its words for a failure of the connection once, when it is made: given again each frame, as the
    // labels, so that they follow the pane's language.
    app.nora.panel = std::mem::take(&mut app.nora.panel).with_error_words(error_words);
    // The microphone only where the host carries the recording to the server, and in the interface's language.
    app.nora.panel.dictation = app.services.nora_dictation;
    app.nora.session.set_language(crate::i18n::current().code());
    app.nora.panel.offline = app.services.nora_http.is_none().then(|| t("Nora isn't available in this version yet").to_string());
    app.nora.panel.open_links = app.services.nora_open.is_some();
    for action in app.nora.panel.show(ui, &app.nora.session) {
        match &action {
            PanelAction::Send(_) => {
                // Where the user is, as of the message: told to Nora with it, never read on every frame.
                let context = context_of(app);
                outputs.extend(app.nora.session.handle(Input::SetContext(context)));
            }
            // A new conversation can't undo the old one's changes, and what the old one asked for no longer runs.
            PanelAction::NewConversation => {
                app.nora.changes.clear();
                app.nora.waiting.clear();
            }
            _ => {}
        }
        outputs.extend(app.nora.session.handle(action.into_input()));
    }
    perform(app, outputs, ui.ctx());
    if !app.nora.waiting.is_empty() {
        ui.ctx().request_repaint();
    }
}

/// What the conversation has for this frame: what the host's answers ask for, and the actions that waited for the
/// pointer.
fn incoming(app: &mut SlideApp, ctx: &egui::Context) -> Vec<Output> {
    app.nora.dragging = ctx.input(|input| input.pointer.primary_down() && input.pointer.is_decidedly_dragging());
    let mut outputs = settled(app);
    // The older ones first: actions play in the order Nora asked for them.
    outputs.extend(released(app));
    outputs.extend(deliver_answers(app));
    outputs
}

/// The answers the host delivered since the last frame, fed to the conversation.
fn deliver_answers(app: &mut SlideApp) -> Vec<Output> {
    let Some(inbox) = app.services.nora_inbox.clone() else { return Vec::new() };
    let answers = std::mem::take(&mut *inbox.lock().unwrap_or_else(|e| e.into_inner()));
    answers.into_iter().flat_map(|answer| app.nora.session.handle(Input::Http(answer))).collect()
}

/// Whether the pointer is in the middle of changing the presentation: a drag on the slide (moving or resizing
/// shapes, or a tool's: drawing a shape, a text box, ink or a freeform, selecting text), or any other drag in the
/// window: a guide, a slide in the thumbnails or the slide sorter, a whole section, an object's row in the Selection pane, whose
/// lists keep their drags to themselves.
/// Nora's actions wait for it, as craft-nora's host contract has them wait for the person's gesture: played now, they
/// would become part of that gesture and its one undo step, change the text or the shapes it points at, or move the
/// slides, the object or the guide it drags by their index.
fn pointer_busy(app: &SlideApp) -> bool {
    app.nora.dragging || app.session.tool.dragging() || app.session.active().is_some_and(|d| d.interaction.is_some())
}

/// Whether one of Nora's actions waits: for the pointer ([`pointer_busy`]), or, when it would change the presentation or
/// open something on the person's screen (Save, Print), for the slides, while the File tab (or the start screen) or a
/// slide show covers them: the person does not see what changes, and a slide show moves through slides that would
/// change under it. A read (the presentation, a slide's picture, its PDF or file for an e-mail) goes on meanwhile.
fn holds(app: &SlideApp, kind: &DocActionKind) -> bool {
    let away = app.backstage.is_some() || app.show.is_some();
    let reads = matches!(kind, DocActionKind::Observe | DocActionKind::RenderPage { .. } | DocActionKind::ExportPdf | DocActionKind::ExportFile);
    pointer_busy(app) || (away && !reads)
}

/// The actions that waited, once none of them has to: in their order, except the ones that waited more than
/// [`MAX_WAIT_MS`] or for a presentation that is no longer the active one, which Nora is told were not played.
fn released(app: &mut SlideApp) -> Vec<Output> {
    if app.nora.waiting.iter().any(|w| holds(app, &w.call.kind)) {
        return Vec::new();
    }
    let now = monotonic_ms();
    let active = app.session.active().map(|d| d.uid);
    let mut outputs = Vec::new();
    for w in std::mem::take(&mut app.nora.waiting) {
        let refused = if now - w.since_ms > MAX_WAIT_MS {
            Some(WAITED_TOO_LONG)
        } else if w.uid != active {
            Some(OTHER_PRESENTATION)
        } else {
            None
        };
        match refused {
            Some(why) => outputs.extend(app.nora.session.handle(Input::DocumentResult { id: w.call.id, result: Err(why.into()) })),
            None => outputs.push(Output::Document(w.call)),
        }
    }
    outputs
}

/// The answers to Nora's saves that waited for the hosting page: saved once the engine holds the presentation she had saved as
/// the saved one, refused once nothing waits any more (the status bar has the reason), given up after [`MAX_WAIT_MS`].
fn settled(app: &mut SlideApp) -> Vec<Output> {
    let now = monotonic_ms();
    let mut outputs = Vec::new();
    for saving in std::mem::take(&mut app.nora.saving) {
        let d = app.session.documents().iter().find(|d| d.uid == saving.uid);
        let name = d.map(name_of).unwrap_or_default();
        let result = if d.is_some_and(|d| Arc::ptr_eq(&d.saved_doc, &saving.handed)) {
            Ok(json!({"saved": true, "name": name}))
        } else if app.document_save_pending(saving.uid) {
            if now - saving.since_ms <= MAX_WAIT_MS {
                app.nora.saving.push(saving);
                continue;
            }
            Err(format!("{name} was handed over to be saved, but nothing says yet that it was stored"))
        } else {
            let why = app.status.as_ref().map(|(message, _)| format!(": {message}")).unwrap_or_default();
            Err(format!("{name} was not saved{why}"))
        };
        outputs.extend(app.nora.session.handle(Input::DocumentResult { id: saving.id, result }));
    }
    outputs
}

/// Does what the conversation asks: a call goes to the host, a document action is played (or waits for the pointer), a
/// change repaints. The results and the missing-connection answers come back as inputs and may ask for more, so this
/// goes round a few times at most.
fn perform(app: &mut SlideApp, outputs: Vec<Output>, ctx: &egui::Context) {
    let mut queue = outputs;
    for _ in 0..8 {
        if queue.is_empty() {
            return;
        }
        let mut next = Vec::new();
        for output in std::mem::take(&mut queue) {
            match output {
                Output::Http(request) => next.extend(send(app, request)),
                // Behind the ones that already wait, too, so that they keep their order.
                Output::Document(call) if holds(app, &call.kind) || !app.nora.waiting.is_empty() => {
                    let waiting = Waiting::new(app, call);
                    app.nora.waiting.push(waiting);
                }
                // A save the page (or a picker) answers later: so does Nora's ([`settled`]).
                Output::Document(call) if matches!(call.kind, DocActionKind::Save) => match save(app) {
                    Ok(Saved::Now(value)) => next.extend(app.nora.session.handle(Input::DocumentResult { id: call.id, result: Ok(value) })),
                    Ok(Saved::Later { uid, handed }) => {
                        app.nora.saving.push(Saving { id: call.id, uid, handed, since_ms: monotonic_ms() });
                        ctx.request_repaint();
                    }
                    Err(error) => next.extend(app.nora.session.handle(Input::DocumentResult { id: call.id, result: Err(error) })),
                },
                Output::Document(call) => {
                    let result = run_document(app, &call.kind);
                    next.extend(app.nora.session.handle(Input::DocumentResult { id: call.id, result }));
                }
                Output::Changed => ctx.request_repaint(),
                // A page of the instance (a card's Open), by the host.
                Output::Open(path) => {
                    if let Some(open) = &app.services.nora_open {
                        open(&path);
                    }
                }
            }
        }
        queue = next;
    }
}

/// Plays one action of Nora in the open presentation. One that changes it is played against a snapshot: if it fails,
/// the presentation, its selection and its undo history go back to the snapshot, so a failed action leaves it as it
/// was; if it succeeds, the change is remembered with the undo steps it took.
fn run_document(app: &mut SlideApp, kind: &DocActionKind) -> Result<Value, String> {
    let changes = kind.modifies() || matches!(kind, DocActionKind::SelectText { .. } | DocActionKind::Undo);
    if !changes {
        return apply(app, kind, &mut 0);
    }
    let Some(before) = Snapshot::take(app) else { return Err(NO_PRESENTATION.into()) };
    let mut steps = 0;
    let mut result = apply(app, kind, &mut steps);
    if result.is_err() {
        before.restore(app);
        return result;
    }
    if kind.modifies() {
        let after = app.session.documents().iter().find(|d| d.uid == before.uid).map_or_else(|| Arc::clone(&before.doc), |d| Arc::clone(&d.doc));
        // The links the action really wrote: one to a file or a program takes it all back.
        let found = guard::added(&before.doc, &after);
        if !found.is_empty() {
            before.restore(app);
            return Err(guard::refusal(&what_ran(kind), &found));
        }
        // An action that changed nothing (no undo step, the same presentation) says so, and leaves nothing to undo: the
        // conversation then keeps nothing to undo for it either (craft-nora from 9d28340, which `Cargo.toml` pins).
        let unchanged = steps == 0 && Arc::ptr_eq(&after, &before.doc) && result.as_mut().is_ok_and(say_unchanged);
        if !unchanged {
            app.nora.changes.push(Change { uid: before.uid, steps, after });
        }
    }
    result
}

/// How Nora is told which of her actions was taken back.
fn what_ran(kind: &DocActionKind) -> String {
    match kind {
        DocActionKind::Execute { command, .. } => format!("`{command}`"),
        DocActionKind::Batch { .. } => "The batch".to_string(),
        DocActionKind::TypeText { .. } => "The typed text".to_string(),
        _ => "The action".to_string(),
    }
}

/// Marks an answer as having changed nothing (`"changed": false`) when it can carry the mark: an object, or no answer
/// at all, which becomes `{"changed": false}`. A list (a batch's results, a gallery) goes under `results`, as in GridCraft:
/// a batch that only read used to leave the pane a change to undo.
fn say_unchanged(value: &mut Value) -> bool {
    match value {
        Value::Object(map) => {
            map.insert("changed".into(), Value::Bool(false));
            true
        }
        Value::Null => {
            *value = json!({"changed": false});
            true
        }
        Value::Array(results) => {
            *value = json!({"results": std::mem::take(results), "changed": false});
            true
        }
        _ => false,
    }
}

/// The open presentation as it was before an action of Nora's.
struct Snapshot {
    uid: u64,
    doc: Arc<Presentation>,
    selection: deckcraft_engine::Selection,
    history: History,
}

impl Snapshot {
    fn take(app: &SlideApp) -> Option<Snapshot> {
        let d = app.session.active()?;
        Some(Snapshot { uid: d.uid, doc: Arc::clone(&d.doc), selection: d.selection.clone(), history: d.history.clone() })
    }

    /// Back to the presentation the action started in, as it was then. Its revision moves on, so that everything drawn
    /// from it is drawn again.
    fn restore(self, app: &mut SlideApp) {
        if let Some(at) = app.session.documents().iter().position(|d| d.uid == self.uid) {
            app.session.set_active(at);
        }
        if let Some(d) = app.session.active_mut().filter(|d| d.uid == self.uid) {
            d.doc = self.doc;
            d.selection = self.selection;
            d.history = self.history;
            d.revision = d.revision.saturating_add(1);
        }
    }
}

/// What Nora is told when she asks for the print dialog where the editor has none: the words the server reads as an
/// editor that does not do it (it then tells the person to use File, Print or Export).
const NO_PRINT_DIALOG: &str = "printing is not available in the editor here: the person prints with File, Print";

fn apply(app: &mut SlideApp, kind: &DocActionKind, steps: &mut usize) -> Result<Value, String> {
    match kind {
        DocActionKind::Observe => observe(app),
        DocActionKind::Execute { command, params } => execute(app, command, params, steps),
        DocActionKind::Batch { commands } => batch(app, commands, steps),
        DocActionKind::SelectText { text, occurrence } => select_text(app, text, *occurrence),
        DocActionKind::TypeText { text, paragraphs } => type_text(app, text, *paragraphs, steps),
        DocActionKind::RenderPage { page, scale } => render_slide(app, *page, *scale),
        DocActionKind::Save => save(app).map(|saved| match saved {
            Saved::Now(value) => value,
            Saved::Later { .. } => json!({"saved": false, "pending": true}),
        }),
        DocActionKind::Undo => undo(app),
        DocActionKind::Print => print(app),
        DocActionKind::ExportPdf => export_pdf(app),
        DocActionKind::ExportFile => export_file(app),
    }
}

/// The print dialog on the presentation's PDF (its slides, as File › Export › PDF lays them out): the browser's, through
/// the host's `print`, or, on the desktop, the system's PDF viewer, which has the printers (File › Print's way). Nothing
/// reaches a printer before the person confirms there.
fn print(app: &mut SlideApp) -> Result<Value, String> {
    if app.services.print.is_none() {
        if !app.host.files().browser_saves() {
            return if app.print_pdf(json!({})) { Ok(json!({"dialog": true, "viewer": true})) } else { Err(NO_PRINT_DIALOG.into()) };
        }
        return Err(NO_PRINT_DIALOG.into());
    }
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let bytes =
        deckcraft_engine::cmd::file::pdf_bytes(&d.doc, &json!({})).map_err(|e| format!("the presentation could not be made into a PDF: {e}"))?;
    if let Some(print) = &app.services.print {
        print(&bytes).map_err(|e| format!("the print dialog could not be opened: {e}"))?;
    }
    Ok(json!({"dialog": true}))
}

/// The presentation's PDF, as File › Export › PDF makes it, handed to Nora for an e-mail draft (craft-nora's
/// `pdf_result`): made by the engine, nothing downloaded on the way.
fn export_pdf(app: &mut SlideApp) -> Result<Value, String> {
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let name = format!("{}.pdf", d.title());
    let bytes =
        deckcraft_engine::cmd::file::pdf_bytes(&d.doc, &json!({})).map_err(|e| format!("the presentation could not be made into a PDF: {e}"))?;
    craft_nora::protocol::pdf_result(&name, &bytes)
}

/// The presentation in its own format (the page's file's: `.pptx`, `.potx`, `.ppsx`; a PowerPoint presentation for any
/// other), as it is now with what was not saved yet, handed to Nora for an e-mail draft (craft-nora's `file_result`).
/// Nothing is saved.
fn export_file(app: &mut SlideApp) -> Result<Value, String> {
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let named = name_of(d);
    let format = deckcraft_engine::cmd::file::format_for_path(&named);
    let (name, format) = if matches!(format, "pptx" | "potx" | "ppsx") { (named, format) } else { (format!("{}.pptx", d.title()), "pptx") };
    let bytes =
        deckcraft_engine::cmd::file::save_bytes(&d.doc, format).map_err(|e| format!("the presentation could not be written as {name}: {e}"))?;
    craft_nora::protocol::file_result(&name, &bytes)
}

/// Runs one of DeckCraft's commands for Nora, through [`SlideApp::run`] as its MCP tools do, and counts the undo step it
/// left. The engine pushes one for each command that changed the presentation, and that step holds the presentation from
/// before the command: counting this way stays right when the undo history is full and drops its oldest step.
fn run_command(app: &mut SlideApp, id: &str, params: Value, steps: &mut usize) -> Result<Value, String> {
    let before = app.session.active().map(|d| (d.uid, Arc::clone(&d.doc)));
    let result = app.run(id, params);
    let stepped = before.is_some_and(|(uid, doc)| {
        app.session
            .active()
            .is_some_and(|d| d.uid == uid && !Arc::ptr_eq(&d.doc, &doc) && d.history.undo.last().is_some_and(|step| Arc::ptr_eq(&step.doc, &doc)))
    });
    if stepped {
        *steps += 1;
    }
    result
}

/// One command of Nora's, unless it would reach a file of the computer.
fn execute(app: &mut SlideApp, command: &str, params: &Value, steps: &mut usize) -> Result<Value, String> {
    if let Some(key) = file_key(params) {
        return Err(format!("`{command}` is refused: `{key}` would reach a file of the computer"));
    }
    run_command(app, command, params.clone(), steps)
}

/// The first parameter name, at any depth, that would reach a file.
fn file_key(params: &Value) -> Option<String> {
    match params {
        Value::Object(map) => map
            .iter()
            .find_map(|(key, value)| if FILE_KEYS.contains(&key.to_ascii_lowercase().as_str()) { Some(key.clone()) } else { file_key(value) }),
        Value::Array(list) => list.iter().find_map(file_key),
        _ => None,
    }
}

/// Several commands in order. The first that fails ends the batch with an error, and the caller takes back the ones
/// that ran.
fn batch(app: &mut SlideApp, commands: &[CommandCall], steps: &mut usize) -> Result<Value, String> {
    let mut results = Vec::new();
    for call in commands {
        match execute(app, &call.command, &call.params, steps) {
            Ok(value) => results.push(json!({"command": call.command, "ok": true, "result": value})),
            Err(error) => return Err(format!("`{}` failed: {error}", call.command)),
        }
    }
    Ok(Value::Array(results))
}

/// What Nora learns when she reads the presentation: its name, its slide count, which slide is current, every slide's
/// title and text in order (cut at a length that fits her), the slides' word count, and the selection.
fn observe(app: &mut SlideApp) -> Result<Value, String> {
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let count = d.doc.slides.len();
    let current = if count == 0 { 0 } else { d.selection.slide + 1 };
    let (text, words) = outline(&d.doc, d.selection.slide);
    let shown: String = text.chars().take(MAX_OBSERVED_CHARS).collect();
    let truncated = shown.len() < text.len();
    let name = name_of(d);
    let selection = selection_of(app);
    Ok(json!({
        "name": name,
        "slides": count,
        "pages": count,
        "currentSlide": current,
        "words": words,
        "text": shown,
        "textTruncated": truncated,
        "selection": selection,
    }))
}

/// The presentation as text, slide by slide, a blank line between two: `Slide 2 (current): <its title>`, then the rest
/// of its text shape by shape (a table row by row, its cells between ` | `), then `Notes: <its notes>`. Hidden slides
/// are marked; hidden shapes show nothing. Also the word count of the slides' own text (titles and shapes, not notes).
fn outline(doc: &Presentation, current: usize) -> (String, usize) {
    let mut slides = Vec::with_capacity(doc.slides.len());
    let mut words = 0;
    for (index, slide) in doc.slides.iter().enumerate() {
        let marks: Vec<&str> =
            [(index == current, "current"), (slide.hidden, "hidden")].into_iter().filter(|(on, _)| *on).map(|(_, mark)| mark).collect();
        let marks = if marks.is_empty() { String::new() } else { format!(" ({})", marks.join(", ")) };
        let title_at = slide.shapes.iter().position(|s| !s.hidden && s.ph_type().is_some_and(PhType::is_title));
        let title =
            title_at.and_then(|at| slide.shapes.get(at)).and_then(|s| s.text.as_ref()).map(|t| plain(t).replace('\n', " ")).unwrap_or_default();
        let title = title.trim();
        words += title.split_whitespace().count();
        let mut lines = vec![if title.is_empty() { format!("Slide {}{marks}:", index + 1) } else { format!("Slide {}{marks}: {title}", index + 1) }];
        let mut texts = Vec::new();
        for (at, shape) in slide.shapes.iter().enumerate() {
            if Some(at) != title_at {
                texts_of(shape, &mut texts, 0);
            }
        }
        words += texts.iter().map(|text| text.split_whitespace().count()).sum::<usize>();
        lines.extend(texts);
        let notes = plain(&slide.notes);
        if !notes.trim().is_empty() {
            lines.push(format!("Notes: {}", notes.trim()));
        }
        slides.push(lines.join("\n"));
    }
    (slides.join("\n\n"), words)
}

/// A text body as plain text: a line per paragraph, and a line break inside one as a new line too.
fn plain(body: &TextBody) -> String {
    body.text().replace('\u{b}', "\n")
}

/// The text a shape shows, in reading order: its own; a table's row by row; a group's shape by shape. A hidden shape
/// shows none.
fn texts_of(shape: &Shape, out: &mut Vec<String>, depth: usize) {
    if shape.hidden || depth > MAX_DEPTH {
        return;
    }
    match &shape.kind {
        ShapeKind::Table(table) => {
            for row in &table.rows {
                let cells: Vec<String> = row.cells.iter().map(|cell| plain(&cell.text).replace('\n', " ")).collect();
                if cells.iter().any(|cell| !cell.trim().is_empty()) {
                    out.push(cells.join(" | "));
                }
            }
        }
        ShapeKind::Group { children, .. } => {
            for child in children {
                texts_of(child, out, depth + 1);
            }
        }
        _ => {
            if let Some(text) = shape.text.as_ref().map(plain).filter(|text| !text.trim().is_empty()) {
                out.push(text);
            }
        }
    }
}

/// The presentation's name as the person knows it: its file's (the one it was saved to, or the one the hosting page
/// sent it under), else its title.
fn name_of(d: &DocState) -> String {
    let file = |name: &str| std::path::Path::new(name).file_name().map(|n| n.to_string_lossy().to_string());
    d.path.as_deref().and_then(file).unwrap_or_else(|| d.title())
}

/// The selected text: the range being edited, else the text of the selected shapes, which typing and formatting act on.
/// Empty when nothing is selected, or for a bare caret.
fn selected_text(d: &DocState) -> String {
    if let Some(t) = &d.selection.text {
        let (a, b) = t.ordered();
        return match deckcraft_engine::cmd::text::body_of(d, t) {
            Some(body) if t.is_range() => deckcraft_model::edit::text_range(body, a, b).replace('\u{b}', "\n"),
            _ => String::new(),
        };
    }
    let mut texts = Vec::new();
    for shape in d.selected_shapes() {
        texts_of(shape, &mut texts, 0);
    }
    texts.join("\n")
}

/// The selection as Nora reads it: the current slide, the selected shapes, the text being edited and where, the
/// selected text, and its formatting (`format.state`).
fn selection_of(app: &mut SlideApp) -> Value {
    let Some(d) = app.session.active() else { return Value::Null };
    let slide = if d.doc.slides.is_empty() { 0 } else { d.selection.slide + 1 };
    let text: String = selected_text(d).chars().take(MAX_OBSERVED_CHARS).collect();
    let shapes = d.selection.shapes.clone();
    let editing = d.selection.text.as_ref().map(|t| {
        let mut at = json!({"anchor": [t.anchor.0, t.anchor.1], "caret": [t.caret.0, t.caret.1]});
        if let Some(map) = at.as_object_mut() {
            if t.notes {
                map.insert("notes".into(), json!(true));
            } else {
                map.insert("shape".into(), json!(t.shape));
            }
            if let Some((row, col)) = t.cell {
                map.insert("cell".into(), json!([row, col]));
            }
        }
        at
    });
    let anything = editing.is_some() || !shapes.is_empty();
    let format = if anything { app.run("format.state", json!({})).ok() } else { None };
    json!({"slide": slide, "shapes": shapes, "text": text, "editing": editing, "format": format})
}

/// Where a text was found: in a shape (a table's cell), or in the slide's notes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Place {
    Shape { id: ShapeId, cell: Option<(usize, usize)> },
    Notes,
}

/// A text found on the slide: where, and from where to where (paragraph, character).
#[derive(Debug, PartialEq)]
struct Found {
    place: Place,
    from: (usize, usize),
    to: (usize, usize),
}

/// The text bodies of the current slide in reading order (or of the master or layout being edited): its shapes, a
/// table cell by cell, a group shape by shape, hidden ones left out; then the slide's notes.
fn text_places(d: &DocState) -> Vec<(Place, &TextBody)> {
    fn walk<'a>(shape: &'a Shape, out: &mut Vec<(Place, &'a TextBody)>, depth: usize) {
        if shape.hidden || depth > MAX_DEPTH {
            return;
        }
        match &shape.kind {
            ShapeKind::Table(table) => {
                for (r, row) in table.rows.iter().enumerate() {
                    for (c, cell) in row.cells.iter().enumerate() {
                        out.push((Place::Shape { id: shape.id, cell: Some((r, c)) }, &cell.text));
                    }
                }
            }
            ShapeKind::Group { children, .. } => {
                for child in children {
                    walk(child, out, depth + 1);
                }
            }
            ShapeKind::Shape | ShapeKind::Connector { .. } => {
                if let Some(body) = &shape.text {
                    out.push((Place::Shape { id: shape.id, cell: None }, body));
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for shape in d.shapes() {
        walk(shape, &mut out, 0);
    }
    if d.selection.target == Target::Slides
        && let Some(slide) = d.current_slide()
    {
        out.push((Place::Notes, &slide.notes));
    }
    out
}

/// The `occurrence`-th time `needle` appears on the current slide, within a paragraph, as written (WordCraft's
/// `select.text` finds it the same way). `Err` holds how many times it appears.
fn find_text(d: &DocState, needle: &str, occurrence: u32) -> Result<Found, usize> {
    let wanted = usize::try_from(occurrence).unwrap_or(usize::MAX).max(1);
    let mut seen = 0;
    for (place, body) in text_places(d) {
        for (p, paragraph) in body.paragraphs.iter().enumerate() {
            let text = paragraph.text();
            for (at, _) in text.match_indices(needle) {
                seen += 1;
                if seen == wanted {
                    let from = text.get(..at).map_or(0, |before| before.chars().count());
                    return Ok(Found { place, from: (p, from), to: (p, from + needle.chars().count()) });
                }
            }
        }
    }
    Err(seen)
}

/// Selects the `occurrence`-th time `needle` appears on the current slide (`text.edit`, then `text.select`).
fn select_text(app: &mut SlideApp, needle: &str, occurrence: u32) -> Result<Value, String> {
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    if d.doc.slides.is_empty() && d.selection.target == Target::Slides {
        return Err("the presentation has no slides".into());
    }
    let slide = d.selection.slide + 1;
    let found = find_text(d, needle, occurrence).map_err(|seen| match seen {
        0 => format!("`{needle}` is not on slide {slide}"),
        _ => format!("`{needle}` is on slide {slide} {seen} time(s), not {occurrence}"),
    })?;
    let (anchor, caret) = (json!([found.from.0, found.from.1]), json!([found.to.0, found.to.1]));
    let (edit, place) = match found.place {
        Place::Shape { id, cell: None } => (json!({"id": id, "at": anchor}), json!({"shape": id})),
        Place::Shape { id, cell: Some((row, col)) } => {
            (json!({"id": id, "at": anchor, "cell": [row, col]}), json!({"shape": id, "cell": [row, col]}))
        }
        Place::Notes => (json!({"notes": true}), json!({"notes": true})),
    };
    app.run("text.edit", edit)?;
    app.run("text.select", json!({"anchor": anchor, "caret": caret}))?;
    Ok(merged(json!({"slide": slide, "anchor": anchor, "caret": caret, "text": needle}), place))
}

/// `value` with the members of `more` added (both objects).
fn merged(mut value: Value, more: Value) -> Value {
    if let (Some(map), Value::Object(more)) = (value.as_object_mut(), more) {
        map.extend(more);
    }
    value
}

/// Where Nora's text goes.
#[derive(Clone, Copy, Debug, PartialEq)]
enum TypeInto {
    /// The text being edited, at its caret.
    Caret,
    /// The one selected shape that holds text: its text is replaced.
    Shape(ShapeId),
    /// A new text box on the current slide.
    NewBox,
}

/// Types Nora's text: into the text being edited (replacing its selection), else into the one selected shape that
/// holds text (replacing its text, as typing on a selected shape does), else into the slide's empty body placeholder,
/// else into a new text box on the current slide, below its title where the most room is free ([`new_box_rect`]).
/// With `paragraphs` each line is a paragraph; without, the lines are lines of one paragraph. Her words are typed as
/// she wrote them: AutoCorrect and smart quotes, which change the user's typing, are off while she types.
fn type_text(app: &mut SlideApp, text: &str, paragraphs: bool, steps: &mut usize) -> Result<Value, String> {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = if paragraphs { text } else { text.replace('\n', "\u{b}") };
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let into = if d.selection.text.is_some() {
        TypeInto::Caret
    } else {
        match d.selected_shapes().as_slice() {
            [shape] if matches!(shape.kind, ShapeKind::Shape | ShapeKind::Connector { .. }) => TypeInto::Shape(shape.id),
            _ => empty_body(d).map_or(TypeInto::NewBox, TypeInto::Shape),
        }
    };
    if into == TypeInto::NewBox {
        if d.doc.slides.is_empty() && d.selection.target == Target::Slides {
            return Err("the presentation has no slide to type on".into());
        }
        if text.is_empty() {
            return Err("there is no text to type, and no text box is selected".into());
        }
    }
    let rect = new_box_rect(d);
    let prefs = (app.session.prefs.autocorrect, app.session.prefs.smart_quotes);
    app.session.prefs.autocorrect = false;
    app.session.prefs.smart_quotes = false;
    let result = type_into(app, &text, into, rect, steps);
    (app.session.prefs.autocorrect, app.session.prefs.smart_quotes) = prefs;
    result
}

fn type_into(app: &mut SlideApp, text: &str, into: TypeInto, rect: Value, steps: &mut usize) -> Result<Value, String> {
    match into {
        TypeInto::Caret => {}
        TypeInto::Shape(id) => {
            run_command(app, "text.edit", json!({"id": id}), steps)?;
            run_command(app, "text.selectAll", json!({}), steps)?;
        }
        // An empty new text box is left with the caret in it.
        TypeInto::NewBox => {
            run_command(app, "insert.textBox", json!({"rect": rect}), steps)?;
        }
    }
    let typed = run_command(app, "text.insert", json!({"text": text}), steps)?;
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let place = match &d.selection.text {
        Some(t) if t.notes => json!({"notes": true}),
        Some(t) => json!({"shape": t.shape}),
        None => json!({}),
    };
    Ok(merged(json!({"slide": d.selection.slide + 1, "caret": typed.get("caret"), "newTextBox": into == TypeInto::NewBox}), place))
}

/// The current slide's empty body or content placeholder, where text belongs when nothing is selected. Only one that
/// holds text: a content placeholder that holds a picture, a chart or a table (`obj`, no text body, as a PowerPoint file
/// brings one) can't be typed in.
fn empty_body(d: &DocState) -> Option<ShapeId> {
    if d.selection.target != Target::Slides {
        return None;
    }
    let empty = |s: &&Shape| matches!(s.kind, ShapeKind::Shape) && s.text.as_ref().is_none_or(TextBody::is_empty);
    d.shapes().iter().filter(|s| !s.hidden && matches!(s.ph_type(), Some(PhType::Body | PhType::Obj))).find(empty).map(|s| s.id)
}

/// Where a new text box for Nora goes, four fifths of the slide's width: below the title, at the top of the tallest
/// strip of the slide that no shape covers; where no strip has room (or the slide is empty), across the middle. It
/// grows to fit the text.
fn new_box_rect(d: &DocState) -> Value {
    let size = d.doc.slide_size;
    let w = size.width * 0.8;
    let y = free_band(d).map_or((size.height - NEW_BOX_HEIGHT) / 2.0, |top| top + BAND_GAP);
    json!([(size.width - w) / 2.0, y, w, NEW_BOX_HEIGHT])
}

/// The top of the tallest horizontal strip, below every title, that nothing on the slide covers, when it has room for
/// a new box. `None` on an empty slide.
fn free_band(d: &DocState) -> Option<f64> {
    let height = d.doc.slide_size.height;
    let mut boxes = occupied(d);
    if boxes.is_empty() {
        return None;
    }
    let floor = boxes.iter().filter(|b| b.2).map(|b| b.1).fold(0.0, f64::max);
    boxes.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best: Option<(f64, f64)> = None;
    let mut cursor = floor;
    let mut consider = |top: f64, bottom: f64| {
        if bottom - top > best.map_or(0.0, |(_, room)| room) {
            best = Some((top, bottom - top));
        }
    };
    for (top, bottom, _) in boxes {
        if top > cursor {
            consider(cursor, top.min(height));
        }
        cursor = cursor.max(bottom);
    }
    consider(cursor, height);
    best.filter(|(_, room)| *room >= BAND_GAP + NEW_BOX_HEIGHT).map(|(top, _)| top)
}

/// The vertical extent of everything drawn on the current slide, and whether it is a title: its shapes, and the graphics
/// its layout and master draw on it (a band along the bottom, a logo), as the renderer shows them.
fn occupied(d: &DocState) -> Vec<(f64, f64, bool)> {
    let mut boxes: Vec<(f64, f64, bool)> = d
        .shapes()
        .iter()
        .filter(|s| !s.hidden)
        .map(|s| {
            let (top, bottom) = vertical_extent(deckcraft_engine::cmd::xfrm_of(&d.doc, &d.selection, s));
            (top, bottom, s.ph_type().is_some_and(PhType::is_title))
        })
        .collect();
    if d.selection.target == Target::Slides
        && let Some(slide) = d.current_slide()
        && let Some((master, layout)) = d.doc.layout(slide.layout)
    {
        let (show_layout, show_master) = deckcraft_model::resolve::show_master_shapes(slide, Some(layout));
        let drawn = master.shapes.iter().filter(|_| show_master).chain(layout.shapes.iter().filter(|_| show_layout));
        boxes.extend(drawn.filter(|s| s.ph.is_none() && !s.hidden).filter_map(|s| s.xfrm).map(|x| {
            let (top, bottom) = vertical_extent(x);
            (top, bottom, false)
        }));
    }
    boxes
}

/// The top and bottom of a box, turned by its rotation.
fn vertical_extent(x: deckcraft_model::Xfrm) -> (f64, f64) {
    let angle = x.rot.to_radians();
    let half = ((x.w * angle.sin()).abs() + (x.h * angle.cos()).abs()) / 2.0;
    let middle = x.y + x.h / 2.0;
    (middle - half, middle + half)
}

/// A slide as a picture, to look at the result (`file.render`, a base64 PNG). The page number is the slide number.
fn render_slide(app: &mut SlideApp, page: u32, scale: f64) -> Result<Value, String> {
    let count = app.session.active().ok_or(NO_PRESENTATION)?.doc.slides.len();
    let index = usize::try_from(page)
        .ok()
        .and_then(|page| page.checked_sub(1))
        .filter(|index| *index < count)
        .ok_or_else(|| format!("there is no slide {page}: the presentation has {count}"))?;
    let mut picture = app.run("file.render", json!({"slide": index, "scale": scale.clamp(0.1, 4.0)}))?;
    if let Some(map) = picture.as_object_mut() {
        map.insert("slide".into(), json!(page));
        map.insert("slides".into(), json!(count));
        map.insert("pages".into(), json!(count));
    }
    Ok(picture)
}

/// How a Save of Nora's went: done, or waiting for the hosting page's answer (or a picker's).
enum Saved {
    Now(Value),
    Later { uid: u64, handed: Arc<Presentation> },
}

/// Saves the presentation with the app's own Save (`file.save`): to its file, or, for one without a file of its own,
/// through the app's Save As (the hosting page, a dialog, or a download in a browser without a host). The user said
/// yes first.
fn save(app: &mut SlideApp) -> Result<Saved, String> {
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let (uid, handed, name) = (d.uid, Arc::clone(&d.doc), name_of(d));
    let said = app.status.clone();
    app.run("file.save", json!({})).map_err(|why| format!("{name} was not saved: {why}"))?;
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    let name = name_of(d);
    if !d.is_dirty() {
        return Ok(Saved::Now(json!({"saved": true, "name": name})));
    }
    if app.document_save_pending(uid) {
        return Ok(Saved::Later { uid, handed });
    }
    if app.host.files().browser_saves() && !app.host.files().saves_to_page() {
        return Ok(Saved::Now(json!({"saved": false, "downloaded": true, "name": name})));
    }
    let why = app.status.as_ref().filter(|now| said.as_ref() != Some(*now)).map(|(message, _)| format!(": {message}")).unwrap_or_default();
    Err(format!("{name} was not saved{why}"))
}

/// Takes back the last change Nora made, whole. Not when the presentation changed since: as many undo steps would then
/// take back the user's own work.
fn undo(app: &mut SlideApp) -> Result<Value, String> {
    let Some(change) = app.nora.changes.pop() else {
        return Err(t("Nora has nothing left to undo.").to_string());
    };
    if change.steps == 0 {
        return Ok(json!({"undone": 0}));
    }
    let d = app.session.active().ok_or(NO_PRESENTATION)?;
    if d.uid != change.uid || !Arc::ptr_eq(&d.doc, &change.after) {
        return Err(t("You changed the presentation after Nora did: use the editor's Undo instead.").to_string());
    }
    for _ in 0..change.steps {
        app.run("edit.undo", json!({}))?;
    }
    Ok(json!({"undone": change.steps}))
}

/// Hands one call to the host. Without a connection the call fails at once, as an unavailable server.
fn send(app: &mut SlideApp, request: HttpRequest) -> Vec<Output> {
    match &app.services.nora_http {
        Some(http) => {
            http(request);
            Vec::new()
        }
        None => app.nora.session.handle(Input::Http(HttpResponse { id: request.id, status: 503, body: String::new() })),
    }
}

/// Where the user is: the editor, the presentation's name and slide count, and the selected text.
fn context_of(app: &SlideApp) -> PageContext {
    let Some(d) = app.session.active() else { return PageContext::editor(AppKind::Deck, DocumentInfo::named("")) };
    let selected = selected_text(d);
    let selection = (!selected.trim().is_empty()).then(|| Selection { text: selected.chars().take(MAX_SELECTION_CHARS).collect() });
    let id = named_file(app, d.uid).map(str::to_string);
    PageContext::editor(AppKind::Deck, DocumentInfo { name: name_of(d), id, pages: u32::try_from(d.doc.slides.len()).ok(), selection })
}

/// The words of the pane in the person's language. The panel draws its own head (her sphere and her name), so the title is
/// her name: a name, the same in every language.
fn labels() -> NoraLabels {
    NoraLabels {
        title: "Nora".to_string(),
        new_conversation: t("New conversation").to_string(),
        undo: t("Undo").to_string(),
        undo_hint: t("Undo the last change Nora made to the presentation").to_string(),
        placeholder: t("Ask Nora…").to_string(),
        send: t("Send").to_string(),
        stop: t("Stop").to_string(),
        working: t("Nora is working…").to_string(),
        stopped: t("Stopped.").to_string(),
        empty: t("Ask Nora to write, rewrite, translate or format your presentation.").to_string(),
        confirm_heading: t("Nora wants to:").to_string(),
        allow: t("Allow").to_string(),
        refuse: t("Refuse").to_string(),
        open: t("Open").to_string(),
        describe,
    }
}

/// The close button, the greeting and the ready requests of an empty page, in the person's language.
/// The last request, to file the open file with a customer or a project, is offered only when the page named that file
/// (`filed`): Nora files what is in the Drive, and without its name the request can only fail.
fn pane_words(filed: bool) -> PaneWords {
    let mut suggestions = vec![
        t("Summarise this presentation").to_string(),
        t("Suggest a title for each slide").to_string(),
        t("Improve the wording of the slides").to_string(),
    ];
    if filed {
        suggestions.push(t("File it with a customer or a project").to_string());
    }
    PaneWords {
        // Close and Cancel are words of the interface, translated there.
        close: t("Close").to_string(),
        undo_change: t("Undo this change").to_string(),
        greeting: t("How can I help?").to_string(),
        suggestions,
    }
}

/// What the line under the conversation says of what Nora is doing, in the person's language.
fn activity_words() -> ActivityWords {
    ActivityWords {
        thinking: t("Nora is thinking…").to_string(),
        reading: t("Nora is reading the presentation…").to_string(),
        writing: t("Nora is editing the presentation…").to_string(),
        handing: t("Nora is finishing up…").to_string(),
        // The symbol of the second, the same in each of the pane's languages.
        seconds: "s".to_string(),
    }
}

/// The microphone's words, in the person's language.
fn voice_words() -> VoiceWords {
    VoiceWords {
        dictate: t("Dictate").to_string(),
        stop: t("Stop and keep what you said").to_string(),
        cancel: t("Cancel").to_string(),
        transcribing: t("Writing down what you said…").to_string(),
        nothing_heard: t("I did not hear anything. Try again, a little closer to the microphone.").to_string(),
        denied: t("The microphone is blocked. Allow it for this page, then try again.").to_string(),
        no_microphone: t("No microphone found on this computer.").to_string(),
        failed: t("The dictation did not work. Try again, or type your request.").to_string(),
    }
}

/// What the pane says under a request lost to a tab in the background, and its button, in the pane's language.
fn resume_words() -> ResumeWords {
    ResumeWords { said: t("This tab was in the background: Nora could not act in the presentation.").to_string(), resume: t("Resume").to_string() }
}

/// What the pane says of a reply of Nora's whose turn could not act in the presentation in time, in the pane's language:
/// in place of a reply when nothing was done (it may say it was), under it when part was (craft-libs 620d408).
fn correction_words() -> CorrectionWords {
    CorrectionWords {
        nothing_done: t("Nothing was done in the presentation: Nora could not act in it in time. Ask again if you still need it.").to_string(),
        partly_done: t("Not all of this was done: part of it could not run in the presentation in time.").to_string(),
    }
}

/// A failure of the connection to Nora in the person's language (the panel shows the editor's own sentences, an action
/// it refused, as they come). The server's own words, when it gave some, are shown as they are: the server writes them
/// for the person.
fn error_words(failure: &NoraError) -> String {
    match failure {
        NoraError::Timeout => t("Nora did not answer in time.").to_string(),
        NoraError::Unreachable(_) => t("Nora could not be reached. Check the connection and try again.").to_string(),
        NoraError::Http(401 | 403) => t("Your session has expired. Sign in again.").to_string(),
        NoraError::Http(status) => fmt(t("The server could not answer (error {status}). Try again in a moment."), &[("status", &status.to_string())]),
        NoraError::Server { message, .. } => message.clone(),
        NoraError::Malformed(_) => t("Nora's answer could not be read.").to_string(),
    }
}

/// One sentence for an action waiting for the user's yes, in the person's language.
fn describe(kind: &DocActionKind) -> String {
    match kind {
        DocActionKind::Observe => t("Read the presentation").to_string(),
        DocActionKind::Execute { command, .. } => fmt(t("Run {command}"), &[("command", command)]),
        DocActionKind::Batch { commands } => match commands.as_slice() {
            [only] => fmt(t("Run {command}"), &[("command", &only.command)]),
            _ => fmt(t("Run {count} commands"), &[("count", &commands.len().to_string())]),
        },
        DocActionKind::SelectText { text, .. } => fmt(t("Select \"{text}\""), &[("text", &shorten(text))]),
        DocActionKind::TypeText { text, .. } => fmt(t("Type \"{text}\""), &[("text", &shorten(text))]),
        DocActionKind::RenderPage { page, .. } => fmt(t("Look at slide {slide}"), &[("slide", &page.to_string())]),
        DocActionKind::Save => t("Save the presentation").to_string(),
        DocActionKind::Undo => t("Undo the last change").to_string(),
        DocActionKind::Print | DocActionKind::ExportPdf | DocActionKind::ExportFile => kind.summary(),
    }
}

/// The start of a text, for a sentence that quotes it.
fn shorten(text: &str) -> String {
    let mut short: String = text.chars().take(40).collect();
    if text.chars().count() > 40 {
        short.push('…');
    }
    short
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use std::sync::Mutex;

    use deckcraft_engine::Session;
    use egui::accesskit::Role;
    use egui_kittest::kittest::Queryable;

    use super::*;
    use crate::i18n::{Lang, tr};
    use crate::{NoraInbox, Services, UiState};

    type Outbox = Arc<Mutex<Vec<HttpRequest>>>;
    type Harness = egui_kittest::Harness<'static, SlideApp>;

    fn app(services: Services) -> SlideApp {
        let mut app = crate::test_harness::bare(Session::with_new(), services);
        // The speaker notes under the slide are a text box too: hidden, so that the pane's is the only one.
        app.ui.notes = false;
        app
    }

    /// A host that records the calls and lets the test answer them.
    fn connected() -> (Services, Outbox, NoraInbox) {
        let outbox: Outbox = Arc::default();
        let inbox: NoraInbox = Arc::default();
        let sent = outbox.clone();
        let services = Services {
            nora_http: Some(Box::new(move |request| sent.lock().unwrap_or_else(|e| e.into_inner()).push(request))),
            nora_inbox: Some(inbox.clone()),
            ..Services::default()
        };
        (services, outbox, inbox)
    }

    fn harness(app: SlideApp) -> Harness {
        let mut h = crate::test_harness::shown(app, egui::vec2(1440.0, 900.0));
        // The app keeps asking for frames, so frames are stepped rather than run to rest.
        h.run_steps(4);
        h
    }

    /// The interface's language `code` is said in.
    fn lang(code: &str) -> Lang {
        Lang::from_code(code).unwrap_or_else(|| panic!("{code} has no catalog"))
    }

    /// What `words` says with the interface in the language `code`.
    fn said<T>(code: &str, words: impl FnOnce() -> T) -> T {
        let before = crate::i18n::current();
        crate::i18n::set_current(lang(code));
        let said = words();
        crate::i18n::set_current(before);
        said
    }

    fn answer(inbox: &NoraInbox, request: &HttpRequest, message: Value) {
        let body = json!({ "message": message }).to_string();
        inbox.lock().unwrap_or_else(|e| e.into_inner()).push(HttpResponse { id: request.id, status: 200, body });
    }

    fn take(outbox: &Outbox) -> Vec<HttpRequest> {
        std::mem::take(&mut *outbox.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Sends `message` from the pane, gives the conversation an id, and returns the reads that follow.
    fn start(h: &mut Harness, outbox: &Outbox, inbox: &NoraInbox, message: &str) -> Vec<HttpRequest> {
        h.state_mut().nora.panel.set_draft(message);
        h.run_steps(2);
        h.get_by_label("Send").click();
        h.run_steps(4);
        let first = take(outbox);
        answer(inbox, &first[0], json!({"thread_id": "t1"}));
        h.run_steps(6);
        take(outbox)
    }

    /// The presentation the tests work on: slide 1 "Welcome" over "Hello big world", slide 2 "Plan" with two points;
    /// slide 1 current, nothing selected.
    fn deck() -> SlideApp {
        let mut a = app(Services::default());
        let (title, subtitle) = (shape_id(&a, 0, 0), shape_id(&a, 0, 1));
        a.run("text.set", json!({"id": title, "text": "Welcome"})).unwrap();
        a.run("text.set", json!({"id": subtitle, "text": "Hello big world"})).unwrap();
        a.run("slide.new", json!({"title": "Plan", "body": "First point\nSecond point"})).unwrap();
        a.run("slide.go", json!({"index": 0})).unwrap();
        deselect(&mut a);
        a
    }

    fn deselect(a: &mut SlideApp) {
        a.run("text.exit", json!({})).unwrap();
        a.run("edit.deselect", json!({})).unwrap();
    }

    fn shape_id(a: &SlideApp, slide: usize, at: usize) -> u32 {
        a.session.active().unwrap().doc.slides[slide].shapes[at].id.0
    }

    fn shape_text(a: &SlideApp, slide: usize, at: usize) -> String {
        a.session.active().unwrap().doc.slides[slide].shapes[at].text.as_ref().map(TextBody::text).unwrap_or_default()
    }

    fn slides(a: &SlideApp) -> usize {
        a.session.active().unwrap().doc.slides.len()
    }

    /// The text body being edited (the shape Nora just typed in).
    fn edited(a: &SlideApp) -> TextBody {
        let d = a.session.active().unwrap();
        let t = d.selection.text.clone().expect("a text is being edited");
        d.shape(t.shape).and_then(|s| s.text.clone()).unwrap_or_default()
    }

    fn run(a: &mut SlideApp, kind: DocActionKind) -> Result<Value, String> {
        run_document(a, &kind)
    }

    fn type_text(text: &str, paragraphs: bool) -> DocActionKind {
        DocActionKind::TypeText { text: text.into(), paragraphs }
    }

    fn select(text: &str, occurrence: u32) -> DocActionKind {
        DocActionKind::SelectText { text: text.into(), occurrence }
    }

    fn execute(command: &str, params: Value) -> DocActionKind {
        DocActionKind::Execute { command: command.into(), params }
    }

    fn call(command: &str, params: Value) -> CommandCall {
        CommandCall { command: command.into(), params }
    }

    /// Nora's print opens the print dialog on the presentation's PDF, through the host's `print`; a host without one is
    /// told so, and nothing is printed.
    #[test]
    fn nora_s_print_opens_the_print_dialog_on_the_presentation_s_pdf() {
        let printed: Arc<Mutex<Vec<usize>>> = Arc::default();
        let seen = printed.clone();
        let mut a = deck();
        a.services.print = Some(Box::new(move |bytes: &[u8]| {
            assert!(bytes.starts_with(b"%PDF-"));
            seen.lock().unwrap_or_else(|e| e.into_inner()).push(bytes.len());
            Ok(())
        }));
        assert_eq!(run(&mut a, DocActionKind::Print).unwrap()["dialog"], true);
        assert_eq!(printed.lock().unwrap_or_else(|e| e.into_inner()).len(), 1);
        // In a browser whose page has no dialog to open (the desktop hands the PDF to its viewer).
        let mut bare = crate::test_harness::HostPage::default().app(Session::with_new());
        assert!(run(&mut bare, DocActionKind::Print).unwrap_err().contains("not available"));
    }

    /// For an e-mail draft Nora is handed the presentation's PDF and the presentation in its format, as they are now:
    /// nothing is saved.
    #[test]
    fn nora_is_handed_the_presentation_s_pdf_and_file_without_a_save() {
        let mut a = deck();
        let pdf = run(&mut a, DocActionKind::ExportPdf).unwrap();
        assert!(pdf["name"].as_str().is_some_and(|n| n.ends_with(".pdf")), "{pdf}");
        assert!(pdf["data"].as_str().is_some_and(|d| d.starts_with("JVBERi0")), "a PDF, in base64");
        let file = run(&mut a, DocActionKind::ExportFile).unwrap();
        assert!(file["name"].as_str().is_some_and(|n| n.ends_with(".pptx")), "{file}");
        assert!(file["data"].as_str().is_some_and(|d| d.starts_with("UEsDB")), "a PowerPoint package (a zip), in base64");
        assert!(a.session.active().is_some_and(|d| d.is_dirty()), "nothing was saved");
    }

    /// The Nora pane is a UI command: off by default, toggled without a value, kept between runs.
    #[test]
    fn nora_is_a_ui_command_kept_between_runs() {
        let mut a = app(Services::default());
        assert!(!a.ui.nora_pane, "off by default");
        assert_eq!(a.run("ui.nora", json!({})).unwrap(), json!({"nora": true}), "without a value it toggles");
        assert_eq!(a.run("ui.nora", json!({})).unwrap(), json!({"nora": false}));
        assert_eq!(a.run("ui.nora", json!({"on": true})).unwrap(), json!({"nora": true}));
        assert_eq!(a.run("ui.nora", json!({"value": false})).unwrap(), json!({"nora": false}), "WordCraft's name for it works too");
        a.run("ui.nora", json!({"on": true})).unwrap();
        for junk in [json!({"on": "yes"}), json!({"on": 1}), json!({"on": null}), json!({"value": [true]})] {
            assert!(a.run("ui.nora", junk).is_err());
        }
        assert!(a.ui.nora_pane, "a rejected value keeps the setting");
        let saved = serde_json::to_string(&a.ui).unwrap();
        assert!(saved.contains(r#""noraPane":true"#), "{saved}");
        assert!(serde_json::from_str::<UiState>(&saved).unwrap().nora_pane);
        // Settings saved before the pane existed leave it off.
        assert!(!serde_json::from_str::<UiState>(r#"{"tab":"Insert"}"#).unwrap().nora_pane);
        // Listed with the other UI commands (the command palette, agents' `engine.commands`).
        let listed = crate::control::all_commands(&a);
        assert!(listed.as_array().unwrap().iter().any(|c| c["id"] == "ui.nora" && c["label"] == "Nora"));
    }

    /// Nora's button in the title bar closes the pane and opens it again, on the same conversation; it is there only where
    /// Nora is offered. Outside a browser nothing is remembered: the pane opens as before.
    #[test]
    fn nora_s_button_in_the_title_bar_closes_and_opens_the_pane() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        assert_eq!(open_as_remembered(&mut a).unwrap(), json!({"nora": true}));
        let mut h = harness(a);
        start(&mut h, &outbox, &inbox, "Bonjour");
        assert_eq!(h.state().nora.session.thread_id(), Some("t1"));
        let button = h.get_by_label("Ask Nora").rect();
        assert!(button.max.y < 60.0, "in the title bar (the test window keeps a margin of its own): {button:?}");
        assert!(button.width() > craft_nora_ui::launcher::PILL_HEIGHT * 2.0, "with its words in a wide window: {button:?}");
        // The icons take some 200 points at the right of the window (less the test window's own margin).
        assert!(button.max.x < 1440.0 - 180.0, "left of the icons at the right: {button:?}");
        h.get_by_label("Ask Nora").click();
        h.run_steps(4);
        assert!(!h.state().ui.nora_pane, "closed");
        h.get_by_label("Ask Nora").click();
        h.run_steps(4);
        assert!(h.state().ui.nora_pane, "open again");
        assert_eq!(h.state().nora.session.thread_id(), Some("t1"), "on the same conversation");
        // In a narrow window, her sphere alone, still left of the icons.
        let (services, _, _) = connected();
        let mut narrow = crate::test_harness::shown(app(services), egui::vec2(640.0, 600.0));
        narrow.run_steps(4);
        let button = narrow.get_by_label("Ask Nora").rect();
        assert_eq!(button.width(), craft_nora_ui::launcher::PILL_HEIGHT, "her sphere alone: {button:?}");
        // Where Nora isn't offered: no button.
        let h = harness(app(Services::default()));
        assert!(h.query_by_label("Ask Nora").is_none());
        // In the pane's languages.
        assert_eq!(tr(lang("fr"), "Ask Nora"), "Demander à Nora");
        assert_eq!(tr(lang("de"), "Nora, the Neoffice assistant"), "Nora, die Neoffice-Assistentin");
    }

    /// Preferences › Assistant is the `ui.nora` setting, in the person's language.
    #[test]
    fn the_preferences_switch_shows_and_hides_the_pane() {
        let mut h = harness(app(Services::default()));
        h.state_mut().run("app.preferences", json!({})).unwrap();
        h.run_steps(4);
        assert!(h.query_all_by_label("Assistant").next().is_some(), "the section is there");
        h.get_by_label("Show the Nora assistant pane (experimental)").click();
        h.run_steps(4);
        assert!(h.state().ui.nora_pane, "the checkbox turns it on");
        h.get_by_label("Show the Nora assistant pane (experimental)").click();
        h.run_steps(4);
        assert!(!h.state().ui.nora_pane, "and off again");

        let mut a = app(Services::default());
        a.ui.language = "fr".into();
        let mut h = harness(a);
        h.state_mut().run("app.preferences", json!({})).unwrap();
        h.run_steps(4);
        assert!(h.query_by_label("Afficher le volet de l'assistant Nora (expérimental)").is_some());
    }

    /// Nothing is drawn while the pane is off, and without a connection the pane says why it can't be used instead of
    /// offering a text box.
    #[test]
    fn without_a_connection_the_pane_says_nora_isnt_available() {
        let mut h = harness(app(Services::default()));
        assert!(h.query_by_label("Nora isn't available in this version yet").is_none(), "off by default");
        h.state_mut().run("ui.nora", json!({"on": true})).unwrap();
        h.run_steps(4);
        assert!(h.query_all_by_label("Nora").next().is_some(), "the pane's title");
        assert!(h.query_by_label("Nora isn't available in this version yet").is_some());
        assert!(h.query_by_role(Role::MultilineTextInput).is_none(), "no text box to lose a message in");
        // The panel's own close button runs this very command (see `the_panel_draws_its_own_head_and_its_close_button_closes_the_pane`).
        h.state_mut().run("ui.nora", json!({"on": false})).unwrap();
        h.run_steps(4);
        assert!(h.query_by_label("Nora isn't available in this version yet").is_none(), "closed, it draws nothing");
    }

    /// The words of the pane follow the person's language.
    #[test]
    fn the_pane_speaks_the_persons_language() {
        for (code, offline, new_conversation) in [
            ("fr", "Nora n'est pas encore disponible dans cette version", "Nouvelle conversation"),
            ("de", "Nora ist in dieser Version noch nicht verfügbar", "Neues Gespräch"),
            ("it", "Nora non è ancora disponibile in questa versione", "Nuova conversazione"),
        ] {
            let mut a = app(Services::default());
            a.ui.language = code.into();
            a.run("ui.nora", json!({"on": true})).unwrap();
            let h = harness(a);
            assert!(h.query_by_label(offline).is_some(), "{code}");
            assert!(h.query_by_label(new_conversation).is_some(), "{code}");
            assert!(h.query_by_label("New conversation").is_none(), "{code}");
        }
        let mut a = app(Services::default());
        a.ui.language = "fr".into();
        a.run("ui.nora", json!({"on": true})).unwrap();
        let h = harness(a);
        assert!(h.query_by_label("Demandez à Nora d'écrire, de réécrire, de traduire ou de mettre en forme votre présentation.").is_some());
    }

    /// The panel draws its own head (her sphere and her name, a new conversation, a close button), and its close button
    /// does what the title row's cross did: closes the pane. The side panel's frame has no fill, no margin and no title
    /// row of its own.
    #[test]
    fn the_panel_draws_its_own_head_and_its_close_button_closes_the_pane() {
        for (code, name, close, new_conversation) in [
            ("en", "Nora", "Close", "New conversation"),
            ("fr", "Nora", "Fermer", "Nouvelle conversation"),
            ("de", "Nora", tr(lang("de"), "Close"), "Neues Gespräch"),
        ] {
            let (services, _, _) = connected();
            let mut a = app(services);
            a.ui.language = code.into();
            a.run("ui.nora", json!({"on": true})).unwrap();
            let mut h = harness(a);
            assert_eq!(h.query_all_by_label(name).count(), 1, "{code}: her name at the head of the panel, once");
            assert!(h.query_by_label(new_conversation).is_some(), "{code}");
            assert!(h.state().nora.panel.closable, "the panel carries the close button");
            h.get_by_label(close).click();
            h.run_steps(4);
            assert!(!h.state().ui.nora_pane, "{code}: closed by the panel's button");
            assert!(h.query_by_label(new_conversation).is_none(), "{code}: nothing of the pane is drawn any more");
            assert!(!h.state_mut().nora.panel.take_close_request(), "{code}: the request was taken");
        }
    }

    /// The tester's gesture, by each way the pane closes: a dictation started by the pane's microphone, then the pane closed by
    /// its close button, by Nora's button in the title bar, or by the page (`ui.nora`): the microphone is let go at once, and the
    /// pane opened again shows no recording running, its microphone on offer again.
    #[test]
    fn closing_the_pane_lets_the_microphone_go_whatever_closes_it() {
        type Way = fn(&mut Harness);
        let ways: [(&str, Way); 3] = [
            ("its close button", |h| h.get_by_label("Close").click()),
            ("Nora's button", |h| h.get_by_label("Ask Nora").click()),
            ("the page", |h| {
                h.state_mut().run("ui.nora", json!({"on": false})).unwrap();
            }),
        ];
        for (way, close) in ways {
            let (services, _outbox, _inbox) = connected();
            let mut a = app(services);
            a.services.nora_dictation = true;
            a.run("ui.nora", json!({"on": true})).unwrap();
            a.nora.panel.pretend_microphone();
            let mut h = harness(a);
            h.get_by_label("Dictate").click();
            h.run_steps(4);
            assert!(h.state().nora.panel.dictation_under_way(), "{way}: the microphone is asked for");
            assert!(h.query_by_label("Dictate").is_none(), "{way}: the pane shows the recording");
            close(&mut h);
            h.run_steps(4);
            assert!(!h.state().ui.nora_pane, "{way}: closed");
            assert!(!h.state().nora.panel.dictation_under_way(), "{way}: the microphone is let go");
            h.get_by_label("Ask Nora").click();
            h.run_steps(6);
            assert!(h.state().ui.nora_pane, "{way}: open again");
            assert!(!h.state().nora.panel.dictation_under_way(), "{way}: no recording runs");
            assert!(h.query_by_label("Dictate").is_some(), "{way}: the pane's microphone is on offer again");
        }
    }

    /// The pane closed while what the person said is on its way to be written down (its close button, then Nora's button in the
    /// title bar): the dictation is given up, and the words that come in afterwards are written nowhere, the pane open again.
    #[test]
    fn closing_the_pane_gives_the_dictation_up() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.services.nora_dictation = true;
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        let sent = h.state_mut().nora.session.handle(Input::Transcribe { audio_base64: "AAAA".into(), mime: "audio/webm".into() });
        let Some(Output::Http(dictation)) = sent.first() else { panic!("the recording goes to the server: {sent:?}") };
        assert!(h.state().nora.session.dictating());
        h.get_by_label("Close").click();
        h.run_steps(4);
        assert!(!h.state().ui.nora_pane, "closed");
        assert!(!h.state().nora.session.dictating(), "no words are awaited any more");
        take(&outbox);
        answer(&inbox, dictation, json!({"success": true, "text": "nobody may read this"}));
        h.get_by_label("Ask Nora").click();
        h.run_steps(6);
        assert!(h.state().ui.nora_pane, "open again");
        assert_eq!(h.state().nora.panel.draft(), "", "the words of the dictation given up are not in the box");
    }

    /// The pane closed by the page during a slide show, while the pane's microphone is open and what was said before is on its
    /// way to be written down: the slides cover the window and the pane is not drawn, yet the microphone is let go and the
    /// dictation given up at once, not when the show ends.
    #[test]
    fn closing_the_pane_during_a_slide_show_gives_the_dictation_up_at_once() {
        let (services, _outbox, _inbox) = connected();
        let mut a = app(services);
        a.services.nora_dictation = true;
        a.run("ui.nora", json!({"on": true})).unwrap();
        a.nora.panel.pretend_microphone();
        let mut h = harness(a);
        let sent = h.state_mut().nora.session.handle(Input::Transcribe { audio_base64: "AAAA".into(), mime: "audio/webm".into() });
        assert!(matches!(sent.first(), Some(Output::Http(_))), "the recording goes to the server: {sent:?}");
        h.get_by_label("Dictate").click();
        h.run_steps(4);
        assert!(h.state().nora.panel.dictation_under_way(), "the microphone is asked for");
        h.state_mut().run("show.fromStart", json!({})).unwrap();
        h.run_steps(2);
        assert!(h.state().show.is_some(), "the slide show covers the window");
        h.state_mut().run("ui.nora", json!({"on": false})).unwrap();
        h.run_steps(2);
        assert!(h.state().show.is_some(), "still presenting");
        assert!(!h.state().nora.panel.dictation_under_way(), "the microphone is let go");
        assert!(!h.state().nora.session.dictating(), "no words are awaited any more");
    }

    /// An empty page greets, and offers three requests that are ready: one click sends it as if it had been typed.
    #[test]
    fn an_empty_page_greets_and_offers_three_ready_requests() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        assert!(h.query_by_label("How can I help?").is_some());
        for request in ["Summarise this presentation", "Suggest a title for each slide", "Improve the wording of the slides"] {
            assert!(h.query_by_label(request).is_some(), "{request}");
        }
        h.get_by_label("Suggest a title for each slide").click();
        h.run_steps(4);
        let calls = take(&outbox);
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0].body["message"], "Suggest a title for each slide");
        answer(&inbox, &calls[0], json!({"thread_id": "t1"}));
        h.run_steps(4);
        assert!(h.query_by_label("How can I help?").is_none(), "the greeting leaves once she is asked");

        // The same page in French.
        let mut a = app(Services::default());
        a.ui.language = "fr".into();
        a.run("ui.nora", json!({"on": true})).unwrap();
        let h = harness(a);
        for word in [
            "Comment puis-je vous aider ?",
            "Résumer cette présentation",
            "Proposer un titre pour chaque diapositive",
            "Améliorer la formulation des diapositives",
        ] {
            assert!(h.query_by_label(word).is_some(), "{word}");
        }
    }

    /// While she works the pane says what she is doing, in words (and no longer "Nora is working…"), and the change she
    /// made can be taken back by a button under it, which exists only once she changed something.
    #[test]
    fn what_nora_is_doing_is_said_in_words_and_undo_exists_once_she_changed_something() {
        for (code, thinking) in [("en", "Nora is thinking…"), ("fr", "Nora réfléchit…")] {
            let (services, outbox, inbox) = connected();
            let mut a = app(services);
            a.run("ui.nora", json!({"on": true})).unwrap();
            let mut h = harness(a);
            let polls = start(&mut h, &outbox, &inbox, "Write a greeting");
            h.state_mut().ui.language = code.into();
            h.run_steps(2);
            assert!(h.query_by_label(thinking).is_some(), "{code}: she is thinking");
            assert!(h.query_by_label("Nora is working…").is_none(), "{code}");
            assert!(h.query_by_label(tr(lang(code), "Undo this change")).is_none(), "{code}: nothing to take back yet");
            // She types: the line follows what she does.
            let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
            let messages = polls.iter().find(|r| r.path.ends_with("get_messages")).expect("the replies are read");
            answer(&inbox, messages, json!({"messages": []}));
            answer(&inbox, actions, json!({"actions": [{"action": "doc_type_text", "text": "Bonjour tout le monde", "callback_id": "c1"}]}));
            h.run_steps(2);
            // The turn ends with her reply: the change can be taken back.
            for _ in 0..40 {
                for read in take(&outbox) {
                    if read.path.ends_with("get_messages") {
                        answer(&inbox, &read, json!({"messages": [{"role": "assistant", "text": "Done.", "ts": 4102444800.0}]}));
                    } else if read.path.ends_with("get_browser_actions") {
                        answer(&inbox, &read, json!({"actions": []}));
                    }
                }
                h.run_steps(2);
                if h.query_by_label(tr(lang(code), "Undo this change")).is_some() {
                    break;
                }
            }
            assert!(h.query_by_label(tr(lang(code), "Undo this change")).is_some(), "{code}: the button under the change");
        }
    }

    /// The microphone is offered only where the host says it carries a dictation to the server (`Services::nora_dictation`),
    /// and never in a native build, which cannot record; the session is told the interface's language to transcribe in.
    #[test]
    fn the_microphone_is_offered_only_where_the_host_says_so_and_dictation_is_in_the_interface_language() {
        for host_says in [false, true] {
            let (mut services, outbox, _) = connected();
            services.nora_dictation = host_says;
            let mut a = app(services);
            a.run("ui.nora", json!({"on": true})).unwrap();
            let mut h = harness(a);
            assert_eq!(h.state().nora.panel.dictation, host_says, "the panel is told what the host said");
            assert!(!h.state().nora.panel.can_dictate(), "no microphone to open outside a browser");
            assert!(h.query_by_label("Dictate").is_none());
            // A recording goes to the server in the language of the interface (two letters).
            for code in ["en", "fr", "de", "it", "es"] {
                h.state_mut().ui.language = code.into();
                h.run_steps(2);
                let sent = h.state_mut().nora.session.handle(Input::Transcribe { audio_base64: "AAAA".into(), mime: "audio/webm".into() });
                let ctx = h.ctx.clone();
                perform(h.state_mut(), sent, &ctx);
                let calls = take(&outbox);
                let call = calls.iter().find(|r| r.path.ends_with("stt.transcribe")).expect("the recording is sent to be written down");
                assert_eq!(call.body["language"], code, "{code}");
            }
        }
        // The default build asks for nothing.
        assert!(!Services::default().nora_dictation);
    }

    /// With the window hidden (behind another, or the tab in the background) the browser draws no frame and eframe runs
    /// `logic` only: Nora's answers are still read, her actions played and their results sent, from `SlideApp::logic`.
    /// A window that is drawn is left to its frames, as is a pane that is off or a build without a connection.
    #[test]
    fn nora_goes_on_while_the_window_is_hidden() {
        let hidden = || {
            let mut raw = egui::RawInput::default();
            raw.viewports.insert(
                egui::ViewportId::ROOT,
                egui::ViewportInfo { minimized: Some(true), occluded: Some(true), native_pixels_per_point: Some(1.0), ..Default::default() },
            );
            raw
        };
        let waiting = |inbox: &NoraInbox| inbox.lock().unwrap_or_else(|e| e.into_inner()).len();
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let ctx = egui::Context::default();
        let sent = a.nora.session.handle(Input::Send("Write a greeting".into()));
        perform(&mut a, sent, &ctx);
        let first = take(&outbox);
        assert_eq!(first.len(), 1, "{first:?}");
        assert!(a.nora.session.is_busy());
        answer(&inbox, &first[0], json!({"thread_id": "t1"}));

        // Not hidden: the frames do it, `logic` leaves the answer where it is.
        let _ = ctx.run_logic(&egui::RawInput::default(), |ctx| a.logic(ctx));
        assert_eq!(waiting(&inbox), 1, "a window that is drawn is pumped by its frames");
        assert!(take(&outbox).is_empty());
        // Pane off: the conversation is the person's to close, nothing runs behind their back.
        a.run("ui.nora", json!({"on": false})).unwrap();
        let _ = ctx.run_logic(&hidden(), |ctx| a.logic(ctx));
        assert_eq!(waiting(&inbox), 1, "a closed pane is not pumped");
        a.run("ui.nora", json!({"on": true})).unwrap();

        // Hidden: the answer is read, and at the next pass (the tick comes before the answers, as in a frame) she is asked
        // for her replies and her actions.
        let _ = ctx.run_logic(&hidden(), |ctx| a.logic(ctx));
        assert_eq!(waiting(&inbox), 0, "the answer was read");
        let _ = ctx.run_logic(&hidden(), |ctx| a.logic(ctx));
        let polls = take(&outbox);
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("her actions are read while hidden");
        let messages = polls.iter().find(|r| r.path.ends_with("get_messages")).expect("her replies are read while hidden");
        // An action that arrives meanwhile is played in the presentation, and its result goes back to her.
        answer(&inbox, messages, json!({"messages": []}));
        answer(&inbox, actions, json!({"actions": [{"action": "doc_type_text", "text": "Bonjour tout le monde", "callback_id": "c1"}]}));
        let _ = ctx.run_logic(&hidden(), |ctx| a.logic(ctx));
        let typed =
            a.session.active().unwrap().doc.slides[0].shapes.iter().any(|s| s.text.as_ref().is_some_and(|t| t.text() == "Bonjour tout le monde"));
        assert!(typed, "her action was played while the window was hidden");
        let told = take(&outbox);
        let observation = told.iter().find(|r| r.path.ends_with("receive_observation")).expect("she gets the result");
        assert_eq!(observation.body["callback_id"], "c1");
        assert_eq!(observation.body["observation"]["ok"], true);

        // Without a connection there is nothing to pump.
        let mut offline = app(Services::default());
        offline.run("ui.nora", json!({"on": true})).unwrap();
        pump_hidden(&mut offline, &ctx);
    }

    /// The pane's word lists (what she is doing, the greeting and ready requests, the microphone) say in English what
    /// craft-nora-ui says, with the presentation for the document, and are translated in every language: French as agreed.
    #[test]
    fn the_word_lists_are_translated_in_every_language() {
        let default_voice = craft_nora_ui::VoiceWords::default();
        assert_eq!(format!("{:?}", said("en", voice_words)), format!("{default_voice:?}"), "English is the panel's own");
        let default_activity = ActivityWords::default();
        let activity = said("en", activity_words);
        assert_eq!(
            (&activity.thinking, &activity.handing, &activity.seconds),
            (&default_activity.thinking, &default_activity.handing, &default_activity.seconds)
        );
        assert_eq!(activity.reading, "Nora is reading the presentation…");
        assert_eq!(activity.writing, "Nora is editing the presentation…");
        let pane = said("en", || pane_words(true));
        assert_eq!((pane.close.as_str(), pane.undo_change.as_str(), pane.greeting.as_str()), ("Close", "Undo this change", "How can I help?"));
        assert_eq!(pane.suggestions.len(), 4, "with a file the page named");
        assert_eq!(said("en", || pane_words(false)).suggestions.len(), 3, "nothing to file without one");

        let words = |code: &str| -> Vec<String> {
            let (pane, activity, voice) = (said(code, || pane_words(true)), said(code, activity_words), said(code, voice_words));
            let mut all = vec![pane.close, pane.undo_change, pane.greeting];
            all.extend(pane.suggestions);
            all.extend([activity.thinking, activity.reading, activity.writing, activity.handing]);
            all.extend([
                voice.dictate,
                voice.stop,
                voice.cancel,
                voice.transcribing,
                voice.nothing_heard,
                voice.denied,
                voice.no_microphone,
                voice.failed,
            ]);
            all
        };
        let english = words("en");
        for code in ["fr", "de", "it", "es"] {
            let translated = words(code);
            assert_eq!(translated.len(), english.len());
            for (said, original) in translated.iter().zip(&english) {
                assert!(!said.is_empty() && said != original, "{code}: {original:?} is not translated ({said:?})");
                assert_eq!(said.ends_with('…'), original.ends_with('…'), "{code}: the ellipsis of {original:?}");
            }
            assert_eq!(said(code, activity_words).seconds, "s", "{code}: the second's symbol");
        }
        let french = words("fr");
        assert_eq!(
            french,
            [
                "Fermer",
                "Annuler cette modification",
                "Comment puis-je vous aider ?",
                "Résumer cette présentation",
                "Proposer un titre pour chaque diapositive",
                "Améliorer la formulation des diapositives",
                "Classer chez un client ou sur un projet",
                "Nora réfléchit…",
                "Nora lit la présentation…",
                "Nora modifie la présentation…",
                "Nora termine…",
                "Dicter",
                "Arrêter et garder ce que vous avez dit",
                "Annuler",
                "Nora écrit ce que vous avez dit…",
                "Je n'ai rien entendu. Réessayez, un peu plus près du micro.",
                "Le micro est bloqué. Autorisez-le pour cette page, puis réessayez.",
                "Aucun micro n'a été trouvé sur cet ordinateur.",
                "La dictée n'a pas fonctionné. Réessayez ou écrivez votre demande.",
            ]
        );
    }

    /// A message typed in the pane leaves as the first call of the conversation, carrying where the person is; the
    /// host's answers show up in the pane; the presentation is left alone.
    #[test]
    fn a_connected_pane_sends_the_message_with_its_context_and_shows_the_reply() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        let before = Arc::clone(&h.state().session.active().unwrap().doc);
        assert!(h.query_by_label("Nora isn't available in this version yet").is_none());

        h.get_by_role(Role::MultilineTextInput).focus();
        h.run_steps(2);
        h.get_by_role(Role::MultilineTextInput).type_text("Make the title friendlier");
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(4);

        let calls = take(&outbox);
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(calls[0].path.ends_with("nora.api.chat.start_or_resume_thread"), "{}", calls[0].path);
        assert_eq!(calls[0].body["message"], "Make the title friendlier");
        let context: Value = serde_json::from_str(calls[0].body["context"].as_str().unwrap_or_default()).unwrap();
        assert_eq!(context["surface"], "editor");
        assert_eq!(context["app"], "deck");
        assert_eq!(context["document"]["name"], "Presentation1");
        assert_eq!(context["document"]["pages"], 1, "the slide count");
        assert!(h.query_by_label("Make the title friendlier").is_some(), "the person's own message is in the transcript");
        assert!(Arc::ptr_eq(&before, &h.state().session.active().unwrap().doc), "typing in the pane never edits the presentation");

        // The server gives the conversation an id; the pane then reads the replies and the actions.
        answer(&inbox, &calls[0], json!({"thread_id": "t1", "sent_at": 1000.0}));
        h.run_steps(6);
        let polls = take(&outbox);
        let reads = polls.iter().find(|r| r.path.ends_with("get_messages")).expect("the replies are read");
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
        // As the real server stamps them: an older reply is not Nora's answer to this message.
        let replies = json!([
            {"role": "assistant", "text": "An answer from an earlier conversation.", "ts": 900.0},
            {"role": "assistant", "text": "Done, the title is friendlier.", "ts": 1001.0}
        ]);
        answer(&inbox, reads, json!({"messages": replies}));
        answer(&inbox, actions, json!({"actions": []}));
        h.run_steps(4);
        assert!(h.query_by_label("Done, the title is friendlier.").is_some(), "Nora's reply is shown");
        assert!(h.query_by_label("An answer from an earlier conversation.").is_none(), "a reply older than the send is not");
    }

    /// What Nora asks for in the presentation is played, and she gets the result by callback.
    #[test]
    fn a_document_action_runs_and_nora_gets_the_observation() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        let polls = start(&mut h, &outbox, &inbox, "Write a greeting");
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
        answer(&inbox, actions, json!({"actions": [{"action": "doc_type_text", "text": "Bonjour tout le monde", "callback_id": "c1"}]}));
        h.run_steps(4);
        let typed = h.state().session.active().unwrap().doc.slides[0]
            .shapes
            .iter()
            .any(|s| s.text.as_ref().is_some_and(|t| t.text() == "Bonjour tout le monde"));
        assert!(typed, "the text was typed in a new text box on the slide");
        let told = take(&outbox);
        let observation = told.iter().find(|r| r.path.ends_with("receive_observation")).expect("Nora gets an answer");
        assert_eq!(observation.body["callback_id"], "c1");
        assert_eq!(observation.body["observation"]["ok"], true);
        assert_eq!(observation.body["observation"]["result"]["newTextBox"], true);
    }

    /// A tab in the background draws no frame. An action that waited in the page meanwhile is refused at the frame that
    /// comes back, never played late: the pane ticks before it hands over the answers (craft-libs 1f01bcc). Once the turn
    /// is over, the pane says why and Resume sends the request again.
    #[test]
    fn an_action_that_waited_in_a_page_in_the_background_is_refused_and_the_request_can_be_resumed() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        let polls = start(&mut h, &outbox, &inbox, "Write a greeting");
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
        let messages = polls.iter().find(|r| r.path.ends_with("get_messages")).expect("the replies are read");
        answer(&inbox, messages, json!({"messages": []}));
        answer(&inbox, actions, json!({"actions": [{"action": "doc_type_text", "text": "Bonjour tout le monde", "callback_id": "c1"}]}));
        // The page comes back nine minutes later, the answers still waiting in it.
        let now = h.ctx.input(|i| i.time);
        h.input_mut().time = Some(now + 540.0);
        h.step();
        h.input_mut().time = None;
        h.run_steps(2);
        let typed = |h: &Harness| {
            h.state().session.active().unwrap().doc.slides[0].shapes.iter().any(|s| s.text.as_ref().is_some_and(|t| t.text().contains("Bonjour")))
        };
        assert!(!typed(&h), "not played late");
        let told = take(&outbox);
        let observation = told.iter().find(|r| r.path.ends_with("receive_observation") && r.body["callback_id"] == "c1").expect("Nora is told");
        assert_eq!(observation.body["observation"]["ok"], false, "{}", observation.body);
        // Nothing more comes from Nora: the turn ends, and the pane offers to resume it.
        let nothing = |inbox: &NoraInbox, reads: Vec<HttpRequest>| {
            for read in reads {
                if read.path.ends_with("get_messages") {
                    answer(inbox, &read, json!({"messages": []}));
                } else if read.path.ends_with("get_browser_actions") {
                    answer(inbox, &read, json!({"actions": []}));
                }
            }
        };
        nothing(&inbox, told);
        let mut rounds = 0;
        while h.query_by_label("Resume").is_none() {
            rounds += 1;
            assert!(rounds < 200, "the pane offers Resume once the turn is over");
            nothing(&inbox, take(&outbox));
            h.run_steps(2);
        }
        assert!(h.query_by_label("This tab was in the background: Nora could not act in the presentation.").is_some());
        assert!(!typed(&h), "the old action stays refused");
        take(&outbox);
        h.get_by_label("Resume").click();
        h.run_steps(4);
        let sent = take(&outbox);
        assert!(sent.iter().any(|r| r.body["message"] == "Write a greeting"), "the same request, sent again: {sent:?}");
    }

    /// With two editors open, each with its own conversation, the server addresses every action to the conversation and
    /// the Drive file of its turn: one addressed to another document is refused here and never played; one addressed to
    /// this presentation plays (craft-libs 620d408).
    #[test]
    fn an_action_addressed_to_another_document_is_never_played_here() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        let uid = a.session.active().unwrap().uid;
        name_file(&mut a, uid, Some("3fcaa7893c"));
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        let polls = start(&mut h, &outbox, &inbox, "Write a greeting");
        let typed = |h: &Harness, word: &str| {
            h.state().session.active().unwrap().doc.slides[0].shapes.iter().any(|s| s.text.as_ref().is_some_and(|t| t.text().contains(word)))
        };
        let messages = polls.iter().find(|r| r.path.ends_with("get_messages")).expect("the replies are read");
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
        answer(&inbox, messages, json!({"messages": []}));
        let elsewhere = json!({"action": "doc_type_text", "text": "Ailleurs", "callback_id": "c1", "for_thread": "t1", "for_document": "9d0c2b11aa"});
        answer(&inbox, actions, json!({"actions": [elsewhere]}));
        h.run_steps(4);
        assert!(!typed(&h, "Ailleurs"), "never played in this presentation");
        let mut told = take(&outbox);
        let observation = told.iter().find(|r| r.path.ends_with("receive_observation") && r.body["callback_id"] == "c1").expect("Nora is told");
        assert_eq!(observation.body["observation"]["ok"], false, "{}", observation.body);
        // The next read brings an action addressed to this pane: it plays.
        let mut rounds = 0;
        let next = loop {
            if let Some(read) = told.iter().find(|r| r.path.ends_with("get_browser_actions")) {
                break read.clone();
            }
            for read in told.iter().filter(|r| r.path.ends_with("get_messages")) {
                answer(&inbox, read, json!({"messages": []}));
            }
            rounds += 1;
            assert!(rounds < 40, "the actions are read again");
            h.run_steps(2);
            told = take(&outbox);
        };
        for read in told.iter().filter(|r| r.path.ends_with("get_messages")) {
            answer(&inbox, read, json!({"messages": []}));
        }
        let here = json!({"action": "doc_type_text", "text": "Ici", "callback_id": "c2", "for_thread": "t1", "for_document": "3fcaa7893c"});
        answer(&inbox, &next, json!({"actions": [here]}));
        h.run_steps(4);
        assert!(typed(&h, "Ici"), "played in the presentation it was addressed to");
    }

    /// While the File tab covers the window the conversation goes on (it is read on, its clock runs), and Nora's actions
    /// wait for the slides: played, in their order, once the person is back.
    #[test]
    fn while_the_file_tab_is_open_the_conversation_goes_on_and_actions_wait_for_the_slides() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        let polls = start(&mut h, &outbox, &inbox, "Write a greeting");
        h.state_mut().run("app.backstage", json!({"page": "info"})).unwrap();
        h.run_steps(2);
        assert!(h.state().backstage.is_some(), "the File tab is open");
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
        let messages = polls.iter().find(|r| r.path.ends_with("get_messages")).expect("the replies are read");
        answer(&inbox, messages, json!({"messages": []}));
        answer(&inbox, actions, json!({"actions": [{"action": "doc_type_text", "text": "Bonjour tout le monde", "callback_id": "c1"}]}));
        h.run_steps(4);
        let typed = |h: &Harness| {
            h.state().session.active().unwrap().doc.slides[0].shapes.iter().any(|s| s.text.as_ref().is_some_and(|t| t.text().contains("Bonjour")))
        };
        assert!(!typed(&h), "the action waits for the slides");
        let mut read_again = false;
        for _ in 0..40 {
            h.run_steps(2);
            if take(&outbox).iter().any(|r| r.path.ends_with("get_messages")) {
                read_again = true;
                break;
            }
        }
        assert!(read_again, "the conversation is read on while the File tab is open");
        assert!(!typed(&h), "still waiting");
        h.state_mut().close_backstage();
        h.run_steps(4);
        assert!(typed(&h), "played once the slides are back");
    }

    /// A command the policy refuses never reaches the presentation nor the interface, and Nora is told why.
    #[test]
    fn a_refused_command_never_runs() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        let polls = start(&mut h, &outbox, &inbox, "Switch to dark and close your pane");
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
        let asked = json!({"actions": [
            {"action": "doc_execute", "command": "view.dark", "params": {"on": true}, "callback_id": "c2"},
            {"action": "doc_execute", "command": "ui.nora", "params": {"on": false}, "callback_id": "c3"}
        ]});
        answer(&inbox, actions, asked);
        h.run_steps(4);
        let told = take(&outbox);
        for callback in ["c2", "c3"] {
            let observation =
                told.iter().find(|r| r.path.ends_with("receive_observation") && r.body["callback_id"] == callback).expect("Nora gets an answer");
            assert_eq!(observation.body["observation"]["ok"], false, "{callback}");
            assert!(observation.body["observation"]["error"].as_str().unwrap_or_default().contains("refused"), "{callback}");
        }
        assert_eq!(h.state().ui.brightness, crate::state::Brightness::Light, "the person's appearance is theirs");
        assert!(h.state().ui.nora_pane, "and so is the pane");
    }

    #[test]
    fn nora_reads_every_slide_in_order_with_the_current_one_marked() {
        let mut a = deck();
        let seen = run(&mut a, DocActionKind::Observe).unwrap();
        assert_eq!(seen["text"], "Slide 1 (current): Welcome\nHello big world\n\nSlide 2: Plan\nFirst point\nSecond point");
        assert_eq!(seen["slides"], 2);
        assert_eq!(seen["pages"], 2, "the slide count, under the name every editor uses");
        assert_eq!(seen["currentSlide"], 1);
        assert_eq!(seen["words"], 9);
        assert_eq!(seen["textTruncated"], false);
        assert_eq!(seen["name"], "Presentation1");
        assert_eq!(seen["selection"]["slide"], 1);
        assert_eq!(seen["selection"]["text"], "");
        // Another current slide, its notes, and a hidden slide.
        a.run("slide.notes", json!({"index": 1, "text": "Smile"})).unwrap();
        a.run("slide.hide", json!({"index": 1, "hidden": true})).unwrap();
        a.run("slide.go", json!({"index": 1})).unwrap();
        let seen = run(&mut a, DocActionKind::Observe).unwrap();
        assert_eq!(seen["text"], "Slide 1: Welcome\nHello big world\n\nSlide 2 (current, hidden): Plan\nFirst point\nSecond point\nNotes: Smile");
        assert_eq!(seen["currentSlide"], 2);
        assert_eq!(seen["words"], 9, "notes are not slide text");
    }

    #[test]
    fn what_nora_reads_is_cut_at_a_length_that_fits_her() {
        let mut a = deck();
        let subtitle = shape_id(&a, 0, 1);
        a.run("text.set", json!({"id": subtitle, "text": "é".repeat(MAX_OBSERVED_CHARS + 10)})).unwrap();
        let seen = run(&mut a, DocActionKind::Observe).unwrap();
        assert_eq!(seen["text"].as_str().map(|text| text.chars().count()), Some(MAX_OBSERVED_CHARS));
        assert_eq!(seen["textTruncated"], true);
    }

    #[test]
    fn selecting_then_formatting_changes_the_selection_only() {
        let mut a = deck();
        let found = run(&mut a, select("big", 1)).unwrap();
        assert_eq!((found["slide"].clone(), found["anchor"].clone(), found["caret"].clone()), (json!(1), json!([0, 6]), json!([0, 9])));
        assert_eq!(found["shape"], shape_id(&a, 0, 1));
        run(&mut a, execute("format.bold", json!({}))).unwrap();
        assert_eq!(shape_text(&a, 0, 1), "Hello big world", "the words are the same");
        let body = a.session.active().unwrap().doc.slides[0].shapes[1].text.clone().unwrap();
        let bold: String = body.paragraphs[0].runs.iter().filter(|r| r.props.bold == Some(true)).map(|r| r.text.as_str()).collect();
        assert_eq!(bold, "big", "only the selection is bold");
        assert_eq!(run(&mut a, DocActionKind::Observe).unwrap()["selection"]["text"], "big");
    }

    #[test]
    fn select_text_finds_the_nth_occurrence_on_the_current_slide() {
        let mut a = deck();
        let title = shape_id(&a, 0, 0);
        a.run("text.set", json!({"id": title, "text": "one two one"})).unwrap();
        let second = run(&mut a, select("one", 2)).unwrap();
        assert_eq!((second["shape"].clone(), second["anchor"].clone(), second["caret"].clone()), (json!(title), json!([0, 8]), json!([0, 11])));
        let error = run(&mut a, select("Plan", 1)).unwrap_err();
        assert!(error.contains("not on slide 1"), "another slide's text is not this slide's: {error}");
        let error = run(&mut a, select("one", 3)).unwrap_err();
        assert!(error.contains("2 time(s), not 3"), "{error}");
        assert_eq!(
            a.session.active().unwrap().selection.text.as_ref().map(|t| (t.anchor, t.caret)),
            Some(((0, 8), (0, 11))),
            "a failed search keeps the selection"
        );
        // The slide's notes are on the slide too, after its shapes.
        a.run("slide.notes", json!({"index": 0, "text": "remember the one"})).unwrap();
        let note = run(&mut a, select("remember", 1)).unwrap();
        assert_eq!(note["notes"], true);
        assert!(a.session.active().unwrap().selection.text.as_ref().is_some_and(|t| t.notes && t.anchor == (0, 0) && t.caret == (0, 8)));
    }

    #[test]
    fn typing_goes_into_the_text_being_edited_else_the_selected_shape_else_a_new_text_box() {
        let mut a = deck();
        // The text being edited: its selection is replaced.
        run(&mut a, select("big", 1)).unwrap();
        run(&mut a, type_text("small", false)).unwrap();
        assert_eq!(shape_text(&a, 0, 1), "Hello small world");
        // One selected shape: its text is replaced, as typing on it does.
        deselect(&mut a);
        let title = shape_id(&a, 0, 0);
        a.run("edit.select", json!({"ids": [title]})).unwrap();
        let typed = run(&mut a, type_text("Bienvenue", false)).unwrap();
        assert_eq!(shape_text(&a, 0, 0), "Bienvenue");
        assert_eq!((typed["shape"].clone(), typed["newTextBox"].clone(), typed["slide"].clone()), (json!(title), json!(false), json!(1)));
        // Nothing selected: a new text box on the current slide.
        deselect(&mut a);
        deselect(&mut a);
        let shapes = a.session.active().unwrap().doc.slides[0].shapes.len();
        let typed = run(&mut a, type_text("A word from Nora", false)).unwrap();
        assert_eq!(typed["newTextBox"], true);
        let slide = &a.session.active().unwrap().doc.slides[0];
        assert_eq!(slide.shapes.len(), shapes + 1);
        assert_eq!(slide.shapes.last().and_then(|s| s.text.as_ref()).map(TextBody::text).as_deref(), Some("A word from Nora"));
        // A slide-less presentation has nowhere to type: an error, and nothing changes.
        a.run("file.new", json!({"blank": true})).unwrap();
        let error = run(&mut a, type_text("Hi", false)).unwrap_err();
        assert!(error.contains("no slide"), "{error}");
        assert_eq!(slides(&a), 0);
    }

    #[test]
    fn with_paragraphs_each_line_is_a_paragraph_and_without_a_line_of_one() {
        let mut a = deck();
        run(&mut a, type_text("one\ntwo", true)).unwrap();
        assert_eq!(edited(&a).paragraphs.len(), 2);
        deselect(&mut a);
        deselect(&mut a);
        run(&mut a, type_text("three\r\nfour", false)).unwrap();
        let body = edited(&a);
        assert_eq!(body.paragraphs.len(), 1, "one paragraph");
        assert_eq!(plain(&body), "three\nfour", "two lines");
    }

    #[test]
    fn nora_types_her_words_as_she_wrote_them() {
        let mut a = deck();
        assert!(a.session.prefs.autocorrect && a.session.prefs.smart_quotes);
        run(&mut a, type_text("teh (c) ", false)).unwrap();
        assert_eq!(plain(&edited(&a)), "teh (c) ", "no AutoCorrect on Nora's words");
        assert!(a.session.prefs.autocorrect && a.session.prefs.smart_quotes, "the person's settings are back");
        // The person's own typing is corrected as before.
        a.run("text.insert", json!({"text": " teh "})).unwrap();
        assert_eq!(plain(&edited(&a)), "teh (c)  the ");
    }

    #[test]
    fn undo_takes_back_a_whole_batch_and_only_what_nora_did() {
        let mut a = deck();
        let title = shape_id(&a, 0, 0);
        a.run("text.set", json!({"id": title, "text": "Mine"})).unwrap();
        let commands =
            vec![call("slide.new", json!({"title": "Three"})), call("slide.new", json!({"title": "Four"})), call("slide.go", json!({"index": 0}))];
        let results = run(&mut a, DocActionKind::Batch { commands }).unwrap();
        assert_eq!(results.as_array().map(Vec::len), Some(3));
        assert_eq!(slides(&a), 4);
        let undone = run(&mut a, DocActionKind::Undo).unwrap();
        assert_eq!(undone["undone"], 2, "two steps: the two new slides; going to a slide is none");
        assert_eq!(slides(&a), 2, "the whole batch is gone");
        assert_eq!(shape_text(&a, 0, 0), "Mine", "and the person's own change stays");
        assert!(run(&mut a, DocActionKind::Undo).is_err(), "nothing left of Nora's to undo");
    }

    #[test]
    fn undo_leaves_a_presentation_changed_since_alone() {
        let mut a = deck();
        run(&mut a, execute("slide.new", json!({"title": "Three"}))).unwrap();
        // The person changes the presentation after Nora: undoing a step now would take back theirs.
        a.run("slide.new", json!({"title": "Mine"})).unwrap();
        let before = Arc::clone(&a.session.active().unwrap().doc);
        let error = said("fr", || run(&mut a, DocActionKind::Undo)).unwrap_err();
        assert_eq!(error, "Vous avez modifié la présentation après Nora : utilisez plutôt la fonction Annuler de l'éditeur.");
        assert!(Arc::ptr_eq(&a.session.active().unwrap().doc, &before), "nothing is undone");
        assert_eq!(slides(&a), 4);
    }

    #[test]
    fn undo_counts_nora_s_steps_when_the_history_is_full() {
        let mut a = deck();
        a.session.active_mut().unwrap().history.limit = 3;
        for n in 0..5 {
            a.run("slide.new", json!({"title": format!("Mine {n}")})).unwrap();
        }
        assert_eq!(a.session.active().unwrap().history.undo.len(), 3, "full: each new step drops the oldest");
        run(&mut a, execute("slide.new", json!({"title": "Nora's"}))).unwrap();
        let count = slides(&a);
        assert_eq!(run(&mut a, DocActionKind::Undo).unwrap()["undone"], 1);
        assert_eq!(slides(&a), count - 1);
    }

    #[test]
    fn a_failing_batch_leaves_the_presentation_as_it_was() {
        let mut a = deck();
        // A step to redo, so that the redo history is there to keep as well.
        a.run("slide.new", json!({"title": "Undone"})).unwrap();
        a.run("edit.undo", json!({})).unwrap();
        let (doc, undo, redo, slide) = {
            let d = a.session.active().unwrap();
            (Arc::clone(&d.doc), d.history.undo.len(), d.history.redo.len(), d.selection.slide)
        };
        assert_eq!(redo, 1);
        let remembered = a.nora.changes.len();
        let commands = vec![call("slide.new", json!({"title": "Three"})), call("slide.go", json!({"index": 2})), call("no.such.command", json!({}))];
        let error = run(&mut a, DocActionKind::Batch { commands }).unwrap_err();
        assert!(error.contains("no.such.command"), "{error}");
        let d = a.session.active().unwrap();
        assert!(Arc::ptr_eq(&d.doc, &doc), "the presentation from before");
        assert_eq!((d.history.undo.len(), d.history.redo.len(), d.selection.slide), (undo, redo, slide), "its history and its current slide too");
        assert_eq!(a.nora.changes.len(), remembered, "and nothing new to undo");
        a.run("edit.redo", json!({})).unwrap();
        assert_eq!(slides(&a), 3, "the person's redo still works");
    }

    #[test]
    fn no_command_of_nora_reaches_a_file_of_the_computer() {
        let mut a = deck();
        for params in [json!({"path": "/etc/hosts"}), json!({"options": {"FileName": "x"}}), json!({"list": [{"directory": "/"}]})] {
            let error = run(&mut a, execute("insert.picture", params)).unwrap_err();
            assert!(error.contains("refused"), "{error}");
        }
        let batch = vec![call("slide.new", json!({})), call("insert.video", json!({"path": "x.mp4"}))];
        assert!(run(&mut a, DocActionKind::Batch { commands: batch }).is_err());
        assert_eq!(slides(&a), 2, "the batch's first command was taken back");
    }

    #[test]
    fn the_policy_keeps_the_interface_and_the_files_to_the_user() {
        use craft_nora::Decision;
        let policy = policy();
        for allowed in ["format.bold", "slide.new", "text.insert", "text.delete", "view.slideMaster", "show.setup", "document.inspect", "media.info"]
        {
            assert_eq!(policy.check(allowed), Decision::Allow, "{allowed}");
        }
        for denied in [
            "ui.nora",
            "ui.anything",
            "view.dark",
            "view.zoom",
            "view.pane",
            "view.sorter",
            "show.start",
            "show.fromStart",
            "window.next",
            "app.quit",
            "file.save",
            "file.export",
            // The person's own history, clipboard and media playback.
            "edit.undo",
            "edit.redo",
            "edit.copy",
            "edit.cut",
            "edit.paste",
            "edit.pasteText",
            "media.play",
            "media.seek",
            "media.toggle",
            "media.posterFrame",
            "media.pause",
            "media.stop",
            "media.gifPlay",
        ] {
            assert_eq!(policy.check(denied), Decision::Deny, "{denied}");
        }
        for id in crate::app::catalog::UI_COMMANDS.iter().map(|command| command.id) {
            assert_eq!(policy.check(id), Decision::Deny, "{id} is the interface's");
        }
        // No other editing command of the engine is caught by a prefix: only files, windows, the slide show, the person's
        // history and clipboard (Paste Special too: `edit.paste` covers it), and media playback are refused, and the Notes
        // Master view, which the prefix of the interface's `view.notes` (the Notes pane) covers: the Slide and Handout
        // Masters stay Nora's.
        let theirs = [
            "show.fromStart",
            "show.fromCurrent",
            "edit.undo",
            "edit.redo",
            "edit.copy",
            "edit.cut",
            "edit.paste",
            "edit.pasteText",
            "edit.pasteSpecial",
            "view.notesMaster",
            "media.play",
            "media.seek",
            "media.toggle",
            "media.posterFrame",
            "media.pause",
            "media.stop",
            "media.gifPlay",
        ];
        for spec in deckcraft_engine::command_specs() {
            let refused = spec.id.starts_with("file.") || spec.id.starts_with("window.") || theirs.contains(&spec.id);
            assert_eq!(policy.check(spec.id) == Decision::Deny, refused, "{}", spec.id);
        }
    }

    /// Nora can't take back the person's work: a batch that undoes, or a bare undo, is refused before anything runs (the
    /// pane's Undo would otherwise take back the person's previous edit as Nora's).
    #[test]
    fn nora_never_undoes_the_person_s_work() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        a.run("slide.new", json!({"title": "Mine"})).unwrap();
        let mut h = harness(a);
        let before = Arc::clone(&h.state().session.active().unwrap().doc);
        let polls = start(&mut h, &outbox, &inbox, "Tidy up");
        let actions = polls.iter().find(|r| r.path.ends_with("get_browser_actions")).expect("the actions are read");
        let asked = json!({"actions": [
            {"action": "doc_batch", "commands": [{"command": "slide.new", "params": {"title": "Nora's"}}, {"command": "edit.undo"}], "callback_id": "c1"},
            {"action": "doc_execute", "command": "edit.undo", "callback_id": "c2"},
            {"action": "doc_execute", "command": "edit.redo", "callback_id": "c3"}
        ]});
        answer(&inbox, actions, asked);
        h.run_steps(4);
        let told = take(&outbox);
        for callback in ["c1", "c2", "c3"] {
            let observation =
                told.iter().find(|r| r.path.ends_with("receive_observation") && r.body["callback_id"] == callback).expect("Nora gets an answer");
            assert_eq!(observation.body["observation"]["ok"], false, "{callback}");
            assert!(observation.body["observation"]["error"].as_str().unwrap_or_default().contains("refused"), "{callback}");
        }
        assert!(Arc::ptr_eq(&before, &h.state().session.active().unwrap().doc), "nothing ran: the person's slide is still there");
    }

    /// `dir` is a direction (Delete Text, Text Direction, Distribute, a shadow's), not a folder: the engine reads only
    /// `path`.
    #[test]
    fn a_dir_parameter_is_a_direction_not_a_file() {
        let mut a = deck();
        run(&mut a, select("world", 1)).unwrap();
        run(&mut a, execute("text.move", json!({"to": "end"}))).unwrap();
        run(&mut a, execute("text.delete", json!({"dir": "wordBackward"}))).unwrap();
        assert_eq!(shape_text(&a, 0, 1), "Hello big ");
        deselect(&mut a);
        a.run("edit.select", json!({"ids": [shape_id(&a, 0, 1)]})).unwrap();
        run(&mut a, execute("format.direction", json!({"dir": "rotate90"}))).unwrap();
        run(&mut a, execute("shape.effects", json!({"shadow": {"color": "#000000", "blur": 4, "dist": 3, "dir": 45}}))).unwrap();
    }

    /// A drag in one of the window's lists (a slide in the thumbnails or the slide sorter, a whole section, an object's row in
    /// the Selection pane) moves things by their index: Nora's actions wait for it to end, as for a drag on the slide.
    #[test]
    fn nora_waits_while_the_person_drags_in_a_list_of_the_window() {
        let mut a = deck();
        let ctx = egui::Context::default();
        // A pass of the window with the primary button down where `at` says, or up.
        let pass = |a: &mut SlideApp, at: Option<egui::Pos2>, pressed: Option<bool>| -> Vec<Output> {
            let mut raw = egui::RawInput::default();
            raw.events.extend(at.map(egui::Event::PointerMoved));
            if let (Some(pos), Some(pressed)) = (at, pressed) {
                raw.events.push(egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() });
            }
            let mut outputs = Vec::new();
            let mut out = ctx.run_ui(raw, |ui| outputs.extend(incoming(a, ui.ctx())));
            out.textures_delta.clear();
            outputs
        };
        let before = Arc::clone(&a.session.active().unwrap().doc);
        assert!(pass(&mut a, Some(egui::pos2(40.0, 100.0)), Some(true)).is_empty());
        assert!(!a.nora.dragging, "a press is not a drag yet");
        assert!(pass(&mut a, Some(egui::pos2(40.0, 180.0)), None).is_empty());
        perform(&mut a, vec![Output::Document(DocumentCall { id: 1, kind: execute("slide.delete", json!({"index": 0})) })], &ctx);
        assert!(Arc::ptr_eq(&a.session.active().unwrap().doc, &before), "no slide moves under the person's drag");
        assert!(pass(&mut a, Some(egui::pos2(40.0, 190.0)), None).is_empty(), "still dragging");
        let outputs = pass(&mut a, Some(egui::pos2(40.0, 190.0)), Some(false));
        perform(&mut a, outputs, &ctx);
        assert_eq!(slides(&a), 1, "played once the drag ended");
    }

    /// A tool's drag on the slide (drawing a shape here) holds Nora's actions too, until the pointer lets go.
    #[test]
    fn nora_waits_while_a_tool_draws() {
        let ctx = egui::Context::default();
        let press = |a: &mut SlideApp, kind: deckcraft_engine::PointerKind, x: f64, y: f64| {
            let ev = deckcraft_engine::PointerEvent { kind, x, y, mods: Default::default(), tol: 4.0, pressure: None };
            a.session.pointer(ev).unwrap();
        };
        let mut a = deck();
        a.session.set_tool(deckcraft_engine::ToolKind::Shape { preset: "rect".into() });
        press(&mut a, deckcraft_engine::PointerKind::Down, 500.0, 400.0);
        assert!(a.session.tool.dragging(), "the rectangle is being drawn");
        let before = Arc::clone(&a.session.active().unwrap().doc);
        perform(&mut a, vec![Output::Document(DocumentCall { id: 1, kind: execute("slide.delete", json!({"index": 0})) })], &ctx);
        assert!(Arc::ptr_eq(&a.session.active().unwrap().doc, &before), "nothing changes under the gesture");
        assert!(released(&mut a).is_empty(), "still dragging");
        press(&mut a, deckcraft_engine::PointerKind::Up, 600.0, 450.0);
        assert!(!a.session.tool.dragging());
        let outputs = released(&mut a);
        perform(&mut a, outputs, &ctx);
        assert_eq!(slides(&a), 1, "played once the gesture ended");
    }

    /// Actions that arrive in the frame the pointer lets go play after the ones that waited for it, in their order.
    #[test]
    fn actions_arriving_as_the_pointer_lets_go_play_after_those_that_waited() {
        let (services, _outbox, inbox) = connected();
        let mut a = app(services);
        // A conversation whose action queue is being read.
        let sent = a.nora.session.handle(Input::Send("Go".into()));
        let first = sent.iter().find_map(|o| if let Output::Http(r) = o { Some(r.clone()) } else { None }).expect("the message is sent");
        let body = json!({"message": {"thread_id": "t1"}}).to_string();
        a.nora.session.handle(Input::Http(HttpResponse { id: first.id, status: 200, body }));
        let polls = a.nora.session.handle(Input::Tick { now_ms: 10 });
        let actions = polls
            .iter()
            .find_map(|o| if let Output::Http(r) = o { r.path.ends_with("get_browser_actions").then(|| r.clone()) } else { None })
            .expect("the actions are read");
        // An older action waited for the pointer; a newer one arrives in the frame the pointer lets go.
        let first = Waiting::new(&a, DocumentCall { id: 900, kind: execute("slide.new", json!({"title": "First"})) });
        a.nora.waiting.push(first);
        answer(&inbox, &actions, json!({"actions": [{"action": "doc_execute", "command": "slide.new", "params": {"title": "Second"}}]}));
        let outputs = incoming(&mut a, &egui::Context::default());
        perform(&mut a, outputs, &egui::Context::default());
        let titles: Vec<String> = a.session.active().unwrap().doc.slides.iter().map(|s| s.title()).collect();
        assert_eq!(titles, ["", "First", "Second"], "in the order Nora asked");
    }

    /// The box of a text with no place to go: below the title, in the tallest strip of the slide no shape covers.
    #[test]
    fn a_new_text_box_goes_in_the_free_band_below_the_title() {
        let mut a = deck();
        // A band along the bottom, as many title slides have.
        let size = a.session.active().unwrap().doc.slide_size;
        a.run("shape.insert", json!({"preset": "rect", "rect": [0.0, size.height - 60.0, size.width, 60.0]})).unwrap();
        deselect(&mut a);
        deselect(&mut a);
        let boxes = |a: &SlideApp| -> Vec<(f64, f64, bool)> {
            let d = a.session.active().unwrap();
            d.shapes()
                .iter()
                .map(|s| {
                    let x = deckcraft_engine::cmd::xfrm_of(&d.doc, &d.selection, s);
                    (x.y, x.y + x.h, s.ph_type().is_some_and(PhType::is_title))
                })
                .collect()
        };
        let before = boxes(&a);
        let typed = run(&mut a, type_text("A word from Nora", false)).unwrap();
        assert_eq!(typed["newTextBox"], true);
        let after = boxes(&a);
        let (top, bottom, _) = *after.last().unwrap();
        let title_bottom = before.iter().filter(|b| b.2).map(|b| b.1).fold(0.0, f64::max);
        assert!(top >= title_bottom, "never over the title: the box starts at {top}, the title ends at {title_bottom}");
        for (other_top, other_bottom, _) in &before {
            assert!(bottom <= *other_top || top >= *other_bottom, "the box {top}..{bottom} covers a shape at {other_top}..{other_bottom}");
        }
    }

    /// With no selection, Nora's text goes into the slide's empty body placeholder when it has one.
    #[test]
    fn typing_fills_the_slide_s_empty_content_placeholder() {
        let mut a = deck();
        a.run("slide.new", json!({"title": "Agenda"})).unwrap();
        deselect(&mut a);
        let shapes = a.session.active().unwrap().shapes().len();
        let typed = run(&mut a, type_text("One\nTwo", true)).unwrap();
        assert_eq!(typed["newTextBox"], false);
        let d = a.session.active().unwrap();
        assert_eq!(d.shapes().len(), shapes, "no new shape");
        let body =
            d.shapes().iter().find(|s| matches!(s.ph_type(), Some(PhType::Body | PhType::Obj))).and_then(|s| s.text.as_ref()).map(TextBody::text);
        assert_eq!(body.as_deref(), Some("One\nTwo"));
    }

    /// A content placeholder that holds a picture or a table (as a PowerPoint file brings one: `obj`, no text body) is no
    /// place for text: Nora's text goes to the empty body placeholder after them.
    #[test]
    fn typing_skips_content_placeholders_that_hold_a_picture_or_a_table() {
        let mut a = deck();
        a.run("slide.new", json!({"title": "Results"})).unwrap();
        a.session
            .edit(|doc, sel| {
                let placeholder = |idx| Some(deckcraft_model::Placeholder { kind: PhType::Obj, idx, ..Default::default() });
                let picture = Shape {
                    id: ShapeId(doc.alloc_id().expect("an id is free")),
                    ph: placeholder(10),
                    kind: ShapeKind::Picture { fill: Default::default() },
                    xfrm: Some(deckcraft_model::Xfrm::new(60.0, 120.0, 200.0, 120.0)),
                    ..Default::default()
                };
                let table = Shape {
                    id: ShapeId(doc.alloc_id().expect("an id is free")),
                    ph: placeholder(11),
                    kind: ShapeKind::Table(deckcraft_model::Table::new(2, 2, 300.0, 30.0)),
                    xfrm: Some(deckcraft_model::Xfrm::new(300.0, 120.0, 300.0, 60.0)),
                    ..Default::default()
                };
                let shapes = deckcraft_engine::shapes_mut(doc, sel).expect("the slide");
                // After the title, before the slide's empty body placeholder.
                shapes.insert(1, table);
                shapes.insert(1, picture);
                Ok(())
            })
            .unwrap();
        deselect(&mut a);
        let typed = run(&mut a, type_text("Hello", false)).unwrap();
        assert_eq!(typed["newTextBox"], false);
        let d = a.session.active().unwrap();
        let body = d.shapes().iter().find(|s| matches!(s.kind, ShapeKind::Shape) && matches!(s.ph_type(), Some(PhType::Body | PhType::Obj)));
        assert_eq!(body.and_then(|s| s.text.as_ref()).map(TextBody::text).as_deref(), Some("Hello"), "typed into the empty body");
    }

    /// The graphics a slide's layout draws on it (a stripe, a band, a logo) count as covered, as the renderer draws them.
    #[test]
    fn a_new_text_box_avoids_what_the_layout_draws_on_the_slide() {
        let mut a = deck();
        a.run("slide.new", json!({"layout": "titleOnly", "title": "Stripe"})).unwrap();
        let (layout, width) = {
            let d = a.session.active().unwrap();
            let id = d.current_slide().unwrap().layout;
            let master = d.doc.masters.first().unwrap();
            (master.layouts.iter().position(|l| l.id == id).unwrap(), d.doc.slide_size.width)
        };
        // A stripe across the middle of the Title Only layout, drawn on this slide.
        a.run("view.slideMaster", json!({"master": 0, "layout": layout})).unwrap();
        a.run("shape.insert", json!({"preset": "rect", "rect": [0.0, 200.0, width, 60.0]})).unwrap();
        a.run("view.closeMaster", json!({})).unwrap();
        deselect(&mut a);
        deselect(&mut a);
        assert_eq!(a.session.active().unwrap().current_slide().unwrap().title(), "Stripe", "back on the slide");
        run(&mut a, type_text("A word from Nora", false)).unwrap();
        let d = a.session.active().unwrap();
        let x = d.shapes().last().map(|s| deckcraft_engine::cmd::xfrm_of(&d.doc, &d.selection, s)).unwrap();
        assert!(x.y >= 260.0, "below the layout's stripe, in the tallest free strip: {x:?}");
    }

    /// An action that changed nothing says so (`"changed": false`) and leaves nothing to undo, as the conversation then
    /// keeps nothing to undo for it (craft-nora from 9d28340); one that changed the presentation doesn't.
    #[test]
    fn an_action_that_changed_nothing_says_so() {
        let mut a = deck();
        let read = run(&mut a, execute("slide.inspect", json!({"index": 0}))).unwrap();
        assert_eq!(read["changed"], false, "{read}");
        assert!(read["shapes"].is_array(), "the command's own answer is kept");
        let went = run(&mut a, execute("slide.go", json!({"index": 1}))).unwrap();
        assert_eq!((went["index"].clone(), went["changed"].clone()), (json!(1), json!(false)), "the current slide is not the presentation");
        let deselected = run(&mut a, execute("edit.deselect", json!({}))).unwrap();
        assert_eq!(deselected, json!({"changed": false}), "a command that answers nothing answers the mark");
        assert!(a.nora.changes.is_empty(), "nothing to undo");
        let made = run(&mut a, execute("slide.new", json!({"title": "New"}))).unwrap();
        assert!(made.get("changed").is_none(), "{made}");
        let typed = run(&mut a, type_text("Hi", false)).unwrap();
        assert!(typed.get("changed").is_none(), "{typed}");
        assert_eq!(a.nora.changes.len(), 2, "the two changes are Nora's to undo");
        // A batch that only read says so too, its results kept, and leaves nothing to undo.
        let batch = run(&mut a, DocActionKind::Batch { commands: vec![call("slide.inspect", json!({}))] }).unwrap();
        assert_eq!(batch["changed"], false, "{batch}");
        assert_eq!(batch["results"].as_array().map(Vec::len), Some(1), "{batch}");
        assert_eq!(a.nora.changes.len(), 2, "a reading leaves nothing to undo");
        let batch = run(&mut a, DocActionKind::Batch { commands: vec![call("slide.new", json!({}))] }).unwrap();
        assert!(batch.is_array(), "one that changed something answers its list as before: {batch}");
    }

    /// A slide with no free strip keeps the place the new box had: across the middle.
    #[test]
    fn with_no_room_the_new_box_goes_across_the_middle() {
        let mut a = deck();
        let size = a.session.active().unwrap().doc.slide_size;
        a.run("shape.insert", json!({"preset": "rect", "rect": [0.0, 0.0, size.width, size.height]})).unwrap();
        deselect(&mut a);
        deselect(&mut a);
        run(&mut a, type_text("Hi", false)).unwrap();
        let d = a.session.active().unwrap();
        let x = d.shapes().last().map(|s| deckcraft_engine::cmd::xfrm_of(&d.doc, &d.selection, s)).unwrap();
        assert!((x.y - (size.height - 36.0) / 2.0).abs() < 0.5, "{x:?}");
    }

    #[test]
    fn a_slide_can_be_rendered_for_nora_to_look_at() {
        let mut a = deck();
        let seen = run(&mut a, DocActionKind::RenderPage { page: 2, scale: 0.5 }).unwrap();
        assert!(seen["png"].as_str().is_some_and(|png| png.starts_with("iVBOR")), "a base64 PNG");
        assert!(seen["width"].as_u64().is_some_and(|width| width > 0));
        assert_eq!((seen["slide"].clone(), seen["slides"].clone()), (json!(2), json!(2)));
        let error = run(&mut a, DocActionKind::RenderPage { page: 3, scale: 1.0 }).unwrap_err();
        assert!(error.contains("no slide 3"), "{error}");
    }

    #[test]
    fn save_is_the_app_s_and_says_whether_the_presentation_was_saved() {
        // A hosting page: Nora hears what the page says, once it has said it.
        let ctx = egui::Context::default();
        let asks = |a: &mut SlideApp| {
            a.run("slide.new", json!({})).unwrap();
            perform(a, vec![Output::Document(DocumentCall { id: 1, kind: DocActionKind::Save })], &ctx);
            assert_eq!(a.nora.saving.len(), 1, "she waits for the page");
            assert!(settled(a).is_empty());
            assert_eq!(a.nora.saving.len(), 1, "and goes on waiting while it says nothing");
        };
        let page = crate::test_harness::HostPage::default();
        let mut a = page.app(Session::with_new());
        asks(&mut a);
        assert_eq!(page.handed().len(), 1);
        page.saves.answered(&page.handed()[0].0, Ok(()));
        a.logic(&ctx);
        assert!(!a.session.active().unwrap().is_dirty());
        settled(&mut a);
        assert!(a.nora.saving.is_empty(), "she has her answer");
        // A page that refuses: the presentation stays unsaved, and the status bar says why.
        let page = crate::test_harness::HostPage::default();
        let mut a = page.app(Session::with_new());
        asks(&mut a);
        page.saves.answered(&page.handed()[0].0, Err("the Drive is full".into()));
        a.logic(&ctx);
        assert!(a.session.active().unwrap().is_dirty());
        assert!(a.status.as_ref().is_some_and(|(said, _)| said.contains("the Drive is full")), "{:?}", a.status);
        settled(&mut a);
        assert!(a.nora.saving.is_empty());
        // Nowhere to save it (no file, no page, no dialog): not saved either.
        let mut a = app(Services::default());
        a.run("slide.new", json!({})).unwrap();
        assert!(run(&mut a, DocActionKind::Save).unwrap_err().contains("was not saved"));
    }

    #[test]
    fn nora_waits_while_the_pointer_changes_the_presentation() {
        let mut a = deck();
        let before = Arc::clone(&a.session.active().unwrap().doc);
        let drag = deckcraft_engine::Interaction { label: "Move".into(), doc: Arc::clone(&before), selection: Default::default(), vertex_kind: None };
        a.session.active_mut().unwrap().interaction = Some(drag);
        let ctx = egui::Context::default();
        let action = DocumentCall { id: 1, kind: execute("slide.new", json!({})) };
        perform(&mut a, vec![Output::Document(action)], &ctx);
        assert!(Arc::ptr_eq(&a.session.active().unwrap().doc, &before), "nothing changes under the person's pointer");
        assert!(released(&mut a).is_empty(), "still dragging");
        a.session.active_mut().unwrap().interaction = None;
        let outputs = released(&mut a);
        assert_eq!(outputs.len(), 1);
        perform(&mut a, outputs, &ctx);
        assert_eq!(slides(&a), 3, "played once the pointer let go");
        assert!(a.nora.waiting.is_empty());
    }

    /// An action that waited more than a minute for the person to come back to the slides, or for a presentation that is
    /// no longer the active one, is not played; a read goes on while the File tab is open.
    #[test]
    fn a_stale_waiting_action_is_not_played_and_a_read_does_not_wait_for_the_slides() {
        let mut a = deck();
        let ctx = egui::Context::default();
        let uid = a.session.active().map(|d| d.uid);
        let old = Waiting { call: DocumentCall { id: 1, kind: execute("slide.new", json!({})) }, since_ms: monotonic_ms() - 120_000.0, uid };
        let elsewhere =
            Waiting { call: DocumentCall { id: 2, kind: execute("slide.new", json!({})) }, since_ms: monotonic_ms(), uid: Some(u64::MAX) };
        a.nora.waiting.extend([old, elsewhere]);
        let outputs = released(&mut a);
        assert!(outputs.iter().all(|o| !matches!(o, Output::Document(_))), "neither is played");
        perform(&mut a, outputs, &ctx);
        assert_eq!(slides(&a), 2);
        assert!(a.nora.waiting.is_empty());

        a.run("app.backstage", json!({"page": "info"})).unwrap();
        assert!(a.backstage.is_some());
        perform(&mut a, vec![Output::Document(DocumentCall { id: 3, kind: DocActionKind::Observe })], &ctx);
        assert!(a.nora.waiting.is_empty(), "a read goes on under the File tab");
        perform(&mut a, vec![Output::Document(DocumentCall { id: 4, kind: execute("slide.new", json!({})) })], &ctx);
        assert_eq!((a.nora.waiting.len(), slides(&a)), (1, 2), "a change waits for the slides");
        a.close_backstage();
        let outputs = released(&mut a);
        perform(&mut a, outputs, &ctx);
        assert_eq!((a.nora.waiting.len(), slides(&a)), (0, 3), "and plays once they are back");
    }

    /// The sentences of the pane are words of the person's language, not the core's English.
    #[test]
    fn actions_are_described_in_the_pane_s_words() {
        assert_eq!(said("en", || describe(&DocActionKind::Save)), "Save the presentation");
        assert_eq!(said("fr", || describe(&DocActionKind::Save)), "Enregistrer la présentation");
        assert_eq!(said("de", || describe(&execute("format.bold", json!({})))), "format.bold ausführen");
        let one = vec![call("slide.new", json!({}))];
        assert_eq!(said("en", || describe(&DocActionKind::Batch { commands: one.clone() })), "Run slide.new", "a batch of one names its command");
        assert_eq!(said("fr", || describe(&DocActionKind::Batch { commands: [one.clone(), one].concat() })), "Exécuter 2 commandes");
        assert_eq!(said("it", || describe(&DocActionKind::RenderPage { page: 3, scale: 1.0 })), "Consultare la diapositiva 3");
        let typed = said("en", || describe(&type_text(&"é".repeat(60), false)));
        assert!(typed.starts_with("Type \"") && typed.ends_with("…\""), "{typed}");
        assert_eq!(said("fr", || (labels().describe)(&DocActionKind::Observe)), "Lire la présentation", "the panel's own function says the same");
    }

    /// While Nora works, the pane's Send button is a Stop button: a click ends her turn there and then, the pane says
    /// so, and the next message can go.
    #[test]
    fn stop_ends_nora_s_turn() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        start(&mut h, &outbox, &inbox, "Add a slide");
        assert!(h.state().nora.session.is_busy(), "Nora is at work");
        h.get_by_label("Stop").click();
        h.run_steps(4);
        assert!(!h.state().nora.session.is_busy(), "her turn ended");
        assert!(h.query_by_label("Stopped.").is_some(), "the pane says Nora was stopped");
        assert!(h.query_by_label("Send").is_some(), "the next message can go");
    }

    /// A call that got no answer at all is said in the pane's language, not with the browser's English reason.
    #[test]
    fn no_answer_from_nora_is_said_in_the_pane_s_language() {
        let (services, outbox, inbox) = connected();
        let mut a = app(services);
        a.ui.language = "fr".into();
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        h.state_mut().nora.panel.set_draft("Bonjour");
        h.run_steps(2);
        h.get_by_label("Envoyer").click();
        h.run_steps(4);
        let sent = take(&outbox);
        let body = json!({"exception": "No answer from Nora: TypeError: Failed to fetch"}).to_string();
        inbox.lock().unwrap_or_else(|e| e.into_inner()).push(HttpResponse { id: sent[0].id, status: 0, body });
        h.run_steps(4);
        assert!(h.query_by_label("Nora n'a pas pu être jointe. Vérifiez la connexion et réessayez.").is_some());
        assert!(h.query_by_label("No answer from Nora: TypeError: Failed to fetch").is_none());
        assert_eq!(said("de", || error_words(&NoraError::Http(403))), "Ihre Sitzung ist abgelaufen. Bitte melden Sie sich erneut an.");
        assert_eq!(said("it", || error_words(&NoraError::Http(502))), "Il server non ha potuto rispondere (errore 502). Riprovi tra poco.");
    }

    /// The page that hosts the editor names the file a presentation is: Nora is told its id with each message about
    /// that presentation and no other, and what does not read as an id is never passed on.
    #[test]
    fn the_context_carries_the_file_the_page_named() {
        let mut a = deck();
        let uid = a.session.active().unwrap().uid;
        assert_eq!(context_of(&a).document.id, None, "nothing named, nothing told");
        name_file(&mut a, uid, Some("3fcaa7893c"));
        assert_eq!(context_of(&a).document.id.as_deref(), Some("3fcaa7893c"));
        let value: Value = serde_json::from_str(&context_of(&a).to_json_string()).unwrap();
        assert_eq!(value["document"]["id"], "3fcaa7893c", "{value}");
        a.run("file.new", json!({})).unwrap();
        assert_eq!(context_of(&a).document.id, None, "another presentation is no file of the page's");
        name_file(&mut a, uid, Some("a b"));
        assert_eq!(named_file(&a, uid), None, "what is no id is not passed on, and the last one is forgotten");
        name_file(&mut a, uid, Some("abc"));
        name_file(&mut a, uid, None);
        assert_eq!(named_file(&a, uid), None, "a file the page names no more");
        for at in 0..(MAX_NAMED_FILES as u64 + 5) {
            name_file(&mut a, 1_000 + at, Some("x"));
        }
        assert_eq!(a.nora.files.len(), MAX_NAMED_FILES);
    }

    /// A change of Nora's that leaves a link to a file or a program is taken back whole, and her answer says why; a
    /// link to a web page, an address or a slide stays, and so does the person's own link.
    #[test]
    fn a_link_to_a_file_a_change_left_is_taken_back_and_said() {
        let mut a = deck();
        let doc = Arc::clone(&a.session.active().unwrap().doc);
        let undo = a.session.active().unwrap().history.undo.len();
        run(&mut a, select("big", 1)).unwrap();
        let error = run(&mut a, execute("insert.hyperlink", json!({"url": "C:\\Tarifs\\catalogue.pdf"}))).unwrap_err();
        assert!(error.starts_with("`insert.hyperlink` was undone"), "{error}");
        assert!(error.contains("a link to C:\\Tarifs\\catalogue.pdf (slide 1)"), "{error}");
        let d = a.session.active().unwrap();
        assert!(Arc::ptr_eq(&d.doc, &doc), "the presentation from before");
        assert_eq!(d.history.undo.len(), undo, "and its history");
        assert!(a.nora.changes.is_empty(), "nothing of Nora's to undo");

        deselect(&mut a);
        let title = shape_id(&a, 0, 0);
        a.run("edit.select", json!({"ids": [title]})).unwrap();
        let batch = vec![
            call("shape.action", json!({"action": "url", "url": "https://example.com", "on": "hover"})),
            call("shape.action", json!({"action": "url", "url": "\\\\srv\\share\\x.pptx"})),
        ];
        let error = run(&mut a, DocActionKind::Batch { commands: batch }).unwrap_err();
        assert!(error.starts_with("The batch was undone"), "{error}");
        assert!(Arc::ptr_eq(&a.session.active().unwrap().doc, &doc), "the whole batch is taken back");

        run(&mut a, execute("shape.action", json!({"action": "url", "url": "mailto:info@example.com"}))).unwrap();
        run(&mut a, execute("insert.hyperlink", json!({"slide": 1}))).unwrap();
        assert_eq!(a.nora.changes.len(), 2, "an address and a slide stay");

        // The person's own link to a file stays when Nora works around it.
        a.run("shape.action", json!({"action": "url", "url": "C:\\x.pdf", "on": "hover"})).unwrap();
        deselect(&mut a);
        deselect(&mut a);
        run(&mut a, type_text("A word from Nora", false)).unwrap();
        assert_eq!(a.nora.changes.len(), 3);
    }

    /// The person's own link to a file stays theirs: Nora making a part of its text bold splits its run in two, and
    /// that is still the one link, not a new one.
    #[test]
    fn formatting_a_part_of_the_person_s_link_to_a_file_is_not_refused() {
        let mut a = deck();
        run(&mut a, select("big", 1)).unwrap();
        a.run("insert.hyperlink", json!({"url": "\\\\srv\\cat.pdf"})).unwrap();
        run(&mut a, select("bi", 1)).unwrap();
        run(&mut a, execute("format.bold", json!({}))).unwrap();
        assert_eq!(shape_text(&a, 0, 1), "Hello big world");
    }

    /// To file the document with a customer or a project is offered when the page named its file, and only then: without
    /// it Nora has nothing to file. One click asks her, and does nothing else.
    #[test]
    fn filing_is_offered_for_a_file_the_page_named() {
        const REQUEST: &str = "File it with a customer or a project";
        let (services, outbox, _inbox) = connected();
        let mut a = app(services);
        a.run("ui.nora", json!({"on": true})).unwrap();
        let mut h = harness(a);
        h.run_steps(4);
        assert!(h.query_by_label(REQUEST).is_none(), "no file named");
        let uid = h.state().session.active().unwrap().uid;
        name_file(h.state_mut(), uid, Some("3fcaa7893c"));
        h.run_steps(4);
        h.get_by_label(REQUEST).click();
        h.run_steps(4);
        let calls = take(&outbox);
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert_eq!(calls[0].body["message"], REQUEST);
    }
}
