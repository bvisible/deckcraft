// //// Neoffice — added file (no upstream equivalent): an editor a page hosts, from the file the page sends to its answers to the saves.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::sync::Arc;

use deckcraft_engine::cmd::file::save_bytes;
use deckcraft_engine::{DocState, Session};
use egui_kittest::kittest::Queryable as _;
use serde_json::{Value, json};

use super::*;
use crate::test_harness::{HostPage, bare, shown};
use crate::{Services, backstage};

/// A presentation of three slides, as the page would send it, in `format`.
fn deck(format: &str) -> Vec<u8> {
    let mut s = Session::with_new();
    s.execute("slide.new", &json!({})).unwrap();
    s.execute("slide.new", &json!({})).unwrap();
    save_bytes(&s.doc().unwrap().doc, format).unwrap()
}

fn file(name: &str, bytes: Vec<u8>) -> PageFile {
    PageFile { name: name.into(), bytes, ..PageFile::default() }
}

/// The editor on the page's file, as the web shell starts it.
fn editor(name: &str, bytes: Vec<u8>) -> (SlideApp, HostPage) {
    let page = HostPage::default();
    let mut app = page.app(Session::new());
    app.services.host_owns_documents = false;
    app.start_for_host().unwrap();
    app.services.host_owns_documents = true;
    open(&mut app, &file(name, bytes)).unwrap();
    (app, page)
}

/// A pass of the app without a frame, which takes the page's answers.
fn pass(app: &mut SlideApp, page: &HostPage) {
    page.saves.settle(app);
    app.logic(&egui::Context::default());
}

fn active(app: &SlideApp) -> &DocState {
    app.session.active().unwrap()
}

fn status(app: &SlideApp) -> &str {
    app.status.as_ref().map_or("", |(said, _)| said.as_str())
}

fn holds(bytes: &[u8], part: &str) -> bool {
    bytes.windows(part.len()).any(|w| w == part.as_bytes())
}

/// A zip with the parts every PowerPoint package has (and none of DeckCraft's own).
fn is_pptx_package(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK") && holds(bytes, "[Content_Types].xml") && holds(bytes, "ppt/presentation.xml") && !holds(bytes, "presentation.json")
}

/// A zip with DeckCraft's own parts.
fn is_deckcraft_package(bytes: &[u8]) -> bool {
    bytes.starts_with(b"PK") && holds(bytes, "presentation.json") && holds(bytes, "mimetype") && !holds(bytes, "[Content_Types].xml")
}

#[test]
fn the_page_s_file_takes_the_place_of_the_empty_presentation() {
    let (app, _) = editor("Quarterly.pptx", deck("pptx"));
    assert_eq!(app.session.documents().len(), 1);
    assert_eq!(active(&app).doc.slides.len(), 3);
    assert!(!active(&app).is_dirty());
    assert!(!app.session.view_only);
}

#[test]
fn a_presentation_goes_back_under_its_name_and_in_its_format() {
    for name in ["Quarterly.pptx", "Quarterly.potx", "Quarterly.ppsx", "QUARTERLY.PPTX", "Q1 plan.v2.pptx"] {
        let (mut app, page) = editor(name, deck("pptx"));
        app.run("slide.new", json!({})).unwrap();
        app.run("file.save", json!({})).unwrap();
        let handed = page.handed();
        assert_eq!(handed.len(), 1, "{name}");
        let (sent_name, sent) = &handed[0];
        assert_eq!(sent_name, name);
        assert!(is_pptx_package(sent) && !is_deckcraft_package(sent), "{name}");
        // It opens again, with every slide, as the kind of file it came as.
        let kind = name.rsplit_once('.').map(|(_, ext)| ext.to_ascii_lowercase()).unwrap_or_default();
        assert_eq!(*sent, save_bytes(&active(&app).doc, &kind).unwrap(), "{name}");
        assert_eq!(deckcraft_engine::cmd::file::open_presentation(sent_name, sent).unwrap().slides.len(), 4, "{name}");
    }
    let (mut app, page) = editor("Keynote.deckcraft", deck("deckcraft"));
    app.run("file.save", json!({})).unwrap();
    assert_eq!(page.handed()[0].0, "Keynote.deckcraft");
    assert!(is_deckcraft_package(&page.handed()[0].1));
}

