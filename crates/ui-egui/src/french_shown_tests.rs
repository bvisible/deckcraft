// //// Neoffice — added file (no upstream equivalent): what the window paints in French.

use deckcraft_engine::Session;
use deckcraft_model::ShapeId;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use crate::{Services, SlideApp};

/// The sample deck with a shape, a picture, a table, a diagram and a chart added, each alone on a new slide, in that order;
/// returns their ids.
fn harness() -> (Harness<'static, SlideApp>, Vec<ShapeId>) {
    let mut s = Session::new();
    deckcraft_engine::sample::open_sample(&mut s).unwrap();
    let png = deckcraft_render::Image { width: 2, height: 2, pixels: [255, 0, 0, 255].repeat(4) }.to_png();
    let mut slides = Vec::new();
    for (cmd, params) in [
        ("shape.insert", json!({"preset": "rect", "rect": [100.0, 100.0, 200.0, 120.0]})),
        ("insert.picture", json!({"data": deckcraft_engine::cmd::base64_encode(&png), "name": "a.png", "rect": [100, 100, 400, 200]})),
        ("insert.table", json!({"rows": 2, "cols": 2, "rect": [80, 80, 600, 160]})),
        ("insert.smartArt", json!({"kind": "process", "items": ["Plan", "Build", "Ship"]})),
        ("insert.chart", json!({})),
    ] {
        s.execute("slide.new", &json!({"layout": "blank"})).unwrap();
        s.execute(cmd, &params).unwrap();
        slides.push(s.active().unwrap().doc.slides[s.active().unwrap().selection.slide].shapes[0].id);
    }
    // The desktop size the app is looked at: a smaller window gives a menu less room, so its body scrolls sooner.
    let builder = Harness::builder().with_size(egui::vec2(1440.0, 900.0)).with_step_dt(1.0 / 60.0);
    let mut h = crate::test_harness::harness_with(s, Services::default(), builder, |platform| {
        // The host reads the catalogs, as the shells' does: the framework's own words come from it.
        platform.host = craft::host::Host::builder(craft::host::AppInfo { id: "deckcraft", name: "DeckCraft", version: "0" })
            .files(std::sync::Arc::new(craft::host::ScriptedFiles::new()))
            .i18n(crate::i18n::host_i18n())
            .build();
    });
    // The trial is about layout; a build without the craft-fonts input lacks some symbols' faces, and font coverage
    // has its own tests.
    h.ctx.set_missing_glyph_policy(egui::MissingGlyphPolicy::Tofu);
    h.state_mut().ui.language = "fr".into();
    h.run_steps(5);
    (h, slides)
}

/// Goes to the slide holding `id` and selects it; the ribbon's main actions may have added slides since.
fn select(h: &mut Harness<'_, SlideApp>, id: ShapeId) {
    let session = &mut h.state_mut().session;
    let slide = session.active().unwrap().doc.slides.iter().position(|slide| slide.shapes.iter().any(|shape| shape.id == id)).unwrap();
    session.execute("slide.go", &json!({"index": slide})).unwrap();
    session.execute("selection.select", &json!({"ids": [id.0]})).unwrap();
    h.run_steps(2);
}

fn dialog(h: &mut Harness<'_, SlideApp>, method: &str, params: Value) -> Result<Value, String> {
    let ctx = h.ctx.clone();
    crate::dialogs::control(h.state_mut(), &ctx, method, &params).unwrap_or_else(|| Err(format!("{method} is not a dialog method")))
}

fn close_dialogs(h: &mut Harness<'_, SlideApp>) {
    while crate::dialogs::top_dialog(&h.ctx).is_some() {
        dialog(h, "ui.dialog.close", json!({})).unwrap();
        h.run_steps(2);
    }
}

/// Names, in a failure, the surface that was being drawn when the pass panicked.
struct Opening(String);

impl Drop for Opening {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("the panic came while showing {}", self.0);
        }
    }
}

type Seen = std::collections::BTreeMap<String, String>;

