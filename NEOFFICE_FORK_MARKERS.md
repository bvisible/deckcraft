# Neoffice fork markers

Map of **our** divergence from upstream (`storytold/deckcraft`) in this fork (`bvisible/deckcraft`, branch
`version-15`). Everything that can carry a comment carries a `//// Neoffice — …` marker in place:
`// //// Neoffice — …` in Rust (a bare `////` is an error for clippy), `# //// Neoffice — …` in TOML
and YAML, `<!-- //// Neoffice — … -->` in Markdown. This file holds the base of the divergence and
what cannot carry a comment.

At the next upstream merge, `grep -rn "////"` in the source plus this file give the complete
picture of what is ours and why.

- **Upstream**: `storytold/deckcraft`, branch `main`.
- **Base of the divergence**: `99f845c691382f9d6e38d224cd19b617ac49096d`, the tag `v0.20.0`, merged on 2026-12-01
  (before: `7cc73ab1895ed2e30c8afbcada20c70b9ea0a440`, the tag `v0.18.1`, merged on 2026-11-12; `ee39ff67816d0039143ec7c98ea604cefe0cd2e5`, the tag `v0.14.1`, merged on 2026-11-02; `b47195feec0f0fe4220d8943ad1c8add5dad8072`, the tag `v0.10.0`, merged on 2026-10-24; `fe510bdac68118f2c9a714e69d0ff572e3f9a0c7`,
  the tag `v0.9.0`, merged on 2026-10-22; and `688c7ef592c901ca4541c25e210c1b302e4dc066`, the tag `v0.6.1`, where `version-15` was cut on 2026-10-13).
  The v0.20.0 merge (274 upstream commits; the tag is a release commit off upstream's `main`, whose common ancestor with us is now
  `274ec864`: the tag only moves the workspace version from 0.19.0 to 0.20.0, which `Cargo.toml` marks): upstream opens PowerPoint 97-2003
  files (`.ppt`, `.pot`, `.pps`, new crate `crates/ppt`), decodes video in Rust (`craft-video`: H.264, HEVC, VP9, AV1; `crates/hevc` gone),
  reads WMF/EMF through `craft-metafile`, moved the PPTX reader and writer, OPC, CFB and DrawingML to craft-libs, hosts the craft-ui
  framework runtime in the window (`framework.rs`: Escape, Tab and the clipboard events, the quit path), says "Diagram" and "Decorative
  Text" where it said SmartArt and WordArt, and adds a desktop update check (`craft-update`, native only). 21 files conflicted:
  ours kept where it carries our behaviour (the bridge, the l10n calls, the hosted filters), upstream's code taken everywhere else; upstream's
  `ComboBox` calls moved from `craft_ui` to `egui` under our l10n calls. No command was added or removed (382 engine and interface
  commands before and after); `insert.smartArt`, `insert.wordArt`, the `smartArt.*` commands and three `format.text*` commands
  changed their labels (Diagram, Decorative Text), `format.font` takes `eastAsia` and `complexScript`, and `shape.merge` refuses a shape in a group.
  The v0.18.1 merge (287 upstream commits, one merge; the common ancestor with upstream's `main` is `2127bd1b`, whose tree is the tag's):
  upstream ships its own host bridge (`craft-web-host`, v0.16.0) and a page API (`window.deckcraft`, `craft-web-api`, v0.17.0), a Presenter View in a
  second browser window (v0.15), an About page in place of Account, and many bounded-input fixes. 12 files conflicted: ours kept
  (`apps/deckcraft-web/src/host.rs`, our `Services::host_save`), upstream's code taken everywhere else; see the sections below. No command
  was added or removed (329 engine commands before and after; `shape.fill`'s and `app.backstage`'s documentation changed).
  The v0.14.1 merge: upstream split `ui-egui`'s `lib.rs`, `ribbon.rs`, `dialogs.rs`, `canvas.rs`, `show.rs`, `backstage.rs` and
  `panes.rs` (now `panels/`) into modules, so our changes to them were carried to their new files by hand and by script
  (the marker lines are the proof); egui is 0.37 with upstream's forks of egui and winit.
  Move it at each upstream merge. The check works it out itself (the common ancestor with
  upstream's `main`), so this line is for the reader.

## What the fork adds

Four workflow files and the features below, all marked in place. The workflow files are new files that carry
their own `//// Neoffice — added file` header.

- `.github/workflows/neoffice-web.yml`: builds the browser version on a GitHub runner, started by
  hand, with the packaging script upstream's own release job runs. Upstream's workflows are
  disabled on this fork, because they need upstream's signing secrets.
- `.github/workflows/neoffice-markers.yml`: fails a push to `version-15` when a change to
  upstream's code since the common ancestor carries no marker.
- `.github/workflows/neoffice-ci.yml`: runs upstream's own quality gate, `cargo xtask ci`, on a
  GitHub runner (by hand, or on a push that touches code), because the maintainer's Mac has too
  little disk to run it for every change.
- `.github/workflows/neoffice-nora-catalogue.yml`: exports, by hand at the revision the Suite pins, the editor's
  command list (`list_commands` of `deckcraft-cli mcp`) and the Nora pane's verdict on each, for the catalogue Nora
  reads on the Neoffice server.
- **The host bridge of the browser build** (new file `apps/deckcraft-web/src/host.rs`; marked changes
  in `apps/deckcraft-web/src/web.rs`, `apps/deckcraft-web/src/main.rs`, the web-sys features of
  `apps/deckcraft-web/Cargo.toml`, `crates/ui-egui/src/services.rs` (and `app/files.rs` for Save) and `crates/engine/src/lib.rs`,
  `crates/engine/src/cmd/file.rs`, with a test in `crates/engine/src/tests.rs`): the `postMessage`
  contract of a page that frames the editor (`?host=parent`, same origin), the one upstream's
  GridCraft and PdfCraft already use, so one host page (the Drive of the Suite, NeoDesk's window)
  drives every Craft editor: `deckcraft:ready`, `deckcraft:open` (a file to edit), `deckcraft:save`
  (every file the editor would download), `deckcraft:dirty` and `deckcraft:failed`, plus
  `deckcraft:saved` (`ok: false` marks the presentation unsaved again and says why: ours, upstream's
  bridges have no answer to a save) and `?author=` (the name that signs comments, `Prefs::author`).
  Upstream's DeckCraft has no such bridge, neither in v0.6.1 nor in `main`. Without `?host=parent`
  the editor behaves as before. The editor side of it is two small additions to upstream's code:
  `Services::host_save`, a hook that Save and Save As use in place of `download` (in `save_as_dialog`),
  and `DocState::opened_from`, the name of the file a presentation was opened from
  (`file.openBytes` sets it).
  - **Save and Save As write PowerPoint files.** A presentation opened from `x.pptx`, `x.potx` or
    `x.ppsx` goes back to the page as a PowerPoint file under the same name, a template as a template and
    a show as a show (the engine writes their own content types since v0.8); one opened from
    `x.deckcraft` stays a `.deckcraft`; one made in the editor is `<title>.pptx`. (Without the bridge
    the web build downloads `<title>.deckcraft`, DeckCraft's own zip, whatever was opened.) In host mode
    the File tab's Save As offers the page's format only (`save_as_types` in `backstage.rs`): the page keeps one
    file, and another type would reach it under another name, a second document beside the one the editor holds
    and marks saved. Copies in other formats are the Export page's.
  - **A file the page sent that can't be opened is said back** (`deckcraft:failed {error}`, the message the contract
    has for an editor that couldn't start): no bytes to read, a name that isn't a presentation's (it is not inserted
    into the presentation the editor has), or a file the editor can't read. The editor stays on what it had.
  - **PowerPoint 97-2003 files** (since the v0.20.0 merge): the page may send a `.ppt`, `.pot` or `.pps`, which upstream's
    `crates/ppt` reads; the editor does not write them, so Save hands the presentation back as `<title>.pptx`, a new file, never other
    bytes under the old file's name (`save_target`, test `a_powerpoint_97_file_goes_back_as_a_pptx_never_under_its_own_name`). The Drive
    of the Suite lists only `.pptx` for this editor today; to open `.ppt` there it has to list it as an import (its `save_as` is then the `.pptx`).
  - In host mode the editor starts on a blank presentation (what `?blank` opens), not on the sample
    deck, and the blank one makes way when a file opened from bytes (the page's) is there.
  - The page's file (`deckcraft:open`) waits in the bridge and opens at the start of the next frame through
    `SlideApp::open_or_insert_bytes`, as a file dropped on the window does. Since v0.8 upstream's `Inbox` carries
    `InboxEvent`s matched to a request the editor began (`begin_external_file`), which a message from the page
    has none of.
  - The interface is English only (DeckCraft has no string catalog yet, see
    `docs/localization-parity.md`), so the status line "Couldn't save {name}: {error}" has no French.
    Its French, for when there is a catalog: "Impossible d'enregistrer {name} : {error}".
  - **Upstream shipped its own bridge in v0.16.0 and ours stays** (`craft-web-host`, `apps/deckcraft-web/src/host.rs` there, `?host=parent`,
    `Services::host_save` with `(name, bytes, save_as)`, `SlideApp::save_to_host`, `open_from_host`, `start_for_host`). Ours keeps what theirs has no
    answer for: `deckcraft:saved` (a save the page refused never reads as saved), the page's file id for Nora, the PowerPoint save of a presentation made in the
    editor (`<title>.pptx`; upstream's is `.deckcraft`), Save As offering the page's format only, and the refusal to open, create or close a presentation.
    So the file `host.rs` is ours (the merge took our side whole), `Services::host_save` and `HostSaveFn` keep our signature (the presentation, so the
    page's rules for the name and format stay in the bridge), and upstream's `save_to_host` is removed with the branches that called it (`save`, `save_as_dialog`,
    `run`'s `file.save`). `open_from_host`, `start_for_host` and `host_start` stay as upstream has them, unused by us. Upstream's `host_save_tests.rs` is not
    built (`lib.rs`; the file is as upstream has it: it tests its own hook); two of its `backstage/tests.rs` tests were adapted to ours. `craft-web-host`
    stays in `apps/deckcraft-web/Cargo.toml`, unused. Drop all of this when upstream's bridge keeps those answers.
  - **The page API is off in a hosted editor** (`window.deckcraft`, `apps/deckcraft-web/src/api.rs`, upstream's, v0.17.0): a control channel over the
    whole editor (the control protocol's `app.open` opens a presentation without `run`, `app.quit` closes the window, `ui.key` and `ui.dialog.open` act as the
    person would). `web.rs` does not install it when the bridge is there or Nora is connected (`host::page_api_allowed`), and `control::handle` refuses
    every request while `host_owns_documents` is set (`HOSTED_CONTROL_MESSAGE`), whoever queued it (tests: `control_is_refused_when_a_page_hosts_the_editor`
    in `crates/ui-egui/src/tests.rs`, `the_page_api_is_installed_only_without_a_host` in `host.rs`). Without a host it is upstream's.
  - **The Presenter View window is not the framed page** (`presenter::token`, upstream's popup of v0.15: the same address with `#deckcraft-presenter=<token>`):
    `web.rs` gives it neither the bridge nor Nora's pane nor the page API (it builds `presenter::Popup` and nothing else). In a browser the display count is
    unknown, so a show opens it as upstream does.

- **No Discord link in the About dialog nor in the File tab** (`crates/ui-egui/src/dialogs/about.rs`, the About dialog;
  `crates/ui-egui/src/backstage/files.rs`, its Home page, which is also the start screen, and `backstage/info.rs`, its About page (upstream's, since v0.15, in place
  of Account: the user-information note that our hosted build had there went with it)): the links to
  upstream's community are not shown, for everyone who uses this build. The MCP server's instructions and
  the `app.links` command list the project's addresses for agents, and stay as upstream has them. Since 2026-12-01 no
  link to upstream at all: the About dialog has no `getartcraft.com/apps/deckcraft` and no "Source on GitHub", and the
  File tab's About page no Credits (upstream's contributors and models) and no "Source on GitHub" (a tester clicked it in
  the Drive: egui opens a link in the same tab, GitHub refuses to be framed, and the browser's error replaced the editor,
  unsaved work with it). The licence line stays. Tests in `backstage/tests.rs` (marked).

- **No link opens in the editor's place** (2026-12-01; new file `apps/deckcraft-web/src/links.rs`, called at the end of
  `WebShell::ui`): egui's hyperlinks open in the same tab unless a modifier key is held; every link a pass opens now goes
  to a tab of its own.

- **A hosting page opens the presentations** (`Services::host_owns_documents`, set by `apps/deckcraft-web/src/web.rs` after
  the editor's own blank start, so only when a page frames the editor with `?host=parent`): the editor does not bring another presentation in beside
  the page's, close it or show its start screen. `file.new`, `file.close`, `file.open`, `file.openBytes`, `file.adopt`,
  `file.recovery.open`, `app.openDialog`, `app.home`, `app.closePresentation`, `view.newWindow` and `window.next`
  (`hidden_from_a_host`; the View tab does not offer New Window: the page's presentation is the only one, in the only window the page gave it), and
  `app.backstage` asked for Home, New or Open (`backstage_leaves_the_page`), are refused with a status message (`run` in
  `crates/ui-egui/src/app/commands.rs`; `hidden_from_a_host` is in `lib.rs`); so is `close_presentation`, which Cmd+W, the File menu and the File tab call without
  `run`, and so are the engine's own shortcuts for them (Cmd+N, and Cmd+W while a freeform shape is drawn), which
  `Session::key` runs without `run` (`host_keeps_the_key`). The File tab (upstream's backstage since v0.8, `crates/ui-egui/src/backstage.rs`) opens on Info, never on Home,
  New or Open (`open_backstage`), and its side menu has no Home, New, Open nor Close (`entries_for`); its Home page,
  the start screen while the page's file has not arrived, only says that the page gives the presentation, and Save As
  says Save, not Download. The Quick Access Toolbar (upstream's since v0.8, `qat.rs`, which has Home by default) leaves
  out Home, New and Open, in the bar and in its Customize menu, without changing the person's toolbar. The command
  palette does not list them (`menus.rs`). A presentation dropped on the editor is not taken (`opens_as_presentation`,
  asked by `apps/deckcraft-web/src/web.rs`, which cancels the request it began; since the v0.20.0 merge it names `.ppt`, `.pot` and `.pps` too,
  which upstream now opens). The file the page hands over opens
  without `run` (see the bridge). Six tests in `crates/ui-egui/src/tests.rs` and one in `apps/deckcraft-web/src/host.rs`; since the v0.18.1 merge a sweep
  (`no_command_opens_creates_or_closes_a_presentation_in_an_editor_a_page_hosts`) runs every command of the engine and of the interface in a hosted editor and
  checks that the page's presentation stays the only one, in one window, and that the File tab never lands on Home, New or Open: a command that upstream adds
  later and that brings a presentation in without being named in `hidden_from_a_host` fails there.
  Reuse Slides and Compare (v0.14.1's commands that read another file) need no refusal: without a file picker (the browser) they say
  "needs the desktop app" and open no document (a test says so). The words are English only, like the rest of the interface. Every other build behaves as before.

- **The account button of the title bar** (new file `crates/ui-egui/src/account.rs`, with its tests; one marked line in
  `lib.rs` and one in `ribbon/title_bar.rs`): at the right end of the title bar, the button WordCraft has there, so
  the four editors show the person the same way: a round badge in the accent colour, a square of the bar's control
  height (26, the Present button's), with up to two initials (the first letters of the words of `Prefs::author`, the
  name a hosting page passes as `?author=`), and the name, nothing else, as the hover text. The initials take, of
  white and the theme's dark, the one that reads better on the accent, at least 4.5:1 (a test checks it): the title
  bar's own colour on the dark theme (5:1; white, the theme's colour for text on the accent, reads at 3:1 there),
  black on the light theme (5.4:1; white 3.9:1, and none of the theme's greys reaches 4.5:1 on its orange). It shows
  only when a name is known: not while the name is blank or the engine's placeholder ("Presenter"). No new text.

- **The Nora assistant pane** (new files `crates/ui-egui/src/nora_pane.rs` and `crates/ui-egui/src/neoffice_i18n.rs`, with
  their tests, `apps/deckcraft-web/src/web/nora.rs` and `apps/deckcraft-web/src/nora_origin.rs`; marked changes in the workspace `Cargo.toml`,
  `crates/ui-egui/Cargo.toml`, `crates/ui-egui/src/lib.rs`, `services.rs`, `state.rs`, `app.rs` and `app/commands.rs` (the modules, `Services::nora_http` and `nora_inbox`,
  `UiState::nora_pane`, the `ui.nora` command, the pane in the layout, `SlideApp::nora`), `crates/ui-egui/src/dialogs.rs`
  (Preferences › Assistant), the web-sys features of `apps/deckcraft-web/Cargo.toml`, `apps/deckcraft-web/src/web.rs` and
  `apps/deckcraft-web/src/main.rs`): Neoffice's assistant, the chat at the right of the window that NeoWrite (WordCraft)
  has, so that the same Nora works in every editor. It is built on `craft-nora` and `craft-nora-ui` from Neoffice's
  craft-libs fork, at the revision `Cargo.toml` names (not always WordCraft's); to follow a newer one, move it there.
  - **When it shows.** Off by default. Preferences › Assistant, or `ui.nora` (`on`, or WordCraft's `value`; without
    either it toggles; listed as "Nora" in the command palette), turns it on, and the desktop app keeps the setting
    (`noraPane` in `ui.json`). The browser build keeps no setting, so it opens the pane itself when the page asks for Nora
    (`?nora`, read by name with `URLSearchParams`) or makes Nora's calls itself (`window.deckcraftNoraCall(path, body)` on
    the page or its same-origin parent, as Neodesk does). Outermost at the right, in every view, not on the start screen
    nor in a slide show.
  - **Where the calls go** (`nora_origin.rs`, tested natively; the rule is common to Neoffice's editors): `?nora` is the
    page's own origin; `?nora=<origin>` is taken only when it is the page's own origin, or when the page and that origin
    are both loopback (`127.0.0.1`, `localhost`, `[::1]`, for the workshop's stand-in server); any other origin only from
    `window.deckcraftNora.origin`, which the hosting page sets. The page's credentials (a Frappe page's CSRF token,
    `window.deckcraftNora.headers`) go only with calls to its own origin. A link can't send the person's conversation,
    what Nora reads of the presentation or the pictures of its slides to a server it names.
  - **The connection is the host's.** The pane never opens one: the host makes the calls with its own session
    (`Services::nora_http`) and delivers the answers (`Services::nora_inbox`). Without one the pane says that Nora isn't
    available and offers no text box.
  - **Nora's actions are DeckCraft's commands,** played through `SlideApp::run`, the surface the MCP tools use. Observe:
    every slide's title and text in order (`Slide 2 (current): …`, a table row by row, the notes), the slide count, the
    current slide, the words, the selection and its formatting, the text cut at 50,000 characters. Execute and Batch:
    the commands by id, except those of files and of the application (`file.`, `app.`), of the interface (`ui.`, every
    command of `UI_COMMANDS`: views, panes, zoom, ribbon, dark mode), the slide show (`show.fromStart`,
    `show.fromCurrent`), the switch to another presentation (`window.`), the person's undo history (`edit.undo`,
    `edit.redo`: a batch that undoes would take back their work, and the pane's Undo theirs as Nora's), their clipboard
    (`edit.copy`, `edit.cut`, `edit.paste` with `edit.pasteText`: every open presentation shares it) and media playback, which decodes a file's audio or video (`media.play`, `media.seek`,
    `media.toggle`, `media.posterFrame`) or stops it on the person's screen (`media.pause`, `media.stop`, `media.gifPlay`), and except any command with a parameter naming a file (`path`, `file`,
    `filename`, `folder`, `directory`…, at any depth; `dir` is a direction in DeckCraft). The prefixes also refuse
    upstream's `edit.pasteSpecial` (the clipboard) and `view.notesMaster` (under the interface's `view.notes`); the Slide and
    Handout Masters stay Nora's. SelectText: the n-th occurrence
    on the current slide (its shapes in order, a table cell by cell, then its notes), through `text.edit` and
    `text.select`. TypeText: into the text being edited, else into the one selected shape that holds text (its text
    replaced, as typing does), else into the slide's empty body or content placeholder (one that holds text, not a picture,
    chart or table), else into a new text box below
    the title, at the top of the tallest strip of the slide nothing covers (its shapes, and the graphics its layout and
    master draw), across the middle where no strip has room (`insert.textBox`, then `text.insert`), with AutoCorrect and
    smart quotes off while Nora types. RenderPage: `file.render` of that slide number. Save: `file.save`, so a
    presentation without a file goes through the app's Save As (the hosting page, a dialog, a download). Nora's actions
    wait, in their order, while the pointer drags something on the slide (moving, resizing, or a tool's drag: drawing a
    shape, a text box, ink or a freeform, selecting text, a guide), a slide in the thumbnails or the sorter, a whole
    section in the sorter or an object's row in the Selection pane (the last two are upstream's since v0.8), and, when they
    change the presentation or open something on the person's screen (Save, Print), while the File tab (or the start
    screen) or a slide show covers the slides; her reads (the presentation, a slide's picture, its PDF or file for an
    e-mail) go on. The conversation goes on meanwhile, its clock and its reads (`nora_pane::keep_up`, called by `lib.rs`
    when the pane is on but not drawn), and the actions play in their order once the person is back, except one that
    waited more than a minute (Nora has asked again by then) or for another presentation than the active one: Nora is
    told it was not done.
  - **A failed action leaves the presentation as it was:** its document, selection and undo history (the redo steps
    included) go back to a snapshot taken before it. **Undo** (the pane's button) takes back Nora's last change whole,
    counting the undo steps it left even when the history is full, and refuses when the presentation changed after it
    (it would otherwise take back the person's own work). An action that changed nothing (a read, a move to another
    slide) answers `"changed": false` and leaves nothing to undo, which newer craft-nora revisions read; a batch's list
    of results can't carry the mark.
  - **A tab left in the background** runs no frame, so nothing Nora asks meanwhile is played: an action that waited in
    the page is refused when the page comes back, never played late, and so is the rest of that turn (craft-nora). For
    that the pane ticks its session first (`drive`), then hands it the answers the host delivered (craft-libs ed1cb40,
    1f01bcc, as GridCraft does). Once the turn is over the pane says the tab was in the background and offers Resume
    (`resume_words`), which sends the request again on the click only. DeckCraft carries the answers to Nora's cards, so
    `cards_unanswered` stays unset. From craft-libs 620d408 the server addresses each action to the conversation and the Drive file of its turn,
    and the pane refuses one addressed to another (a second editor open, with its own conversation); a reply that says
    done after its change was refused is replaced or followed by the pane's own sentence (`correction_words`), in the
    person's language.
  - **The words** (the pane, its Preferences switch, Undo's two refusals, the resume sentence and button, the two
    correction sentences) are in French, German, Italian or Spanish when the
    hosting page names one, or the system or the browser prefers one of them (`DECKCRAFT_LANGUAGE` first, then the page's
    `?lang=` or `?locale=`, then `sys-locale`), English otherwise: the language of the interface (see below). DeckCraft has
    no catalog, so they live in Neoffice's own table, `neoffice_i18n.rs`; French reuses the wording of WordCraft's Nora
    pane. The rest of the Preferences dialog stays English. Errors that come from the engine are its own, in English.
    Since v0.8 the Preferences dialog has Cancel, which puts back what it opened with: the Nora switch is in that snapshot
    (`preferences_snapshot`, `restore_preferences`).
  - **The pane of 2026-11-05** (craft-libs `7bc770d`, `Cargo.toml` and `Cargo.lock`; `nora_pane.rs`, `neoffice_i18n.rs`,
    `app.rs`, `services.rs`, `apps/deckcraft-web/src/web/nora.rs`): the pane is redone in the Neoffice design system, the
    same in every editor and in NeoMail (paper, ink, Karla and Forum, Lucide icons, Nora's sphere), and draws its own
    head, with a new-conversation button and a close button (`NoraPanel::closable`, `take_close_request`), so the
    frame of the side panel has no fill and no margin and the title row of DeckCraft's task panes is gone; the pane no
    longer takes DeckCraft's colours (`style` is removed). What she is doing is said in words under the conversation
    (`activity_words`: thinking, reading, editing the presentation, finishing up), an empty page greets and offers three
    ready requests (`pane_words`), and Undo is a button under the change she made. A microphone dictates a request where the
    browser can record and the hosting page says it carries the recording to the server: `window.deckcraftNoraDictation
    = true` becomes `Services::nora_dictation` (`voice_words`, and the interface's language goes to the session with
    `set_language`); natively it is never offered. Her clock runs while the window is hidden (`nora_pane::pump_hidden`,
    called from `SlideApp::logic` when the pane is on, the session busy and the viewport hidden; a frame drawn, or the
    File tab or a slide show, keeps the pumps it had). The new words are in `neoffice_i18n.rs`, in the four languages
    (Close and Cancel are the interface's own).

- **The interface in the person's language** (from 2026-10-24; `crates/ui-egui/src/neoffice_i18n.rs`, `l10n`, and its
  tables, new files under `crates/ui-egui/src/neoffice_i18n/`: `interface_keys.rs` and one table each for French,
  German, Italian and Spanish, made by Haiku from the English with PowerPoint's own words): DeckCraft has no string
  catalog, upstream's `main` included (`docs/localization-parity.md`), so its ribbon (tabs, buttons, menus, tooltips),
  File tab (side menu, pages), status bar and Quick Access Toolbar are drawn through `l10n(english)`, which returns the
  English itself when the language has no entry. The calls are marked `//// Neoffice — in the person's language
  (l10n)` where they are made: inside the widgets of `widgets.rs` (`big_button_ex`, `small_button_ex`, `check_item`,
  `icon_toggle`, `color_split`, `section`, `drop_button`), the side-menu and page helpers of `backstage.rs`, the
  status bar's helpers, and around the literals of `ribbon.rs`, `backstage.rs`, `status.rs` and `qat.rs` (buttons,
  labels, tooltips, menus, check boxes, hints), and, from the second pass the same day, of the dialogs (`dialogs.rs`:
  titles, `field`, `check`, `text_row`, buttons, save prompts), the panes (`panes.rs`, `selpane.rs`, `fillui.rs`), the
  slide show (`show.rs`), the canvas, thumbnail and sorter menus (`canvas.rs`, `menus.rs`, `thumbs.rs`, `sorter.rs`),
  the command palette (`menus.rs::palette_items`, which still finds a command by its English name and its id), `opening.rs`, `doc_window.rs`, the toasts and status messages
  (`lib.rs::fresh_status` when shown, `notify`, through `l10n_owned`; `status` keeps the English that `inspect` reports) and the Print page (its PDF sentence, the range example, the
  paper names), with the choices of their lists and combo boxes, the items of the menus built from a list (the canvas's Cut, Copy, Paste, the ribbon's drop-downs, the transition sounds, Merge Shapes, the artistic effects) and the colour picker's words. Ids stay English (`app.ui.tab`, QAT entries, `Page::label` as keys).
  The language: `DECKCRAFT_LANGUAGE`, then the one the hosting page names (`?lang=`, else `?locale=`, which the Drive
  of the Suite sets to the person's language, read by `apps/deckcraft-web/src/web.rs`), then the system's or the
  browser's; English otherwise. Tests speak English unless they ask (`speak_in_tests`). Still English: the engine's
  messages, and words made at run time from data (a theme's or a layout's name).
  Since the v0.20.0 merge upstream says "Diagram" and "Decorative Text" where it said SmartArt and WordArt: those nine keys were renamed in
  place (`interface_keys.rs` and the four tables, words made by Haiku), and the new words were added at the end (the Diagram Design tab,
  Preferences' "Interface size:", the pictures of every slide in Save As, the prompts of empty placeholders). The thumbnail menu's Hide
  Slide and Show Slide go through `l10n` too.
  - **The prompts of empty placeholders** ("Click to add title", "Click to add text"…, `PhType::prompt` in `crates/model`) are drawn by the
    renderer, below the interface: `crates/render/src/lib.rs` has a hook (`set_prompt_words`, `prompt_words`, used by `text_draw.rs`) that
    `neoffice_i18n::install_prompt_words` fills with `l10n`, called by the browser build only (`apps/deckcraft-web/src/web.rs`). Without it, as in
    upstream's builds, the desktop app, the CLI and every test, the model's English stays. Drop it when upstream translates its prompts.
  Drop the tables when upstream ships a catalog; its entries win, ours fill its gaps, as GridCraft's `i18n/neoffice.rs`.

- **More of the interface in the person's language** (2026-12-01, after a tester's tour): the File tab's square buttons and
  side lists (`square_button`, `place_row` in `backstage/files.rs`: Export's Create PDF Document, Create Handouts, Change
  File Type, Create PDF; Info's Check for Issues and Revert), the proofing language's name in the status bar and the
  Language dialog (`display_lang_name` in `canvas/squiggles.rs`: « Anglais (États-Unis) », not upstream's own-language
  names), the built-in layouts' names (`ribbon/home.rs`, `panels/thumbs.rs`, `canvas/context_menu.rs`), the missing-fonts
  notice in whole sentences (`toast.rs`) and a save the hosting page refused (`could_not_save` in
  `apps/deckcraft-web/src/host.rs`: « Impossible d'enregistrer … », as NeoDoc, NeoGrille and NeoPDF say it). 47 keys
  added at the end of `interface_keys.rs` and the four tables (Haiku); a test in `neoffice_i18n.rs`.

- **A ribbon too narrow for a tab folds its small buttons to icons** (from 2026-10-24; `widgets.rs`, `set_folded`,
  `small_button_drawn`, `small_button_tip`, and `ribbon.rs::show`): upstream's v0.14.1 reaches a group at the right of a too-wide tab
  by scrolling the ribbon (edge chevrons), which is needed sooner with the longer words of French or German. `ribbon::show` measures each
  tab unfolded (per tab and language; the width it needs is the one it has when it overflows on two frames in a row, because upstream's
  galleries take a frame to give way to the groups after them) and, while that width does not fit, draws its small buttons with their icon only,
  as PowerPoint does on a narrow window; the label stays the button's accessible name and becomes its tooltip, unless
  the caller gives its own (`small_button_tip`). Only the ribbon's layer folds; the menus its buttons open keep their
  words. A tab still too wide folded is reached by upstream's scrolling and chevrons (our own sideways scroll was dropped at the v0.14.1 merge). Drop it when upstream collapses its groups.

- **The browser build reads its address's flags by name** (`apps/deckcraft-web/src/web.rs`, `has_param`, with
  `URLSearchParams` as `host.rs` reads its own): upstream looked for `webgl`, `blank` and `show` anywhere in the address's
  text, so a host name (`?nora=https://showroom…`) or a name the page passes (`?author=`) started the slide show over the
  editor. Upstream reads them by name since v0.16 (`query_has`, `query_param`); ours stays in `web.rs` (`has_param`, `param`, which also trims
  and drops an empty value) and upstream's two helpers are not carried. Drop ours, and take theirs, when it is convenient.

- **The interface's Latin font comes before its Japanese one** (`crates/ui-egui/src/theme.rs`, `font_definitions`, which
  `install_fonts` uses since v0.8, with a test): Inter when craft-fonts has it, else egui's Ubuntu Light, then BIZ
  UDPGothic and Noto Sans Arabic for their scripts. Upstream put the Japanese face first when craft-fonts has no Inter
  (this Mac's checkout has none); its dashes (U+2013, U+2014) are hairlines 0.05 em thick that vanish at interface sizes,
  so the em dash didn't show in Nora's pane nor in the Outline view. Builds with Inter, and builds without craft-fonts,
  looked as before. Upstream's v0.8 cures the same dashes another way (the Japanese face unhinted, with its own test);
  both stay: ours keeps Latin text in a Latin face.

- **(gone) `slide.hide` and `slide.layout` refuse an index that is no slide**: upstream's v0.14.1 refuses it in these two as well
  (`opt_usize_param`), so our `existing_slide` and its test were dropped at that merge.

- **The browser build has the presentation fonts** (`.github/workflows/neoffice-web.yml`, `crates/fonts/build.rs`, from
  2026-10-22): the web build checks out craft-fonts at the commit upstream's CI and release pin (`37827adc` since the v0.14.1 merge, before:
  `43913056`) and sets
  `CRAFT_FONTS_DIR` (with `CRAFT_FONTS_REQUIRED`), as upstream's release does; before, it drew every presentation in
  egui's Ubuntu Light, with no bold. What a wasm build embeds stays upstream's choice (Inter Regular and Bold, BIZ
  UDPGothic Regular), plus Inter Italic (one marked line in `build.rs`), so italics are not drawn upright. Adobe's
  families (Source Sans 3…) stay out, as upstream's AGENTS.md §1.1 has it: a file asking for Source Sans 3 draws in
  Inter (`fontdb::substitutes`). The zip carries the fonts' licences (`packaging/common.sh`).

- **Our product's name in our builds** (new file `crates/ui-egui/src/brand.rs`): `brand::name()` is
  `NEOFFICE_PRODUCT_NAME` when the build sets it (only the build step of `neoffice-web.yml`: `NeoPrés`), upstream's
  name otherwise, so upstream's builds and every test run are unchanged. DeckCraft has no string catalog, so the places
  that show the app's name call `brand::name()`, `brand::about()` or `brand::label()`: the title bar without a
  presentation (`ribbon.rs`), the About dialog and its title, the quit dialog's title, the Find dialog's "can't find"
  (`dialogs.rs`), the File tab's Home page (the start screen), its About page and its Print page (`backstage.rs`),
  the Help menu and the command palette (`menus.rs`), the Presenter View's title (`show.rs`), two status messages
  (`lib.rs`: a file it can't open, a format it can't export) and the page that failed to start
  (`apps/deckcraft-web/src/web.rs`); `crates/engine/src/cmd/file.rs`, below the interface, applies the same rule
  (`product_name`) to its "not a presentation … can read" and "password-protected" errors, and `cmd/format.rs` to
  `font.add`'s. The page title and the
  loading text are ours in `apps/deckcraft-web/index.html`. The `DeckCraft` theme, storage folders, `deckcraft:*`
  messages, `ai.storyteller.*`, the file format's generator, the licence line and the native app keep upstream's name.

- **A presentation open for reading only** (26.12.2026): the page that frames the editor sends `readOnly: true` with a file the person may only
  view, and the editor refuses every change; reading, finding, copying, zooming and exporting stay. Before, they could type, and nothing
  was kept. In the engine: `crates/engine/src/lib.rs` (`Session::view_only`) and `cmd.rs` (`VIEW_ONLY`, `CommandSpec::refused_for_reading`); upstream has no such state (its Reading View is a show). What an Undo would take back is refused, and what an input method types; a command that changed the presentation all the same is put back.
  In the window: `Hosted::view_only` of `apps/deckcraft-web/src/host.rs`, `ribbon.rs`, `app/commands.rs` (the sentence of the status bar). Tests: `crates/engine/src/tests.rs`, `host.rs`.
- **A ready request to file the presentation** with a customer or a project, last on Nora's empty page, only when the page named the file
  (`pane_words` of `crates/ui-egui/src/nora_pane.rs`, 26.12.2026).

## Files that cannot carry a comment

- `Cargo.lock`: the Nora pane's dependencies, `craft-nora` and `craft-nora-ui` from `bvisible/craft-libs` (git, at the revision the
  workspace `Cargo.toml` names) and `sys-locale` 0.3.2 (the person's preferred
  languages). Nothing else moved. At an upstream merge, take upstream's lock and let cargo add these back (at the v0.9.0
  merge they were added by hand, the three packages and their three lines under `deckcraft-ui-egui`, and checked by the
  CI's `--locked` builds; at the v0.10.0 merge git's own merge of the lock kept them, and gave upstream's lock plus
  these 33 lines, nothing else; at the v0.14.1 merge upstream's lock was taken and `cargo metadata` added the same packages back,
  with `craft-nora` and `craft-nora-ui` still at `4d7eea6` and no other change; at the v0.18.1 merge git merged the lock without a conflict: upstream's
  (`craft-audio`, `craft-web-api`, `craft-web-host`, the four codecs it moved to craft-libs gone) plus ours, `--locked` builds pass;
  at the v0.20.0 merge upstream's lock was taken and cargo added `craft-nora` and `craft-nora-ui` back at `ffba833`, nothing else; `9b86b0e` since 26.12.2026).
- `Cargo.lock`, security (v0.20.0 merge, 2026-12-01): `url` 2.5.8 → 2.5.9 (RUSTSEC-2026-0592, with `form_urlencoded` 1.2.3), by
  `cargo update -p url --precise 2.5.9`; `url` is in native builds only (egui-winit's `webbrowser`, craft-ui's platform crate), never in the
  browser build. `zip`: the browser build has only `zip` 9.1.0 (through `craft-deckcraft-format`, `craft-zip` and `craft-opc`), past the
  9.0.5 that fixes GHSA-m665-v7pm-7grj; upstream's own crates keep `zip` 3.0.0 as a dev-dependency (tests that build or rewrite packages:
  `deckcraft-engine`, `-format`, `-pptx`, `-cli`), which no build ships and which no 3.x release fixes (`cargo update -p zip` cannot reach 9),
  so it stays as upstream has it. `curve25519-dalek` is not in the graph.

## Upstream files left as they are

- `.github/workflows/nix.yml` and `.github/workflows/windows-arm64.yml` (upstream's, since v0.8): disabled on this fork
  through the API, like upstream's other workflows (they need upstream's signing, Nix's action, and a weekly Windows
  runner). `.github/dependabot.yml`: Dependabot's version updates do not run on a fork unless someone turns them on,
  which this fork does not do (they would open pull requests; this fork has one branch).
- The workflows v0.20.0 brought are disabled through the API right after the push of the merge: `notify-services.yml` (on every
  release event, which our `neoffice-web.yml` makes, it would call upstream's craft-common-actions to tell ArtCraft's services, with a
  secret this fork does not have), `nightly.yml`, `nightly-macos.yml` and `nightly-sign.yml` (upstream's nightly channel and its signing),
  and `lockfile.yml` (its `actions.lock` check). `.github/actionlint.yaml`, `actions.lock` and the nightly signing key and policy do nothing here.
- **Check for Updates… is not in the browser's command palette** (`crates/ui-egui/src/menus.rs`, `palette_items`): upstream's updater
  (`craft-update`, v0.20.0's update check of the desktop app) is not in a web build, where the command only said to reload the page.
  The desktop app keeps it.
- `.github/workflows/house-rules.yml` (upstream's, since v0.16): checks `AGENTS.md` and `CLAUDE.md` through craft-common-actions on a push to
  `main` or a pull request, neither of which this fork has, so it never runs here. Left as it is.
- `.github/workflows/sonarcloud.yml`, `sonar-project.properties` and `.coderabbit.yaml` (upstream's, since v0.10.0):
  SonarCloud's scan through `storytold/craft-common-actions` with upstream's project key and secrets, and CodeRabbit's
  review settings. The workflow is disabled on this fork through the API (it runs on upstream's `main` and on pull
  requests, neither of which this fork has); the two settings files do nothing without upstream's accounts.
