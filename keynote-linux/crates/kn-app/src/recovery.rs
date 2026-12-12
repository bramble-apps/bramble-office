//! Crash protection in Keydeck (the suite's shared part: kn_ui::recovery): each open
//! presentation with unsaved changes has a recovery copy, written a moment after editing stops;
//! a Keydeck that didn't close has its presentations opened again at the next launch; an error
//! inside a frame doesn't close the window.

use kn_model::Document;
use kn_ui::recovery as rec;

use crate::app::App;

const APP: &str = "keydeck";

#[derive(Default)]
pub struct State {
    ticker: rec::Ticker,
}

fn on() -> bool {
    rec::enabled(APP, std::env::var_os("KN_SNAP").is_some() || std::env::var_os("KN_CMD").is_some())
}

fn name_of(doc: &Document, untitled: Option<&String>) -> String {
    doc.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned()).or_else(|| untitled.cloned()).unwrap_or_else(|| "Untitled".into())
}

/// Each frame: the active presentation's copy when due.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    if !on() {
        return;
    }
    let dirty = app.doc.as_ref().is_some_and(|d| d.dirty);
    if app.recovery.ticker.due(APP, ctx, app.rev_counter, dirty) {
        write(app);
    }
}

/// Write the active presentation's copy now.
pub fn write(app: &mut App) {
    if !on() {
        return;
    }
    let untitled = app.fileops.untitled_name.clone();
    let Some(doc) = app.doc.as_mut() else { return };
    if !doc.dirty {
        return;
    }
    let name = name_of(doc, untitled.as_ref());
    let path = doc.path.clone();
    let session = doc.session;
    let snap = doc.snapshot();
    rec::write(APP, session, "key", &name, path.as_deref(), &[], move |p| snap.write(p).is_ok());
}

/// A tab about to be left: its pending copy written first.
pub fn flush(app: &mut App) {
    if app.recovery.ticker.take_pending() {
        write(app);
    }
}

pub fn discard(session: u64) {
    rec::discard(APP, session);
}

/// Keydeck closing normally: this run's copies go.
pub fn on_exit() {
    if on() {
        rec::discard_all(APP);
    }
}

/// An error caught inside a frame: the copy written at once, a word to the user.
pub fn after_error(app: &mut App) {
    let first = app.recovery.ticker.error();
    write(app);
    if first {
        app.notify(rec::ERROR_NOTICE);
    }
}

pub fn test_panic(app: &App) {
    rec::test_panic(APP, app.doc.as_ref().is_some_and(|d| d.dirty));
}

/// At launch: presentations a Keydeck that didn't close left unsaved, each opened again in a
/// tab, unsaved (its own file kept when it was a Keydeck file, else "(Recovered)").
pub fn restore(app: &mut App) {
    if !on() {
        return;
    }
    let found = rec::stale(APP, "keydeck", "key");
    let mut n = 0;
    for f in &found {
        let Ok(mut doc) = Document::open(&f.copy) else { continue };
        let keep = f.path.as_ref().filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("key")));
        doc.path = keep.cloned();
        doc.dirty = true;
        let session = doc.session;
        app.make_room();
        app.set_document(doc);
        if keep.is_none() {
            app.fileops.untitled_name = Some(format!("{} (Recovered)", f.name.trim_end_matches(".key")));
        }
        rec::adopt(APP, session, f);
        n += 1;
    }
    if n > 0 {
        app.notify(rec::recovered_notice("Keydeck", n));
    }
}