/// Every text painted in the last pass, with the surface that first showed it.
fn collect(h: &Harness<'_, SlideApp>, seen: &mut Seen, surface: &str) {
    fn texts(shape: &egui::Shape, out: &mut Vec<String>) {
        match shape {
            egui::Shape::Text(text) => out.push(text.galley.job.text.to_string()),
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|shape| texts(shape, out)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for clipped in &h.output().shapes {
        texts(&clipped.shape, &mut found);
    }
    for text in found {
        seen.entry(text).or_insert_with(|| surface.to_string());
    }
}

/// Words of the sample's own data and editable proposals, which stay as written though a row translates the same text.
const DATA: [&str; 4] = ["and", "Custom", "Text Box", "Plan\nBuild\nLaunch"];

/// Fails on a text with a French row that the window paints in English: a literal given to a widget without `tl!`.
fn report(seen: &Seen) {
    let fr = crate::i18n::current();
    assert_eq!(fr.code(), "fr");
    let english: Vec<_> = seen
        .iter()
        .filter(|(text, _)| !DATA.contains(&text.as_str()) && crate::i18n::has(fr, text) && crate::i18n::tr(fr, text) != text.as_str())
        .collect();
    if std::env::var_os("DECKCRAFT_LIST_TEXTS").is_some() {
        seen.iter().for_each(|(text, surface)| println!("OTHER\t{surface}\t{text:?}"));
        english.iter().for_each(|(text, surface)| println!("KNOWN\t{surface}\t{text:?}"));
    }
    assert!(english.is_empty(), "painted in English, though French has a row: {english:?}");
}

/// Opens each enabled menu button of the shown ribbon tab and draws its menu, closing it again; returns the buttons'
/// labels.
fn open_tab_menus(h: &mut Harness<'_, SlideApp>, tab: &str, seen: &mut Seen) -> Vec<String> {
    let shown = Opening(format!("the {tab} tab"));
    h.state_mut().ui.tab = tab.into();
    h.run_steps(3);
    drop(shown);
    collect(h, seen, tab);
    let buttons: Vec<String> = h
        .query_all_by_role(Role::Button)
        .filter(|node| {
            let node = node.accesskit_node();
            node.has_popup().is_some() && !node.is_disabled()
        })
        .filter_map(|node| node.accesskit_node().label())
        .collect();
    for label in &buttons {
        // A label shared by two buttons opens the first; the menus of both come from the same code.
        let Some(button) = h.query_all_by_role_and_label(Role::Button, label).next() else { continue };
        let _opening = Opening(format!("{tab} ▸ {label}"));
        button.click();
        h.run_steps(3);
        collect(h, seen, &format!("{tab} > {label}"));
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        close_dialogs(h);
        h.state_mut().ui.tab = tab.into();
        h.run_steps(1);
    }
    buttons
}

#[test]
fn the_french_interface_is_french() {
    let mut seen = Seen::new();
    let (mut h, shapes) = harness();
    let mut insert = Vec::new();
    for tab in ["Home", "Insert", "Draw", "Design", "Transitions", "Animations", "Slide Show", "Record", "Review", "View"] {
        let opened = open_tab_menus(&mut h, tab, &mut seen);
        if tab == "Insert" {
            insert = opened;
        }
    }
    let _ = insert;
    for (shape, tabs) in shapes.iter().zip([&["Shape Format"][..], &["Picture Format"], &["Table Design", "Layout"], &["SmartArt Design"]]) {
        select(&mut h, *shape);
        for tab in tabs {
            open_tab_menus(&mut h, tab, &mut seen);
        }
    }

    select(&mut h, shapes[0]);
    for (id, _) in crate::dialogs::FORMS {
        let _opening = Opening(format!("the {id} dialog"));
        dialog(&mut h, "ui.dialog.open", json!({"id": id})).unwrap_or_else(|error| panic!("{id}: {error}"));
        h.run_steps(3);
        collect(&h, &mut seen, id);
        close_dialogs(&mut h);
    }
    // Chart Data shows its sheet only over a selected chart.
    select(&mut h, shapes[4]);
    let opening = Opening("the chartData dialog over a chart".into());
    dialog(&mut h, "ui.dialog.open", json!({"id": "chartData"})).unwrap_or_else(|error| panic!("chartData: {error}"));
    h.run_steps(3);
    collect(&h, &mut seen, "chartData");
    close_dialogs(&mut h);
    drop(opening);
    select(&mut h, shapes[0]);
    for id in ["paragraph", "tabs", "hyperlink", "customShow", "spelling", "accessibility", "find", "about", "preferences", "autocorrect"] {
        let _opening = Opening(format!("the {id} dialog"));
        dialog(&mut h, "ui.dialog.open", json!({"id": id})).unwrap_or_else(|error| panic!("{id}: {error}"));
        h.run_steps(3);
        collect(&h, &mut seen, id);
        close_dialogs(&mut h);
    }

    for pane in ["format", "background", "animation", "selection", "comments", "designer", "smartart", "thesaurus", "revisions"] {
        let _opening = Opening(format!("the {pane} pane"));
        h.state_mut().run("view.pane", json!({"pane": pane})).unwrap();
        h.run_steps(3);
        collect(&h, &mut seen, pane);
    }
    h.state_mut().run("view.pane", json!({"pane": null})).unwrap();

    for page in crate::backstage::Page::ALL {
        let _opening = Opening(format!("the File ▸ {} page", page.id()));
        h.state_mut().open_backstage(page);
        h.run_steps(3);
        collect(&h, &mut seen, page.id());
    }
    report(&seen);
}
