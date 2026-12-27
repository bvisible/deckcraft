//! The app's list policy for the framework command palette.

use crate::app::catalog::UI_COMMANDS;
use craft::keymap::CommandRef;
use craft::ui::menu::HelpEntry;
use deckcraft_engine::cmd::needs_arguments;

/// UI commands the palette leaves out: run with `{}` they only report a setting. Interface
/// Language is picked in Preferences…, which the palette lists.
const PALETTE_HIDDEN: &[&str] = &["app.language"];

// //// Neoffice — added: the palette without what a hosting page keeps for itself (`run` refuses it), and in the browser without
// Check for Updates…, which only says that the page is the update.
/// The palette's entries for this app.
pub(crate) fn palette_entries_for(app: &crate::SlideApp) -> Vec<HelpEntry> {
    let hosted = app.services.host_owns_documents;
    let left_out = |id: &str| (hosted && crate::hidden_from_a_host(id)) || (cfg!(target_arch = "wasm32") && id == "app.checkUpdates");
    palette_entries(&app.session).into_iter().filter(|entry| !left_out(&entry.command().id)).collect()
}

/// A palette entry shown in the interface language and found by that label or the English one.
fn entry(id: &'static str, label: &'static str) -> HelpEntry {
    let shown = crate::i18n::t(label);
    let entry = HelpEntry::new(CommandRef::new(id), shown);
    if shown == label { entry } else { entry.with_english(label) }
}

/// Lists enabled engine commands and UI commands that can run without arguments.
/// A UI command hides an engine row with the same label so file actions open their pickers.
/// Built each frame the palette is open, so labels follow the interface language.
pub(crate) fn palette_entries(session: &crate::Session) -> Vec<HelpEntry> {
    session
        .commands()
        .into_iter()
        .filter(|row| row.enabled && !needs_arguments(row.params) && !UI_COMMANDS.iter().any(|ui| ui.label == row.label))
        .map(|row| entry(row.id, row.label).with_path(row.menu.iter().map(|segment| crate::i18n::t(segment))))
        .chain(UI_COMMANDS.iter().filter(|row| !needs_arguments(row.params) && !PALETTE_HIDDEN.contains(&row.id)).map(|row| entry(row.id, row.label)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_has_one_export_entry_that_opens_the_dialog() {
        let session = deckcraft_engine::Session::with_new();
        let entries = palette_entries(&session);
        let export = UI_COMMANDS.iter().find(|row| row.id == "app.exportDialog").unwrap();
        let exports: Vec<_> = entries.iter().filter(|entry| entry.label().as_str() == export.label).collect();
        assert_eq!(exports.len(), 1);
        assert_eq!(exports[0].command().id, export.id);
        for row in UI_COMMANDS {
            if needs_arguments(row.params) || PALETTE_HIDDEN.contains(&row.id) {
                assert!(!entries.iter().any(|entry| entry.command().id == row.id));
                continue;
            }
            let same: Vec<_> = entries.iter().filter(|entry| entry.label().as_str() == row.label).collect();
            assert_eq!(same.len(), 1, "{}", row.label);
            assert_eq!(same[0].command().id, row.id);
        }
        for row in session.commands() {
            let listed = entries.iter().any(|entry| entry.command().id == row.id);
            if needs_arguments(row.params) || !row.enabled || UI_COMMANDS.iter().any(|ui| ui.label == row.label) {
                assert!(!listed, "{}", row.id);
            }
        }
    }

    /// Interface Language only reported the setting when the palette ran it, so choosing it did
    /// nothing; the language is picked in Preferences….
    #[test]
    fn palette_offers_preferences_rather_than_the_language_query() {
        let session = deckcraft_engine::Session::with_new();
        let entries = palette_entries(&session);
        assert!(entries.iter().all(|entry| entry.command().id != "app.language"));
        assert!(entries.iter().any(|entry| entry.command().id == "app.preferences"));
    }
}
