//! Edit > Spelling and Grammar: the Problems pane (Grammar and Readability sides). Every
//! issue in the body, in order: misspelled words (kn-ui's spell checker, shared with Keydeck)
//! and, with Check Grammar While Typing on, Harper's grammar and style issues (grammar.rs).
//! Previous / Next walk them, selecting each in the text; Change applies a suggestion,
//! Ignore / Learn / Ignore Rule drop it.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use egui::RichText;
use kn_ui::theme;

use crate::app::{App, Cursor, Owner};

/// One issue of the document: its stored bytes in the body.
#[derive(Clone, Debug)]
pub struct Found {
    pub a: usize,
    pub b: usize,
    pub word: String,
    /// Harper's kind ("Spelling" for a misspelled word): the Problems pane's groups and colours.
    pub kind: &'static str,
    /// The words around it in its paragraph (the card's excerpt).
    pub before: String,
    pub after: String,
    /// "Spelling", or the rule's name for people.
    pub title: String,
    pub message: String,
    /// (label, replacement over a..b as stored bytes, text).
    pub fixes: Vec<(String, usize, usize, String)>,
    /// Harper's rule and the ignore key (None: a misspelled word).
    pub rule: Option<(String, u64)>,
}

/// The window's state. `at`, `word`, `guesses`, `pick` and `done` describe the current issue
/// (the Flutter front end's dialog reads them, dlgapi.rs).
#[derive(Clone, Default)]
pub struct Spelling {
    pub at: Option<(usize, usize)>,
    pub word: String,
    pub guesses: Vec<String>,
    pub pick: usize,
    pub done: bool,
    pub list: Vec<Found>,
    pub cur: usize,
    /// What the list was made from: (text version, grammar answers, learned words, settings,
    /// readability side and its hidden kinds).
    made: (u64, u64, u64, bool, bool, String),
    /// The Readability side's counts (None on the Grammar side).
    pub report: Option<crate::readability::Report>,
    /// Spelling and grammar problems (the Readability side's "writing issues").
    pub writing: usize,
    /// Paragraphs Harper is still reading.
    pub pending: usize,
    /// Made for the Problems pane (the Flutter front end's inspector), not Edit > Spelling and
    /// Grammar's window: it goes when the pane closes, and the window doesn't show it.
    pub pane: bool,
}

impl Spelling {
    /// The Problems pane's list (the Flutter front end's inspector).
    pub fn for_pane() -> Spelling {
        Spelling { pane: true, ..Default::default() }
    }
}

thread_local! {
    /// Misspelled words of a paragraph's text (by hash): the list is made again on each edit.
    static SPELL: std::cell::RefCell<HashMap<u64, Vec<(usize, usize)>>> = std::cell::RefCell::new(HashMap::new());
}

/// Edit > Spelling and Grammar > Show Spelling and Grammar / Check Document Now.
pub fn open(app: &mut App) {
    app.spelling = Some(Spelling::default());
    refresh(app);
    find_next(app);
}

/// Is the pane on its Readability side (the page shows its highlights then)?
pub fn readability_open(app: &App) -> bool {
    pane_open(app) && app.problems_tab == 1
}

/// The kinds whose marks are hidden (the pane's eyes).
pub fn hidden(app: &App) -> Vec<String> {
    app.settings.readability_hidden.split(',').filter(|k| !k.is_empty()).map(str::to_string).collect()
}

/// An eye: shows or hides a kind's marks.
pub fn toggle_kind(app: &mut App, kind: &str, show: bool) {
    let mut h = hidden(app);
    h.retain(|k| k != kind);
    if !show {
        h.push(kind.to_string());
    }
    app.settings.readability_hidden = h.join(",");
    app.settings.save();
    force(app);
}

/// A paragraph's readability marks that are shown (not hidden or ignored).
pub fn readability_marks(app: &App, para: &str) -> Vec<crate::grammar::Issue> {
    let h = hidden(app);
    crate::readability::check(para).0.into_iter().filter(|i| !h.iter().any(|k| k == i.kind) && !crate::grammar::is_ignored(para, i)).collect()
}

