// //// Neoffice — added file (no upstream equivalent): a link the editor opens never takes the editor's place.

//! A link the editor opens (a hyperlink in a dialog, a contributor's name, a link in the document) opens in a tab of its
//! own. egui's hyperlinks open in the same tab unless a modifier key is held, and eframe's web runner then replaces the
//! page with the link: in a page that frames the editor (the Drive of the Suite, Neodesk's window) that is the editor
//! itself, with the work not saved yet, and a site that refuses to be framed leaves the browser's error in its place.

/// Every link this pass of the editor asks to open goes to a tab of its own.
pub fn open_beside(ctx: &egui::Context) {
    ctx.output_mut(|o| {
        for command in &mut o.commands {
            if let egui::OutputCommand::OpenUrl(url) = command {
                url.new_tab = true;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_link_never_opens_in_the_editors_own_tab() {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.ctx().open_url(egui::OpenUrl::same_tab("https://example.com/same"));
            ui.ctx().open_url(egui::OpenUrl::new_tab("https://example.com/new"));
            super::open_beside(ui.ctx());
        });
        // The font atlas the pass made is not painted here.
        out.textures_delta.clear();
        let opened: Vec<(String, bool)> = out
            .platform_output
            .commands
            .iter()
            .filter_map(|c| match c {
                egui::OutputCommand::OpenUrl(u) => Some((u.url.clone(), u.new_tab)),
                _ => None,
            })
            .collect();
        assert_eq!(opened, vec![("https://example.com/same".to_string(), true), ("https://example.com/new".to_string(), true)]);
    }
}
