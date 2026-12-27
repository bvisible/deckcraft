use std::sync::Arc;

use crate::{Platform, Services, Session, SlideApp};

/// Builds the production window on its own context with isolated settings and file picks.
pub(crate) fn harness(session: Session, services: Services) -> egui_kittest::Harness<'static, SlideApp> {
    harness_with(session, services, egui_kittest::Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0), |_| {})
}

/// The production window with the trial's own frame body, for trials that wrap the window's pass
/// (inspection records, a discarded first pass). Derefs to the window.
pub(crate) struct Framed {
    app: SlideApp,
    frame: Box<dyn FnMut(&mut SlideApp, &mut egui::Ui)>,
}

impl std::ops::Deref for Framed {
    type Target = SlideApp;
    fn deref(&self) -> &SlideApp {
        &self.app
    }
}

impl std::ops::DerefMut for Framed {
    fn deref_mut(&mut self) -> &mut SlideApp {
        &mut self.app
    }
}

impl eframe::App for Framed {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        SlideApp::raw_input_hook(&mut self.app, ctx, raw);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        (self.frame)(&mut self.app, ui);
    }
}

/// Builds the production window on the harness's own context, running `frame` as each pass.
pub(crate) fn harness_framed(
    session: Session,
    services: Services,
    builder: egui_kittest::HarnessBuilder<Framed>,
    frame: impl FnMut(&mut SlideApp, &mut egui::Ui) + 'static,
) -> egui_kittest::Harness<'static, Framed> {
    // //// Neoffice — `window` takes a context (see below).
    builder.build_eframe(move |cc| Framed { app: window(&cc.egui_ctx, session, services, |_| {}), frame: Box::new(frame) })
}

/// Builds on the caller's size and clock, allowing shared file scripts or control services.
pub(crate) fn harness_with(
    session: Session,
    services: Services,
    builder: egui_kittest::HarnessBuilder<SlideApp>,
    adjust: impl FnOnce(&mut Platform),
) -> egui_kittest::Harness<'static, SlideApp> {
    // //// Neoffice — `window` takes a context (see below).
    builder.build_eframe(move |cc| window(&cc.egui_ctx, session, services, adjust))
}

// //// Neoffice — added: an app without a window, for the tests that call it and draw nothing, and the window of such an app.
/// The app on a context of its own that nothing draws.
pub(crate) fn bare(session: Session, services: Services) -> SlideApp {
    bare_with(session, services, |_| {})
}

/// [`bare`], with the platform `adjust` leaves (the files of a [`HostPage`], for one).
pub(crate) fn bare_with(session: Session, services: Services, adjust: impl FnOnce(&mut Platform)) -> SlideApp {
    window(&egui::Context::default(), session, services, adjust)
}

/// The production window of an app [`bare`] made: its presentation, its services, its files, its settings and its Nora pane.
pub(crate) fn shown(app: SlideApp, size: egui::Vec2) -> egui_kittest::Harness<'static, SlideApp> {
    let builder = egui_kittest::Harness::builder().with_size(size);
    builder.build_eframe(move |cc| {
        let SlideApp { session, services, host, ui, nora, .. } = app;
        let mut shown = window(&cc.egui_ctx, session, services, |platform| platform.host = host);
        shown.ui = ui;
        shown.nora = nora;
        shown
    })
}

// //// Neoffice — added: a page that hosts the editor, for the tests of `hosted` and of the Nora pane's Save.
/// The files of an editor a page hosts (`?host=parent`), as the web shell's `HostedFiles`: each file the editor would
/// download is handed to the page, which answers through `saves` ([`crate::hosted::HostSaves::answered`]).
#[derive(Clone, Default)]
pub(crate) struct HostPage {
    /// What the page answers the saves with.
    pub(crate) saves: crate::hosted::HostSaves,
    /// The files handed over (name, bytes), oldest first.
    files: Arc<std::sync::Mutex<Vec<(String, Vec<u8>)>>>,
}

impl HostPage {
    /// The app this page frames, holding `session`.
    pub(crate) fn app(&self, session: Session) -> SlideApp {
        self.app_with(session, Services::default())
    }