/// Every readability mark of the body, in order, and the body's report.
fn collect_readability(app: &App) -> (Vec<Found>, crate::readability::Report) {
    let mut report = crate::readability::Report::default();
    let Some(st) = app.wb.as_ref().and_then(|w| w.body_storage()) else { return (Vec::new(), report) };
    let text = app.doc().map(|d| d.storage_text(st)).unwrap_or_default();
    let h = hidden(app);
    let mut out = Vec::new();
    let mut start = 0;
    let ends = text.char_indices().filter(|(_, c)| pg_core::body::is_para_end(*c)).map(|(i, _)| i).chain(std::iter::once(text.len()));
    for end in ends {
        let para = &text[start..end];
        let (issues, c) = crate::readability::check(para);
        report.add(&issues, c);
        for i in issues.iter().filter(|i| !h.iter().any(|k| k == i.kind) && !crate::grammar::is_ignored(para, i)) {
            let word = para[i.start..i.end].to_string();
            let (a, b) = (start + i.start, start + i.end);
            let fixes = i
                .fixes
                .iter()
                .map(|f| {
                    let (x, y, t) = f.edit(a, b);
                    (f.label(&word), x, y, t)
                })
                .collect();
            out.push(Found { a, b, word, kind: i.kind, before: before(para, i.start), after: after(para, i.end), title: crate::readability::title(i.kind).into(), message: i.message.clone(), fixes, rule: Some((i.rule.clone(), i.ignore_key(para))) });
        }
        start = end + text[end..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
    }
    (out, report)
}

/// Every issue of the body, in order (paragraphs Harper hasn't read yet are queued).
fn collect(app: &App) -> (Vec<Found>, usize) {
    let Some(st) = app.wb.as_ref().and_then(|w| w.body_storage()) else { return (Vec::new(), 0) };
    let text = app.doc().map(|d| d.storage_text(st)).unwrap_or_default();
    let grammar = app.settings.grammar && cfg!(not(target_arch = "wasm32"));
    let mut out = Vec::new();
    let mut pending = 0;
    let mut start = 0;
    let ends = text.char_indices().filter(|(_, c)| pg_core::body::is_para_end(*c)).map(|(i, _)| i).chain(std::iter::once(text.len()));
    for end in ends {
        let para = &text[start..end];
        let mut h = std::collections::hash_map::DefaultHasher::new();
        para.hash(&mut h);
        let bad = SPELL.with(|m| m.borrow_mut().entry(h.finish()).or_insert_with(|| kn_ui::spell::misspelled(para)).clone());
        let mut here: Vec<Found> = bad
            .iter()
            .map(|&(a, b)| Found { a: start + a, b: start + b, word: para[a..b].to_string(), kind: "Spelling", before: before(para, a), after: after(para, b), title: "Spelling".into(), message: format!("“{}” isn’t in the dictionary.", &para[a..b]), fixes: Vec::new(), rule: None })
            .collect();
        if grammar {
            match crate::grammar::issues(para, false) {
                Some(found) => {
                    for i in found.iter() {
                        if bad.iter().any(|&(a, b)| a < i.end.max(i.start + 1) && i.start < b) {
                            continue;
                        }
                        let word = para[i.start..i.end].to_string();
                        let (a, b) = (start + i.start, start + i.end);
                        let fixes = i
                            .fixes
                            .iter()
                            .map(|f| {
                                let (x, y, t) = f.edit(a, b);
                                (f.label(&word), x, y, t)
                            })
                            .collect();
                        here.push(Found { a, b, word, kind: i.kind, before: before(para, i.start), after: after(para, i.end), title: crate::grammar_ui::rule_title(&i.rule), message: i.message.clone(), fixes, rule: Some((i.rule.clone(), i.ignore_key(para))) });
                    }
                }
                None => pending += 1,
            }
        }
        here.sort_by_key(|f| f.a);
        out.extend(here);
        start = end + text[end..].chars().next().map(|c| c.len_utf8()).unwrap_or(0);
    }
    SPELL.with(|m| {
        if m.borrow().len() > 20_000 {
            m.borrow_mut().clear();
        }
    });
    (out, pending)
}

/// Up to ~8 words before byte `a` of `para` ("…" when cut).
fn before(para: &str, a: usize) -> String {
    let s = &para[..a];
    let mut cut = s.len();
    let mut words = 0;
    for (i, c) in s.char_indices().rev() {
        if c.is_whitespace() {
            words += 1;
            if words > 8 {
                break;
            }
        }
        cut = i;
    }
    if cut > 0 { format!("…{}", s[cut..].trim_start()) } else { s.to_string() }
}

/// Up to ~10 words after byte `b` of `para`.
fn after(para: &str, b: usize) -> String {
    let s = &para[b..];
    let mut words = 0;
    for (i, c) in s.char_indices() {
        if c.is_whitespace() {
            words += 1;
            if words > 10 {
                return format!("{}…", s[..i].trim_end());
            }
        }
    }
    s.to_string()
}

/// Makes the list again when the text, Harper's answers or the learned words changed.
pub(crate) fn refresh(app: &mut App) {
    let made = (app.version, crate::grammar::generation(), kn_ui::spell::words_version(), app.settings.grammar, readability_open(app), app.settings.readability_hidden.clone());
    if app.spelling.as_ref().is_none_or(|s| s.made == made) {
        return;
    }
    let (grammar, pending) = collect(app);
    let writing = grammar.len();
    let (list, report) = if made.4 {
        let (l, r) = collect_readability(app);
        (l, Some(r))
    } else {
        (grammar, None)
    };
    let Some(sp) = app.spelling.as_mut() else { return };
    // (stay on the issue at or after the current one)
    let from = sp.at.map(|(a, _)| a).unwrap_or(0);
    sp.cur = list.iter().position(|f| f.a >= from).unwrap_or(0);
    sp.list = list;
    sp.pending = pending;
    sp.made = made;
    sp.report = report;
    sp.writing = writing;
    describe(sp);
}

/// The current issue's fields for the Flutter dialog.
pub(crate) fn describe(sp: &mut Spelling) {
    match sp.list.get(sp.cur) {
        Some(f) => {
            sp.at = Some((f.a, f.b));
            sp.word = f.word.clone();
            sp.guesses = if f.rule.is_none() && !f.fixes.is_empty() { f.fixes.iter().map(|x| x.3.clone()).collect() } else if f.rule.is_none() { kn_ui::spell::suggestions(&f.word) } else { f.fixes.iter().map(|x| x.0.clone()).collect() };
            sp.pick = sp.pick.min(sp.guesses.len().saturating_sub(1));
            sp.done = false;
        }
        None => {
            sp.at = None;
            sp.word.clear();
            sp.guesses.clear();
            sp.done = sp.pending == 0;
        }
    }
}

/// Selects the current issue in the text.
pub(crate) fn select(app: &mut App) {
    let Some((a, b)) = app.spelling.as_ref().and_then(|s| s.at) else { return };
    let Some(st) = app.wb.as_ref().and_then(|w| w.body_storage()) else { return };
    crate::canvas::deselect_objects(app);
    app.cursor = Some(Cursor { storage: st, owner: Owner::Body, anchor: a, caret: b, goal_x: None });
    app.canvas.follow_caret = true;
}

fn go(app: &mut App, step: isize) {
    refresh(app);
    let Some(sp) = app.spelling.as_mut() else { return };
    let n = sp.list.len();
    if n == 0 {
        describe(sp);
        return;
    }
    sp.cur = ((sp.cur as isize + step).rem_euclid(n as isize)) as usize;
    sp.pick = 0;
    describe(sp);
    select(app);
}

/// Find Next: the next issue after the caret (wrapping round).
pub fn find_next(app: &mut App) {
    refresh(app);
    let caret = app.cursor.filter(|c| c.owner == Owner::Body).map(|c| c.range());
    let Some(sp) = app.spelling.as_mut() else { return };
    // (from the caret; past the issue that is selected now)
    let from = match (caret, sp.at) {
        (Some(r), Some(at)) if r == at => r.1,
        (Some(r), _) => r.0,
        (None, _) => 0,
    };
    sp.cur = sp.list.iter().position(|f| f.a >= from && (f.a, f.b) != caret.unwrap_or((usize::MAX, 0))).unwrap_or(0);
    sp.pick = 0;
    describe(sp);
    select(app);
}

pub fn previous(app: &mut App) {
    go(app, -1);
}

/// Change: the picked suggestion replaces the issue's words.
pub(crate) fn change(app: &mut App) {
    let Some(sp) = app.spelling.clone() else { return };
    let Some(f) = sp.list.get(sp.cur).cloned() else { return };
    let (a, b, t) = if f.fixes.is_empty() {
        match sp.guesses.get(sp.pick) {
            Some(g) => (f.a, f.b, g.clone()),
            None => return,
        }
    } else {
        match f.fixes.get(sp.pick) {
            Some(x) => (x.1, x.2, x.3.clone()),
            None => return,
        }
    };
    crate::grammar_ui::apply(app, a, b, &t, if f.rule.is_some() { "Grammar" } else { "Spelling" });
    if let Some(s) = app.spelling.as_mut() {
        s.at = Some((a, a + t.len()));
    }
    refresh(app);
    find_next(app);
}

/// Ignore: this word (spelling) or this issue (grammar), until Letters quits.
pub fn ignore(app: &mut App) {
    let Some(f) = app.spelling.as_ref().and_then(|s| s.list.get(s.cur).cloned()) else { return };
    match &f.rule {
        Some((_, key)) => crate::grammar::ignore(*key),
        None => {
            kn_ui::spell::ignore(&f.word);
            SPELL.with(|m| m.borrow_mut().clear());
            app.canvas.forget_spelling();
        }
    }
    force(app);
    find_next(app);
}

/// Learn (Add to Dictionary): the word is never flagged again.
pub fn learn(app: &mut App) {
    let Some(f) = app.spelling.as_ref().and_then(|s| s.list.get(s.cur).cloned()) else { return };
    kn_ui::spell::learn(&f.word);
    SPELL.with(|m| m.borrow_mut().clear());
    app.canvas.forget_spelling();
    force(app);
    find_next(app);
}

/// Ignore Rule: the issue's rule is switched off (Settings > Grammar).
pub fn ignore_rule(app: &mut App) {
    let Some(f) = app.spelling.as_ref().and_then(|s| s.list.get(s.cur).cloned()) else { return };
    if let Some((rule, _)) = &f.rule {
        match rule.strip_prefix("readability:") {
            Some(kind) => toggle_kind(app, kind, false),
            None => crate::grammar_ui::set_rule(&mut app.settings, rule, false),
        }
    }
    force(app);
    find_next(app);
}

/// The list is made again next time.
pub(crate) fn force(app: &mut App) {
    if let Some(s) = app.spelling.as_mut() {
        s.made.0 = u64::MAX;
    }
}

/// Is the Problems pane showing (the inspector's place, desktop)?
pub fn pane_open(app: &App) -> bool {
    app.inspector && app.insp_mode == crate::app::InspMode::Problems
}

/// Edit > Spelling and Grammar > Show Spelling and Grammar: the Problems pane opens (or closes)
/// in the inspector's place. The phone front end keeps its dialog (dlgapi.rs).
pub fn show(app: &mut App, tab: usize) {
    if app.flutter {
        open(app);
    } else if pane_open(app) && app.problems_tab == tab {
        app.inspector = false;
        app.spelling = None;
    } else {
        app.problems_tab = tab;
        if !pane_open(app) {
            app.toggle_inspector(crate::app::InspMode::Problems);
        }
        open(app);
        force(app);
    }
}

/// Check Document Now: the pane, on the first issue after the caret.
pub fn check_now(app: &mut App) {
    if !app.flutter && !pane_open(app) {
        app.toggle_inspector(crate::app::InspMode::Problems);
    }
    open(app);
}

/// Each frame (desktop): the list goes with the pane.
pub fn tick(app: &mut App) {
    // (the Flutter front end: only the pane's own list; Edit's window keeps its own)
    if (!app.flutter || app.spelling.as_ref().is_some_and(|s| s.pane)) && app.spelling.is_some() && !pane_open(app) {
        app.spelling = None;
    }
}

/// A click on a marked word while the pane is open: its card opens.
pub fn focus(app: &mut App, a: usize) -> bool {
    if !pane_open(app) || readability_open(app) {
        return false;
    }
    refresh(app);
    let Some(sp) = app.spelling.as_mut() else { return false };
    // (the smallest mark there: a word before the sentence around it)
    let Some(i) = sp.list.iter().enumerate().filter(|(_, f)| f.a <= a && a <= f.b.max(f.a + 1)).min_by_key(|(_, f)| f.b - f.a).map(|(i, _)| i) else { return false };
    sp.cur = i;
    sp.pick = 0;
    describe(sp);
    true
}

/// A disclosure that starts closed.
fn closed_disclosure(ui: &mut egui::Ui, id: &str, title: &str) -> bool {
    let key = ui.scope_id().with(("disclosure", id));
    if ui.data(|d| d.get_temp::<bool>(key)).is_none() {
        ui.data_mut(|d| d.insert_temp(key, false));
    }
    theme::disclosure(ui, id, title, None)
}

/// A count in a pill of the kind's colour.
fn count_pill(ui: &mut egui::Ui, n: usize, c: egui::Color32) {
    // (one size for every card: 24 × 20, wider only for three digits)
    let font = egui::FontId::new(12.5, egui::FontFamily::Name("bold".into()));
    let text = n.to_string();
    let tw = ui.painter().layout_no_wrap(text.clone(), font.clone(), egui::Color32::WHITE).size().x;
    let (r, _) = ui.allocate_exact_size(egui::vec2((tw + 12.0).max(24.0), 20.0), egui::Sense::hover());
    ui.painter().rect_filled(r, 5.0, c);
    theme::centered(ui.painter(), r.center(), text, font, egui::Color32::WHITE);
    ui.add_space(4.0);
}

/// An eye: open (shown) or shut (hidden). True when clicked.
fn eye(ui: &mut egui::Ui, shown: bool, what: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(20.0, 16.0), egui::Sense::click());
    let col = if resp.hovered() { theme::TEXT() } else { theme::TEXT_DIM() };
    let c = r.center();
    let p = ui.painter();
    let pts: Vec<egui::Pos2> = (0..=16).map(|i| {
        let t = i as f32 / 16.0 * std::f32::consts::PI;
        c + egui::vec2(-7.0 * t.cos(), -4.2 * t.sin())
    }).chain((0..=16).map(|i| {
        let t = i as f32 / 16.0 * std::f32::consts::PI;
        c + egui::vec2(7.0 * t.cos(), 4.2 * t.sin())
    })).collect();
    p.add(egui::Shape::closed_line(pts, egui::Stroke::new(1.3, col)));
    p.circle_filled(c, 1.9, col);
    if !shown {
        p.line_segment([c + egui::vec2(-6.5, 5.0), c + egui::vec2(6.5, -5.0)], egui::Stroke::new(1.4, col));
    }
    resp.on_hover_text(if shown { format!("Hide {what} highlights") } else { format!("Show {what} highlights") }).on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// The Readability side's top: the grade, the counts, and a card per kind of mark (an eye on
/// each). Returns "Grammar" when its writing-issues card is clicked.
fn readability_header(app: &mut App, ui: &mut egui::Ui, r: &crate::readability::Report, writing: usize, border: egui::Color32) -> Option<&'static str> {
    use crate::readability as rd;
    let mut out = None;
    let g = r.grade();
    let verdict = rd::verdict(g, r.counts.words);
    let gc = match verdict {
        "Good" => egui::Color32::from_rgb(0x3f, 0xa3, 0x4d),
        "OK" => egui::Color32::from_rgb(0xd9, 0x8a, 0x06),
        _ => egui::Color32::from_rgb(0xe0, 0x3e, 0x3e),
    };
    let info = format!(
        "The reading grade (Automated Readability Index: letters per word and words per sentence) of the text. Lower is easier. Aim for grade {} or lower, an average adult reader. Fewer than 14 words is always Good.",
        rd::TARGET
    );
    ui.horizontal(|ui| {
        ui.label(RichText::new("Readability").size(17.0).strong());
        crate::grammar_ui::info_button(ui, &info);
    });
    ui.label(RichText::new(rd::grade_text(g)).size(22.0).color(gc));
    ui.label(RichText::new(if verdict == "Good" { "Good.".to_string() } else { format!("{verdict}. Aim for {}.", rd::TARGET) }).size(14.0).color(theme::TEXT_DIM()));
    ui.add_space(4.0);
    ui.separator();
    ui.label(RichText::new(format!("Words: {}", r.counts.words)).size(14.0));
    if closed_disclosure(ui, "readability-stats", "More stats") {
        kn_ui::settings_grid(ui, "readability-stats-grid", [12.0, 3.0], |ui| {
            let c = &r.counts;
            for (k, v) in [("Letters", c.letters.to_string()), ("Characters", c.chars.to_string()), ("Words", c.words.to_string()), ("Sentences", c.sentences.to_string()), ("Paragraphs", c.paragraphs.to_string()), ("Reading time", r.reading_time())] {
                ui.label(RichText::new(k).color(theme::TEXT_DIM()));
                ui.label(v);
                ui.end_row();
            }
        });
    }
    ui.separator();
    ui.add_space(2.0);
    let hidden = hidden(app);
    let light = theme::is_light();
    let card = |ui: &mut egui::Ui, kind: &str, body: &mut dyn FnMut(&mut egui::Ui)| {
        let c = crate::grammar::kind_color(kind);
        egui::Frame::new()
            .fill(c.gamma_multiply(if light { 0.13 } else { 0.22 }))
            .stroke(egui::Stroke::new(1.0, c.gamma_multiply(0.55)))
            .corner_radius(10)
            .inner_margin(egui::Margin::symmetric(10, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                body(ui)
            });
        ui.add_space(4.0);
    };
    let mut toggle: Option<(String, bool)> = None;
    // sentences
    for kind in ["VeryHard", "Hard"] {
        let n = r.n(kind);
        let shown = !hidden.iter().any(|h| h == kind);
        card(ui, kind, &mut |ui| {
            ui.horizontal_top(|ui| {
                count_pill(ui, n, crate::grammar::kind_color(kind));
                let w = (ui.available_width() - 20.0 - 2.0 * ui.spacing().item_spacing.x).max(40.0);
                ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(w); ui.add(egui::Label::new(RichText::new(rd::sentence_line(kind, n, r.counts.sentences)).size(13.5)).wrap()) });
                if eye(ui, shown, rd::title(kind)) {
                    toggle = Some((kind.into(), !shown));
                }
            });
        });
    }
    // writing issues (Harper and the spell checker): a click goes to the Grammar side
    let green = egui::Color32::from_rgb(0x3f, 0xa3, 0x4d);
    let resp = egui::Frame::new().fill(green.gamma_multiply(if light { 0.13 } else { 0.22 })).stroke(egui::Stroke::new(1.0, green.gamma_multiply(0.55))).corner_radius(10).inner_margin(egui::Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            count_pill(ui, writing, green);
            ui.label(RichText::new(if writing == 0 { "writing issues. Nice work.".to_string() } else if writing == 1 { "writing issue.".into() } else { "writing issues.".into() }).size(13.5));
        });
    });
    if ui.interact(resp.response.rect, egui::Id::unique("readability-writing"), egui::Sense::click()).on_hover_text("Show them (Grammar)").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        out = Some("Grammar");
    }
    ui.add_space(4.0);
    // weakeners: a total, and a line each
    let total: usize = rd::WEAKENERS.iter().map(|k| r.by_kind[rd::KINDS.iter().position(|x| x.0 == *k).unwrap_or(0)]).sum();
    let n_hidden = rd::WEAKENERS.iter().filter(|k| hidden.iter().any(|h| h == *k)).count();
    card(ui, "Adverb", &mut |ui| {
        ui.horizontal_top(|ui| {
            count_pill(ui, total, crate::grammar::kind_color("Adverb"));
            ui.label(RichText::new(if total == 1 { "weakener." } else { "weakeners." }).size(13.5));
        });
        let label = if n_hidden > 0 { format!("Details ({n_hidden} hidden)") } else { "Details".to_string() };
        if closed_disclosure(ui, "readability-weakeners", &label) {
            for k in rd::WEAKENERS {
                let shown = !hidden.iter().any(|h| h == k);
                ui.horizontal_top(|ui| {
                    count_pill(ui, r.n(k), crate::grammar::kind_color(k).gamma_multiply(if shown { 1.0 } else { 0.5 }));
                    let w = (ui.available_width() - 20.0 - 2.0 * ui.spacing().item_spacing.x).max(40.0);
                    ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(w); ui.add(egui::Label::new(RichText::new(rd::kind_line(r, k)).size(13.0)).wrap()) });
                    if eye(ui, shown, rd::title(k)) {
                        toggle = Some((k.into(), !shown));
                    }
                });
            }
        }
    });
    // plainer words
    let n = r.n("Simpler");
    let shown = !hidden.iter().any(|h| h == "Simpler");
    card(ui, "Simpler", &mut |ui| {
        ui.horizontal_top(|ui| {
            count_pill(ui, n, crate::grammar::kind_color("Simpler"));
            let w = (ui.available_width() - 20.0 - 2.0 * ui.spacing().item_spacing.x).max(40.0);
            ui.allocate_ui_with_layout(egui::vec2(w, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| { ui.set_width(w); ui.add(egui::Label::new(RichText::new(rd::kind_line(r, "Simpler")).size(13.5)).wrap()) });
            if eye(ui, shown, "simpler alternative") {
                toggle = Some(("Simpler".into(), !shown));
            }
        });
    });
    ui.add_space(2.0);
    if let Some((k, show)) = toggle {
        toggle_kind(app, &k, show);
        return Some("toggle");
    }
    let _ = border;
    out
}

