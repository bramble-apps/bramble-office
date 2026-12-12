//! Crash protection in Values (the suite's shared part: kn_ui::recovery): the spreadsheet with
//! unsaved changes has a recovery copy, written a moment after editing stops; a Values that
//! didn't close has its spreadsheets opened again at the next launch (one a window); an error
//! inside a frame doesn't close the window.

use kn_ui::recovery as rec;

use crate::app::{App, ExcelMode};

const APP: &str = "values";

#[derive(Default)]
pub struct State {
    ticker: rec::Ticker,
}

fn on(app: &App) -> bool {
    rec::enabled(APP, app.automated)
}

/// Each frame: the spreadsheet's copy when due.
pub fn tick(app: &mut App, ctx: &egui::Context) {
    if !on(app) {
        return;
    }
    let dirty = app.wb.as_ref().is_some_and(|w| w.doc.dirty);
    if app.recovery.ticker.due(APP, ctx, app.version, dirty) {
        write(app);
    }
}

/// Write the spreadsheet's copy now.
pub fn write(app: &mut App) {
    if !on(app) {
        return;
    }
    let name = app.title();
    let excel = app.excel.as_ref().map(|x| (x.path.clone(), x.compat));
    let Some(wb) = app.wb.as_mut() else { return };
    if !wb.doc.dirty {
        return;
    }
    let path = excel.as_ref().map(|x| x.0.clone()).filter(|p| !p.as_os_str().is_empty()).or_else(|| wb.doc.path.clone());
    let session = wb.doc.session;
    let snap = wb.doc.snapshot();
    let extra = [("excel", u8::from(excel.is_some()).to_string()), ("compat", u8::from(excel.is_some_and(|x| x.1)).to_string())];
    rec::write(APP, session, "numbers", &name, path.as_deref(), &extra, move |p| snap.write(p).is_ok());
}

/// The spreadsheet saved: its copy goes.
pub fn saved(app: &App) {
    if let Some(wb) = app.wb.as_ref() {
        rec::discard(APP, wb.doc.session);
    }
}

/// Values closing normally: this run's copies go.
pub fn on_exit(app: &App) {
    if on(app) {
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
    rec::test_panic(APP, app.wb.as_ref().is_some_and(|w| w.doc.dirty));
}

/// At launch, in a window opened without a file: a spreadsheet a Values that didn't close left
/// unsaved, opened again here (unsaved, as it was); with more of them, another window takes
/// the next.
pub fn restore(app: &mut App, files_given: bool) {
    if !on(app) || files_given {
        return;
    }
    let mut found = rec::stale(APP, "values", "numbers").into_iter();
    let Some(f) = found.next() else { return };
    let more: Vec<rec::Found> = found.collect();
    let any_more = !more.is_empty();
    for m in more {
        rec::release(m);
    }
    let read = crate::app::read_file(&f.copy);
    let Ok(wb) = read.opened else {
        rec::release(f);
        return;
    };
    app.load(wb);
    let excel = f.extra.get("excel").map(String::as_str) == Some("1");
    let compat = f.extra.get("compat").map(String::as_str) == Some("1");
    if let Some(w) = app.wb.as_mut() {
        w.doc.dirty = true;
        w.doc.path = None;
        match (&f.path, excel) {
            (Some(p), true) => {
                app.excel = Some(ExcelMode { path: p.clone(), compat, extras: Default::default(), by_sheet: Default::default() });
                app.untitled_name = p.file_stem().map(|n| n.to_string_lossy().into_owned());
            }
            (Some(p), false) => {
                w.doc.path = Some(p.clone());
                app.untitled_name = None;
            }
            (None, _) => {
                app.untitled_name = Some(format!("{} (Recovered)", f.name.trim_end_matches(".numbers")));
            }
        }
        rec::adopt(APP, w.doc.session, &f);
    }
    app.templates.chooser = false;
    app.version += 1;
    app.notify(rec::recovered_notice("Values", 1));
    // the next one in a window of its own
    if any_more {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).spawn();
        }
    }
}