/// PowerPoint 97-2003 files open, and the editor cannot write them: such a presentation goes back as a PowerPoint package under
/// a `.pptx` name, never as other bytes under the old file's name (the page keeps the old file). A second Save goes to the same.
#[test]
fn a_powerpoint_97_file_goes_back_as_a_pptx_never_under_its_own_name() {
    let (mut app, page) = editor("old-talk.ppt", include_bytes!("../../../ppt/tests/fixtures/old-talk.pps").to_vec());
    for save in 0..2 {
        app.run("slide.new", json!({})).unwrap();
        app.run("file.save", json!({})).unwrap();
        let handed = page.handed();
        assert_eq!(handed.len(), save + 1, "{}", status(&app));
        assert_eq!(handed[save].0, "old-talk.pptx");
        assert!(is_pptx_package(&handed[save].1));
        page.saves.answered("old-talk.pptx", Ok(()));
        pass(&mut app, &page);
        assert!(!active(&app).is_dirty(), "{}", status(&app));
    }
}

/// A presentation made in the editor (the page sent none) is a PowerPoint file named after its title.
#[test]
fn a_presentation_made_in_the_editor_is_saved_as_pptx_under_its_title() {
    let page = HostPage::default();
    let mut app = page.app(Session::with_new());
    app.run("slide.new", json!({})).unwrap();
    app.run("file.save", json!({})).unwrap();
    assert_eq!(page.handed()[0].0, "Presentation1.pptx");
    assert!(is_pptx_package(&page.handed()[0].1));
}

#[test]
fn a_presentation_is_unsaved_until_the_page_says_it_stored_it() {
    let (mut app, page) = editor("Quarterly.pptx", deck("pptx"));
    app.run("slide.new", json!({})).unwrap();
    app.run("file.save", json!({})).unwrap();
    pass(&mut app, &page);
    assert!(active(&app).is_dirty(), "handed over, not stored yet");
    page.saves.answered("Quarterly.pptx", Ok(()));
    pass(&mut app, &page);
    assert!(!active(&app).is_dirty(), "{}", status(&app));
    assert_eq!(page.saves.waiting(), 0);
}

#[test]
fn a_change_made_after_the_save_is_not_saved_by_the_page_s_answer() {
    let (mut app, page) = editor("Quarterly.pptx", deck("pptx"));
    app.run("slide.new", json!({})).unwrap();
    app.run("file.save", json!({})).unwrap();
    app.run("slide.new", json!({})).unwrap();
    page.saves.answered("Quarterly.pptx", Ok(()));
    pass(&mut app, &page);
    assert!(active(&app).is_dirty());
}

/// The page refuses (someone else saved the file since): the presentation stays unsaved and the status bar says why. The person
/// then settles it on the page, which stores those bytes and says so: saved, unless it was changed since.
#[test]
fn a_refused_save_stays_unsaved_until_the_page_stores_it_after_all() {
    for changed_since in [false, true] {
        let (mut app, page) = editor("Quarterly.pptx", deck("pptx"));
        app.run("slide.new", json!({})).unwrap();
        app.run("file.save", json!({})).unwrap();
        page.saves.answered("Quarterly.pptx", Err("someone else saved it".into()));
        pass(&mut app, &page);
        assert!(active(&app).is_dirty());
        assert_eq!(status(&app), "Couldn't save Quarterly.pptx: someone else saved it");
        if changed_since {
            app.run("slide.new", json!({})).unwrap();
        }
        page.saves.answered("Quarterly.pptx", Ok(()));
        pass(&mut app, &page);
        assert_eq!(active(&app).is_dirty(), changed_since);
        // Saving again hands it over again.
        app.run("slide.new", json!({})).unwrap();
        app.run("file.save", json!({})).unwrap();
        assert_eq!(page.handed().len(), 2);
    }
}

#[test]
fn answers_are_matched_to_the_saves_in_order() {
    let saves = HostSaves::default();
    let files = craft::host::ScriptedFiles::new();
    let ticket = || {
        use craft::host::Files as _;
        files.pick(craft::host::PickRequest::folder("test"))
    };
    let (first, second) = (ticket(), ticket());
    saves.handed(first, "a.pptx");
    saves.handed(second, "a.pptx");
    saves.answered("a.pptx", Ok(()));
    saves.answered("a.pptx", Err("timeout".into()));
    assert!(matches!(saves.take(first), Some(Picked::Saved { .. })));
    assert!(matches!(saves.take(second), Some(Picked::Failed(why)) if why == "timeout"));
    assert!(saves.take(first).is_none(), "each answer once");
    // A refusal with nothing left to match (a picture of an export of several) is said.
    let mut app = bare(Session::with_new(), Services::default());
    saves.answered("Slide 3.png", Err("late".into()));
    saves.settle(&mut app);
    assert_eq!(status(&app), "Couldn't save Slide 3.png: late");
}