fn chevron(ui: &egui::Ui, c: egui::Pos2, up: bool, col: egui::Color32) {
    let d = if up { -1.0 } else { 1.0 };
    let pts = vec![c + egui::vec2(-4.5, -2.2 * d), c + egui::vec2(0.0, 2.2 * d), c + egui::vec2(4.5, -2.2 * d)];
    ui.painter().add(egui::Shape::line(pts, egui::Stroke::new(1.6, col)));
}

/// The Problems pane (Harper's sidebar, in the suite's look): a count and the kinds found, then
/// a card for each problem; the open card says what's wrong, shows the words around it and
/// offers its fixes, Ignore, and Ignore Rule or Add to Dictionary.
pub fn pane(app: &mut App, ui: &mut egui::Ui) {
    // (opened from the Grammar tab: the list, without moving the caret)
    if app.spelling.is_none() {
        app.spelling = Some(Spelling::default());
    }
    refresh(app);
    let Some(mut sp) = app.spelling.clone() else { return };
    if sp.pending > 0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(150));
    }
    let mut act: Option<&str> = None;
    let mut pick_row: Option<usize> = None;
    let no_dicts = kn_ui::spell::dicts().is_some_and(|d| d.is_empty());
    let grammar = app.settings.grammar;
    let light = theme::is_light();
    let border = kn_ui::usertheme::color("control-border", if light { theme::gray(0xd8) } else { theme::gray(0x48) });
    let card_bg = if light { egui::Color32::WHITE } else { theme::gray(0x2c) };
    let mut tab = app.problems_tab;
    crate::objinsp::seg_small(ui, &["Grammar", "Readability"], &mut tab);
    ui.add_space(6.0);
    if tab != app.problems_tab {
        app.problems_tab = tab;
        app.spelling = Some(sp);
        force(app);
        return;
    }
    let readability = sp.report.clone().filter(|_| tab == 1);
    // the Readability side: its counts and cards, scrolling inside the pane like the Grammar side
    if let Some(r) = &readability {
        let mut res = None;
        egui::ScrollArea::vertical().id_salt("readability-side").auto_shrink([false, false]).show(ui, |ui| {
            res = readability_header(app, ui, r, sp.writing, border);
            ui.add_space(6.0);
            ui.separator();
            ui.add_space(4.0);
            ui.label(RichText::new("Click a highlight in the text to see what to change.").size(12.5).color(theme::TEXT_DIM()));
        });
        if res == Some("Grammar") {
            app.problems_tab = 0;
        }
        app.spelling = Some(sp);
        if res.is_some() {
            force(app);
        }
        return;
    }
    // the title and the count
    if readability.is_none() { ui.horizontal(|ui| {
        ui.label(RichText::new("Problems").size(17.0).strong());
        let n = sp.list.len();
        egui::Frame::new().fill(if n == 0 { theme::gray(0x8e) } else { crate::grammar::kind_color("Repetition") }).corner_radius(9).inner_margin(egui::Margin::symmetric(7, 1)).show(ui, |ui| {
            ui.label(RichText::new(n.to_string()).size(12.0).strong().color(egui::Color32::WHITE));
        });
        if sp.pending > 0 {
            ui.spinner();
        }
    }); }
    ui.add_space(4.0);
    // the kinds found, two to a row (the Grammar side)
    let mut kinds: Vec<(&'static str, usize)> = Vec::new();
    for f in sp.list.iter().filter(|_| readability.is_none()) {
        match kinds.iter_mut().find(|k| k.0 == f.kind) {
            Some(k) => k.1 += 1,
            None => kinds.push((f.kind, 1)),
        }
    }
    if !kinds.is_empty() {
        let half = (ui.available_width() - 12.0) / 2.0;
        for row in kinds.chunks(2) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                for (k, n) in row {
                    ui.allocate_ui_with_layout(egui::vec2(half, 18.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        ui.set_width(half);
                        ui.spacing_mut().item_spacing.x = 4.0;
                        crate::grammar_ui::dot(ui, crate::grammar::kind_color(k));
                        ui.label(RichText::new(crate::grammar::kind_name(k)).size(12.5).color(theme::TEXT_DIM()));
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(n.to_string()).size(12.5).color(theme::TEXT_DIM()));
                        });
                    });
                }
            });
        }
    }
    if no_dicts {
        ui.label(RichText::new("No spelling dictionaries are installed (hunspell-en-us, hunspell-fr): Harper checks English spelling.").small().weak());
    }
    if !grammar {
        ui.label(RichText::new("Grammar is off (Edit > Spelling and Grammar > Check Grammar While Typing).").small().weak());
    }
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);
    // (Readability: a click on a highlight in the text opens its card there, grammar_ui::popover)
    if readability.is_some() {
        ui.label(RichText::new("Click a highlight in the text to see what to change.").size(12.5).color(theme::TEXT_DIM()));
    } else {
    egui::ScrollArea::vertical().id_salt("problems-list").auto_shrink([false, false]).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        if sp.list.is_empty() {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(if sp.pending > 0 { "Checking the document…" } else { "No problems found." }).color(theme::TEXT_DIM()));
            });
        }
        for (i, f) in sp.list.iter().enumerate() {
            let open = i == sp.cur;
            let col = crate::grammar::kind_color(f.kind);
            let r = egui::Frame::new().fill(card_bg).stroke(egui::Stroke::new(1.0, border)).corner_radius(10).inner_margin(egui::Margin::symmetric(12, 10)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing = egui::vec2(6.0, 8.0);
                // (the chevron on the right first; the words then fit what's left, cut with "…")
                let head = ui
                    .horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            let (cr, _) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
                            chevron(ui, cr.center(), open, theme::TEXT_DIM());
                            ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                crate::grammar_ui::dot(ui, col);
                                ui.add(egui::Label::new(theme::bold(crate::grammar::kind_name(f.kind))).truncate());
                                if !open {
                                    ui.add(egui::Label::new(RichText::new(f.word.replace('\n', " ")).color(theme::TEXT_DIM())).truncate());
                                }
                            });
                        });
                    })
                    .response;
                if ui.interact(head.rect, egui::Id::unique(("problem-head", i)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !open {
                    pick_row = Some(i);
                }
                if !open {
                    return;
                }
                ui.label(RichText::new(&f.message).size(14.0));
                // the words around it
                egui::Frame::new().fill(ui.visuals().extreme_bg_color).stroke(egui::Stroke::new(1.0, border.gamma_multiply(0.6))).corner_radius(8).inner_margin(10).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let mut job = egui::text::LayoutJob::default();
                    let font = egui::FontId::proportional(13.5);
                    let dim = egui::TextFormat { font_id: font.clone(), color: theme::TEXT_DIM(), ..Default::default() };
                    job.append(&f.before, 0.0, dim.clone());
                    let word = if f.word.is_empty() { "‸".to_string() } else { f.word.clone() };
                    job.append(&word, 0.0, egui::TextFormat { font_id: egui::FontId::new(13.5, egui::FontFamily::Name("bold".into())), color: col, background: col.gamma_multiply(0.14), ..Default::default() });
                    job.append(&f.after, 0.0, dim);
                    job.wrap.max_width = ui.available_width();
                    ui.label(job);
                });
                // fixes, then Ignore
                let labels: Vec<String> = if f.fixes.is_empty() { sp.guesses.clone() } else { f.fixes.iter().map(|x| x.0.clone()).collect() };
                ui.horizontal_wrapped(|ui| {
                    for (j, g) in labels.iter().take(6).enumerate() {
                        if crate::grammar_ui::suggestion_button(ui, g, col).clicked() {
                            sp.pick = j;
                            act = Some("change");
                        }
                    }
                    if labels.is_empty() && !f.rule.as_ref().is_some_and(|r| r.0.starts_with("readability:")) {
                        ui.label(RichText::new(if f.rule.is_some() { "No suggestions" } else { "No guesses found" }).color(theme::TEXT_DIM()));
                    }
                    if crate::grammar_ui::outline_button(ui, "Ignore").clicked() {
                        act = Some("ignore");
                    }
                });
                ui.horizontal(|ui| {
                    let link = |ui: &mut egui::Ui, t: &str| crate::grammar_ui::link_button(ui, t, 12.5);
                    if f.rule.as_ref().is_some_and(|r| r.0.starts_with("readability:")) {
                        if link(ui, "Hide These Highlights").on_hover_text(format!("Hide every “{}” highlight (the eye in its card shows them again)", f.title)).clicked() {
                            act = Some("rule");
                        }
                    } else if f.rule.is_some() {
                        if link(ui, "Ignore Rule").on_hover_text(format!("Turn off “{}” (Settings > Grammar)", f.title)).clicked() {
                            act = Some("rule");
                        }
                        ui.label(RichText::new(&f.title).size(12.0).color(theme::TEXT_DIM()));
                    } else if link(ui, "Add to Dictionary").clicked() {
                        act = Some("learn");
                    }
                });
            });
            if open && sp.made.0 != u64::MAX {
                // (keep the open card in view)
                let key = egui::Id::unique("problems-shown");
                if ui.data(|d| d.get_temp::<(usize, usize)>(key)) != Some((i, f.a)) {
                    r.response.scroll_to_me(Some(egui::Align::Center));
                    ui.data_mut(|d| d.insert_temp(key, (i, f.a)));
                }
            }
        }
    });
    }
    if let Some(i) = pick_row {
        sp.cur = i;
        sp.pick = 0;
        describe(&mut sp);
        app.spelling = Some(sp);
        select(app);
        return;
    }
    app.spelling = Some(sp);
    match act {
        Some("change") => change(app),
        Some("ignore") => ignore(app),
        Some("learn") => learn(app),
        Some("rule") => ignore_rule(app),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::grammar::Fix;

    #[test]
    fn fixes_map_to_stored_bytes() {
        // a paragraph starting at byte 10 of the body: Harper's paragraph bytes shift by 10
        let f = Fix::Replace("an".into());
        let (a, b, t) = f.edit(10 + 8, 10 + 9);
        assert_eq!((a, b, t.as_str()), (18, 19, "an"));
    }
}