    /// [`Self::app`], with services of the test's.
    pub(crate) fn app_with(&self, session: Session, services: Services) -> SlideApp {
        let files = HostPageFiles { page: self.clone(), inner: craft::host::ScriptedFiles::new().in_browser() };
        let services = Services { host_owns_documents: true, ..services };
        bare_with(session, services, |platform| platform.host = platform.host.with_files(Arc::new(files)))
    }

    /// The files handed over so far.
    pub(crate) fn handed(&self) -> Vec<(String, Vec<u8>)> {
        self.files.lock().unwrap_or_else(std::sync::PoisonError::into_inner).clone()
    }
}

struct HostPageFiles {
    page: HostPage,
    inner: craft::host::ScriptedFiles,
}

impl craft::host::Files for HostPageFiles {
    fn pick(&self, request: craft::host::PickRequest) -> craft::host::PickId {
        self.inner.pick(request)
    }

    fn take_answer(&self, id: craft::host::PickId) -> Option<craft::host::Picked> {
        self.page.saves.take(id).or_else(|| self.inner.take_answer(id))
    }

    fn forget(&self, id: craft::host::PickId) {
        if !self.page.saves.forget(id) {
            self.inner.forget(id);
        }
    }

    fn pending_pick(&self) -> Option<craft::host::PendingPick> {
        self.inner.pending_pick()
    }

    fn read(&self, path: &std::path::Path) -> Result<Vec<u8>, craft::host::FileError> {
        self.inner.read(path)
    }

    fn write(&self, path: &std::path::Path, bytes: &[u8], intent: craft::host::WriteIntent) -> Result<bool, craft::host::FileError> {
        self.inner.write(path, bytes, intent)
    }

    fn last_folder(&self, purpose: &str) -> Option<std::path::PathBuf> {
        self.inner.last_folder(purpose)
    }

    fn save(&self, request: craft::host::PickRequest, bytes: Vec<u8>) -> craft::host::PickId {
        let name = request.file_name.clone().unwrap_or_default();
        let id = self.inner.pick(craft::host::PickRequest::folder("hosted-save"));
        self.inner.forget(id);
        self.page.saves.handed(id, &name);
        self.page.files.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((name, bytes));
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

// //// Neoffice — on a context rather than eframe's creation context, whose context is all it reads (`bare` has no window).
fn window(ctx: &egui::Context, session: Session, services: Services, adjust: impl FnOnce(&mut Platform)) -> SlideApp {
    {
        let host =
            craft::host::Host::builder(craft::host::AppInfo { id: "deckcraft", name: crate::flavor::app_name(), version: crate::flavor::version() })
                .files(Arc::new(craft::host::ScriptedFiles::new()))
                .build();
        let clipboard = craft::platform::clipboard::Clipboard::new(craft::platform::clipboard::MemoryClipboard::default());
        let mut platform = Platform {
            install: craft::ui::runtime::InstallSpec::new(Default::default(), Arc::new(craft::window::system::SystemWindows))
                .app_id("deckcraft")
                .clipboard(clipboard),
            host,
            settings: craft::settings::Location::Memory,
            intake: None,
            audio_out: None,
            control: None,
            frame: craft::window::policy::Frame::Native,
            at_exit: None,
        };
        adjust(&mut platform);
        // //// Neoffice — `window` takes a context (see below).
        let mut app = SlideApp::new(ctx, platform).unwrap_or_else(|error| panic!("test window installation failed: {error}"));
        app.session = session;
        app.services = services;
        let generation = app.catalog.generation().wrapping_add(1);
        app.catalog = super::app::catalog::build(&app.session, generation).unwrap_or_else(|error| panic!("test command catalogue failed: {error}"));
        app
    }
}

impl eframe::App for SlideApp {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        SlideApp::raw_input_hook(self, ctx, raw);
    }

    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        SlideApp::logic(self, ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        SlideApp::ui(self, ui);
    }
}

/// The width in pixels of the widest raster image in a PDF, read from its image dictionaries.
pub(crate) fn widest_pdf_image(pdf: &[u8]) -> Option<u32> {
    const KEY: &[u8] = b"/Width ";
    pdf.windows(KEY.len())
        .enumerate()
        .filter(|(_, part)| *part == KEY)
        .filter_map(|(at, _)| {
            let digits: Vec<u8> = pdf[at + KEY.len()..].iter().copied().take_while(u8::is_ascii_digit).collect();
            std::str::from_utf8(&digits).ok()?.parse::<u32>().ok()
        })
        .max()
}