/// What the page sends that is no presentation, or none the editor can read, does not take the place of the one it has.
#[test]
fn a_file_that_does_not_open_is_said_and_changes_nothing() {
    let (mut app, _) = editor("Quarterly.pptx", deck("pptx"));
    let before = active(&app).uid;
    let why = open(&mut app, &file("photo.png", vec![1, 2, 3])).unwrap_err();
    assert!(why.starts_with("Couldn't open photo.png: it is not a presentation"), "{why}");
    assert_eq!(status(&app), why);
    let why = open(&mut app, &file("broken.pptx", b"not a zip".to_vec())).unwrap_err();
    assert!(why.starts_with("Couldn't open broken.pptx: ") && !why.contains("broken.pptx: broken.pptx"), "{why}");
    assert_eq!((app.session.documents().len(), active(&app).uid), (1, before));
}

/// The page opens a file for reading only: no command changes it, nothing is handed over, and the next file, sent without it, can
/// be changed again.
#[test]
fn a_file_opened_for_reading_only_refuses_every_change() {
    let page = HostPage::default();
    let mut app = page.app(Session::with_new());
    open(&mut app, &PageFile { read_only: true, ..file("Quarterly.pptx", deck("pptx")) }).unwrap();
    assert!(app.session.view_only);
    for (id, params) in [("slide.new", json!({})), ("slide.delete", json!({"index": 0}))] {
        assert!(app.run(id, params).is_err(), "{id}");
    }
    assert_eq!(active(&app).doc.slides.len(), 3);
    assert!(!active(&app).is_dirty() && page.handed().is_empty());
    assert!(app.run("view.sorter", json!({})).is_ok(), "reading stays");
    open(&mut app, &file("Next.pptx", deck("pptx"))).unwrap();
    app.run("slide.new", json!({})).unwrap();
}

/// The page's name for its file (the Drive's file id) goes with the presentation, for Nora's pane.
#[test]
fn the_page_s_id_goes_with_its_presentation() {
    let page = HostPage::default();
    let mut app = page.app(Session::with_new());
    open(&mut app, &PageFile { id: Some("3fcaa7893c".into()), ..file("Quarterly.pptx", deck("pptx")) }).unwrap();
    let uid = active(&app).uid;
    assert_eq!(crate::nora_pane::named_file(&app, uid), Some("3fcaa7893c"));
}

/// The editor does not switch to another presentation by itself, and the file the page hands over still opens.
#[test]
fn a_host_that_opens_the_presentations_keeps_the_editor_on_its_presentation() {
    let (mut app, page) = editor("Quarterly.pptx", deck("pptx"));
    let uid = active(&app).uid;
    for id in [
        "file.new",
        "file.close",
        "file.open",
        "file.openBytes",
        "file.adopt",
        "file.recovery.open",
        "app.openDialog",
        "app.home",
        "app.closePresentation",
        "view.newWindow",
        "window.next",
    ] {
        assert!(app.run(id, json!({})).is_err(), "{id} is the page's, not the editor's");
    }
    for page in ["home", "new", "open"] {
        assert!(app.run("app.backstage", json!({"page": page})).is_err(), "File › {page} is the page's");
    }
    assert!(!app.backstage_open());
    assert!(status(&app).contains("hosts the editor"), "{}", status(&app));
    app.close_presentation();
    assert_eq!((app.session.documents().len(), active(&app).uid), (1, uid));
    // The File tab opens on the page's own presentation.
    app.run("app.backstage", json!({})).unwrap();
    assert_eq!(app.backstage.as_ref().map(|b| b.page), Some(backstage::Page::Info));
    app.open_backstage(backstage::Page::Home);
    assert_eq!(app.backstage.as_ref().map(|b| b.page), Some(backstage::Page::Info));
    app.close_backstage();
    // What is not a switch is as before.
    assert!(app.run("view.sorter", json!({})).is_ok());
    assert!(app.run("app.backstage", json!({"page": "print"})).is_ok());
    app.close_backstage();
    open(&mut app, &file("Page.pptx", deck("pptx"))).unwrap();
    assert!(app.run("file.new", json!({})).is_err());
    assert!(page.handed().is_empty());
}

