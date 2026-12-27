//! The window title, Quick Access Toolbar and presentation actions.

use craft::behavior::IconId;
use craft::keymap::CommandRef;
use craft::theme::Variant;
use craft::ui::buttons::{Button, IconButton, ToggleButton};
use craft::ui::contract::{BodyCx, Props as _, Show as _};
use craft::ui::shell::{Title, TitleBar, UnsavedMark};
use serde_json::json;

use crate::SlideApp;
use crate::icons::Icon;

/// Shows the document title and command bars using the host's window frame.
pub fn title_bar(app: &mut SlideApp, ui: &mut egui::Ui, _cx: &mut BodyCx<'_>) {
    let text = app.session.active().map(|doc| doc.title().to_string()).unwrap_or_else(|| crate::brand::name().into()); // //// Neoffice — our product's name.
    let dirty = app.session.active().is_some_and(|doc| doc.is_dirty());
    let title = if dirty { Title::unsaved(text).mark(UnsavedMark::Edited) } else { Title::new(text) };
    let dark = app.ui.brightness == crate::state::Brightness::Dark;
    let mut switch_appearance = false;
    // //// Neoffice — what the right side of the bar shows, read before the left side borrows the app
    let author = app.session.prefs.author.clone();
    let shared = std::cell::RefCell::new(app);
    let mut ask_nora = false;
    // The bar under the OS frame still carries the document's title, centred.
    TitleBar::new().title_when_native().show_titled(
        ui,
        title,
        |ui, _| super::qat::bar(&mut shared.borrow_mut(), ui), /* //// Neoffice — see `shared` */
        |ui, _| {
            // //// Neoffice — where the page offers Nora: the first control at the right, with the account button last (below).
            ask_nora = centred(ui, |ui| crate::nora_pane::top_button(&shared.borrow(), ui));
            // Keep the appearance control visually quiet while exposing its current state and action to assistive technology.
            let appearance_label = if dark { tl!("Dark appearance, switch to light") } else { tl!("Light appearance, switch to dark") };
            switch_appearance = IconButton::new(IconId::new("contrast")).label(appearance_label).show(ui).clicked();
            ToggleButton::command(CommandRef::with_params("view.pane", json!({"pane": "comments", "toggle": true})))
                .label(tl!("Comments"))
                .icon(Icon::CommentsBubble.id())
                .icon_only()
                .show(ui);
            Button::command(CommandRef::new("show.fromCurrent")).label(tl!("  Present  ").trim()).variant(Variant::PRIMARY).show(ui);
            IconButton::command(Icon::Search.id(), "app.palette").label(tl!("Search commands")).show(ui);
            // //// Neoffice — the account button, at the right end of the bar.
            centred(ui, |ui| crate::account::button(ui, &author, dark));
        },
    );
    // //// Neoffice — see `shared` above.
    let app = shared.into_inner();
    if ask_nora {
        crate::nora_pane::toggle(app);
    }
    if switch_appearance {
        let _ = app.run("view.dark", json!({}));
    }
}

// //// Neoffice — added: the bar centres the framework's own controls; a control painted straight on egui landed at its top edge.
/// `add` in the middle of the bar's height.
fn centred<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let height = ui.max_rect().height().clamp(26.0, 48.0);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(0.0, height), layout, |ui| {
        ui.set_min_height(height);
        add(ui)
    })
    .inner
}
