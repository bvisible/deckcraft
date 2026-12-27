/// The browser-owned connection to the presenter window.
#[derive(Default)]
pub struct Services {
    /// Presenter popup link; absent on native hosts.
    pub presenter: Option<Box<dyn craft::web_host::link::WindowLink>>,
    // //// Neoffice — the page that frames the editor (the Drive of the Suite, Neodesk's window) opens the
    // presentations: New, Open, Close and Home are not offered and are refused, so the person is not shown a
    // presentation the page knows nothing about. The page's own file still opens. Off, as upstream has it, for
    // every other build.
    /// A page that frames the editor opens the presentations; the editor opens and closes none itself.
    pub host_owns_documents: bool,
    // //// Neoffice — the browser's print dialog on a PDF (the web build: a hidden frame's `print()`), for the print Nora
    // opens on the presentation (« imprime-la »). File › Print keeps upstream's way (the PDF, downloaded on the web).
    /// Open the print dialog on these PDF bytes. An `Err` when nothing could be opened.
    pub print: Option<Box<dyn Fn(&[u8]) -> Result<(), String>>>,
    // //// Neoffice — web: the ribbon and menu Paste read the system clipboard the browser's way, asynchronously
    // (crate::browser_clipboard). Upstream pastes the presentation's own copy there: text copied in another program never
    // came in from the Paste button or a menu (only Ctrl+V brought it).
    /// Web: start reading the system clipboard for the ribbon and menu Paste; what was read arrives in the inbox given.
    pub read_clipboard_async: Option<Box<dyn Fn(crate::browser_clipboard::ClipboardInbox)>>,
    // //// Neoffice — the connection of the Nora assistant pane. Nora (the agent) lives on the Neoffice server, so the
    // pane needs the host's session and credentials to reach her: the host makes the HTTP call and delivers the answer
    // through `nora_inbox`. Without one the pane says that Nora isn't available and offers no text box.
    /// Make one call for the Nora pane: a `POST` of a JSON body to a path of the Neoffice instance. The host adds the
    /// origin and the credentials of its session.
    pub nora_http: Option<Box<dyn Fn(craft_nora::HttpRequest)>>,
    /// The answers to [`Services::nora_http`], delivered asynchronously by the host.
    pub nora_inbox: Option<NoraInbox>,
    // //// Neoffice — the host opens a page of the person's instance for the pane (a card's Open, a link of a reply): the
    // path only (`/drive/f/…`), already checked by craft-nora (`instance_path`). Without it the pane shows a link as its words.
    /// Open a page of the person's instance, by its path, the host's own way.
    pub nora_open: Option<Box<dyn Fn(&str)>>,
    // //// Neoffice — the host carries a dictation to the server (`nora.api.stt.transcribe`, with the person's credentials):
    // the pane then offers its microphone, where the browser can record. Off for every other build.
    /// The host carries a dictation to the server, so the pane offers its microphone.
    pub nora_dictation: bool,
}

// //// Neoffice — answers to the Nora pane's calls, delivered asynchronously by the host.
/// The answers to the Nora pane's calls, delivered by the host.
pub type NoraInbox = std::sync::Arc<std::sync::Mutex<Vec<craft_nora::HttpResponse>>>;
// //// Neoffice — a host that connects the Nora pane makes these calls and delivers these answers.
pub use craft_nora::{HttpRequest, HttpResponse};