/// The document of the page stays the only one: whatever the command and whatever it is given, an editor whose page opens the
/// presentations keeps its one presentation, in its one window, and the File tab never lands on the pages that bring another one
/// in. Every command of the engine and of the interface is run, so that a command upstream adds later, which would open, create,
/// close or switch a presentation without being named in `hidden_from_a_host`, is caught here.
#[test]
fn no_command_opens_creates_or_closes_a_presentation_in_an_editor_a_page_hosts() {
    // `app.checkUpdates` is the desktop's update check, which reaches the network on a native build.
    const SKIPPED: &[&str] = &["app.checkUpdates"];
    let page = HostPage::default();
    let mut app = page.app(Session::with_new());
    let uid = active(&app).uid;
    let mut ids: Vec<String> = app.session.commands().iter().map(|c| c.id.to_string()).collect();
    ids.extend(crate::app::catalog::UI_COMMANDS.iter().map(|c| c.id.to_string()));
    ids.sort();
    ids.dedup();
    assert!(ids.len() > 300, "the sweep reaches every command, not {}", ids.len());
    let bytes = deckcraft_engine::cmd::base64_encode(&deck("pptx"));
    let givens = [
        json!({}),
        json!({"path": "/nonexistent/other.pptx"}),
        json!({"path": "/nonexistent/other.pptx", "token": 1}),
        json!({"name": "other.pptx", "data": bytes}),
        json!({"on": true, "page": "open", "purpose": "open", "slide": 0, "delta": 1, "from": 0}),
    ];
    let ctx = egui::Context::default();
    for id in ids.iter().filter(|id| !SKIPPED.contains(&id.as_str())) {
        for given in &givens {
            let _ = app.run(id, given.clone());
            app.logic(&ctx);
            let what = format!("{id} {given}").chars().take(120).collect::<String>();
            assert_eq!(app.session.documents().len(), 1, "{what} brought a presentation in or closed the page's");
            assert_eq!(active(&app).uid, uid, "{what} switched presentations");
            assert!(app.session.documents().iter().all(|d| d.uid == uid), "{what} opened another presentation");
            if let Some(b) = &app.backstage {
                assert!(!backstage::leaves_the_page(backstage::Nav::Page(b.page)), "{what} opened File on {:?}", b.page);
            }
            // The next command starts from the editor as it opens.
            app.show = None;
            app.close_backstage();
        }
    }
}

/// The control channel (the desktop's `--control`, the browser's `window.deckcraft`) reaches what `run` does not (`app.open` opens a
/// presentation, `app.quit` closes the window): while a page hosts the editor every request is refused, and nothing is run.
#[test]
fn control_is_refused_when_a_page_hosts_the_editor() {
    let ctx = egui::Context::default();
    let mut hosted = HostPage::default().app(Session::with_new());
    for (method, params) in [
        ("app.open", json!({"path": "/nonexistent/other.pptx"})),
        ("engine.execute", json!({"command": "file.new"})),
        ("engine.execute", json!({"command": "slide.new"})),
        ("command", json!({"id": "view.newWindow"})),
        ("engine.commands", json!({})),
        ("document.inspect", json!({})),
        ("ui.inspect", json!({})),
        ("app.save", json!({})),
        ("app.quit", json!({})),
        ("no.such.method", json!({})),
    ] {
        let (request, _reply) = craft::automation::control::ControlRequest::new(method, params);
        let craft::automation::control::Reply::Done(reply) = crate::control::handle(&mut hosted, &ctx, &request) else {
            panic!("{method} was not answered at once");
        };
        assert_eq!(reply["ok"], false, "{method} is the page's, not the control channel's: {reply}");
        assert_eq!(reply["error"], crate::control::HOSTED_CONTROL_MESSAGE, "{method}");
    }
    assert_eq!(hosted.session.documents().len(), 1);
    assert_eq!(active(&hosted).doc.slides.len(), 1, "`slide.new` was not run");
}

#[test]
fn without_a_host_new_and_home_are_the_editors_as_upstream_has_them() {
    let mut app = bare(Session::with_new(), Services::default());
    app.run("file.new", json!({})).unwrap();
    assert_eq!(app.session.documents().len(), 2);
    app.run("app.home", json!({})).unwrap();
    assert!(app.backstage_open());
}

/// The File tab of an editor whose page opens the presentations offers nothing that brings another one in; its Save As offers the
/// page's format only, and says where the file goes.
#[test]
fn the_file_tab_of_a_hosted_editor_stays_on_the_page_s_presentation() {
    for hosted in [false, true] {
        let mut app = bare(Session::with_new(), Services { host_owns_documents: hosted, ..Services::default() });
        let (first, document, _) = backstage::entries_for(&app, true);
        let listed: Vec<backstage::Nav> = first.into_iter().chain(document).collect();
        for nav in
            [backstage::Page::Home, backstage::Page::New, backstage::Page::Open].map(backstage::Nav::Page).into_iter().chain([backstage::Nav::Close])
        {
            assert_eq!(listed.contains(&nav), !hosted, "{nav:?}, hosted {hosted}");
        }
        assert!(listed.contains(&backstage::Nav::Save) && listed.contains(&backstage::Nav::Page(backstage::Page::Info)));
        app.run("app.backstage", json!({})).unwrap();
        assert_eq!(app.backstage.as_ref().map(|b| b.page), Some(if hosted { backstage::Page::Info } else { backstage::Page::Home }));
    }
    assert_eq!(backstage::save_as_types(None).len(), backstage::SAVE_TYPES.len());
    let (app, _) = editor("Quarterly.pptx", deck("pptx"));
    let mut h = shown(app, egui::vec2(1280.0, 800.0));
    h.run_steps(3);
    h.state_mut().run("app.backstage", json!({"page": "saveAs"})).unwrap();
    // On the page, a type chosen before (a PDF) gives way to the page's format.
    h.state_mut().backstage.as_mut().unwrap().file_type = "pdf";
    h.run_steps(3);
    assert_eq!(h.state().backstage.as_ref().map(|b| b.file_type), Some("pptx"));
    assert!(h.query_by_label_contains("Saved to the page that hosts the editor").is_some());
}

/// The command palette does not list what brings another presentation in or closes the page's; the rest is found as before.
#[test]
fn the_command_palette_of_a_hosted_editor_has_no_new_presentation() {
    for hosted in [false, true] {
        let app = bare(Session::with_new(), Services { host_owns_documents: hosted, ..Services::default() });
        let entries = crate::menus::palette_entries_for(&app);
        let listed = |id: &str| entries.iter().any(|entry| entry.command().id == id);
        assert_eq!(listed("file.new"), !hosted, "hosted {hosted}");
        assert_eq!(listed("app.openDialog"), !hosted, "hosted {hosted}");
        assert!(listed("slide.new"), "hosted {hosted}");
    }
}

/// The Quick Access Toolbar's Save, one click, hands the presentation over once, also while a text is being edited.
#[test]
fn the_toolbar_save_hands_the_presentation_to_the_hosting_page() {
    let page = HostPage::default();
    let mut h = shown(page.app(Session::with_new()), egui::vec2(1280.0, 800.0));
    h.run_steps(3);
    let title = active(h.state()).doc.slides[0].shapes[0].id.0;
    h.state_mut().run("text.edit", json!({"id": title})).unwrap();
    h.state_mut().run("text.insert", json!({"text": "Hello"})).unwrap();
    h.run_steps(3);
    h.get_all_by_label_contains("Save").next().expect("the toolbar's Save").click();
    h.run_steps(3);
    assert_eq!(page.handed().len(), 1, "one click, one save");
}

/// Cmd+N does not bring a new presentation in beside the one a hosting page gave.
#[test]
fn cmd_n_brings_no_presentation_in_beside_the_page_s() {
    for hosted in [false, true] {
        let app = bare(Session::with_new(), Services { host_owns_documents: hosted, ..Services::default() });
        let mut h = shown(app, egui::vec2(1280.0, 800.0));
        h.run_steps(3);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::N);
        h.run_steps(3);
        assert_eq!(h.state().session.documents().len(), if hosted { 1 } else { 2 }, "hosted {hosted}");
    }
}

#[test]
fn only_a_presentation_is_a_presentation() {
    use crate::app::files::is_presentation_name;
    for name in ["a.pptx", "b.potx", "c.ppsx", "d.deckcraft", "f.ppt", "h.pot", "i.pps"] {
        assert!(is_presentation_name(name), "{name}");
    }
    for name in ["p.png", "clip.mp4", "song.mp3", "outline.txt", "notes.md", "t.xlsx"] {
        assert!(!is_presentation_name(name), "{name}");
    }
}

/// The snapshot a save records is the presentation as it was handed over (what `Arc::ptr_eq` compares).
#[test]
fn the_saved_presentation_is_the_one_handed_over() {
    let (mut app, page) = editor("Quarterly.pptx", deck("pptx"));
    app.run("slide.new", json!({})).unwrap();
    let handed = Arc::clone(&active(&app).doc);
    let reply: Value = app.run("file.save", json!({})).unwrap();
    assert_eq!(reply["pending"], true, "{reply}");
    page.saves.answered("Quarterly.pptx", Ok(()));
    pass(&mut app, &page);
    assert!(Arc::ptr_eq(&active(&app).saved_doc, &handed));
}
