//! Edit > Spelling and Grammar: Check Document Now and the Spelling and Grammar window. Every
//! issue in the body, in order: misspelled words (kn-ui's spell checker, shared with Keydeck)
//! and, with Check Grammar While Typing on, Harper's grammar and style issues (grammar.rs).
//! Previous / Next walk them, selecting each in the text; Change applies a suggestion,
//! Ignore / Learn / Ignore Rule drop it.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use egui::RichText;
use kn_ui::theme;

use crate::app::{App, Cursor, Owner};
use crate::grammar::Tone;

/// One issue of the document: its stored bytes in the body.
#[derive(Clone, Debug)]
pub struct Found {
    pub a: usize,
    pub b: usize,
    pub word: String,
    pub tone: Tone,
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
    /// What the list was made from: (text version, grammar answers, learned words, settings).
    made: (u64, u64, u64, bool),
    /// Paragraphs Harper is still reading.
    pub pending: usize,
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
            .map(|&(a, b)| Found { a: start + a, b: start + b, word: para[a..b].to_string(), tone: Tone::Spelling, title: "Spelling".into(), message: format!("“{}” isn’t in the dictionary.", &para[a..b]), fixes: Vec::new(), rule: None })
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
                        here.push(Found { a, b, word, tone: i.tone, title: crate::grammar_ui::rule_title(&i.rule), message: i.message.clone(), fixes, rule: Some((i.rule.clone(), i.ignore_key(para))) });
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

/// Makes the list again when the text, Harper's answers or the learned words changed.
fn refresh(app: &mut App) {
    let made = (app.version, crate::grammar::generation(), kn_ui::spell::words_version(), app.settings.grammar);
    if app.spelling.as_ref().is_none_or(|s| s.made == made) {
        return;
    }
    let (list, pending) = collect(app);
    let Some(sp) = app.spelling.as_mut() else { return };
    // (stay on the issue at or after the current one)
    let from = sp.at.map(|(a, _)| a).unwrap_or(0);
    sp.cur = list.iter().position(|f| f.a >= from).unwrap_or(0);
    sp.list = list;
    sp.pending = pending;
    sp.made = made;
    describe(sp);
}

/// The current issue's fields for the Flutter dialog.
fn describe(sp: &mut Spelling) {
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
fn select(app: &mut App) {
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
        crate::grammar_ui::set_rule(&mut app.settings, rule, false);
    }
    force(app);
    find_next(app);
}

/// The list is made again next time.
fn force(app: &mut App) {
    if let Some(s) = app.spelling.as_mut() {
        s.made.0 = u64::MAX;
    }
}

pub fn window(app: &mut App, ctx: &egui::Context) {
    if app.spelling.is_none() {
        return;
    }
    refresh(app);
    let Some(mut sp) = app.spelling.clone() else { return };
    if sp.pending > 0 {
        ctx.request_repaint_after(std::time::Duration::from_millis(150));
    }
    let mut open = true;
    let mut act: Option<&str> = None;
    let mut pick_row: Option<usize> = None;
    let no_dicts = kn_ui::spell::dicts().is_some_and(|d| d.is_empty());
    let grammar = app.settings.grammar;
    kn_ui::fitted_window(ctx, "Spelling and Grammar", &mut open, 400.0, |ui| {
        // counts by kind, and Harper's progress on a long document
        ui.horizontal(|ui| {
            for t in [Tone::Spelling, Tone::Grammar, Tone::Style] {
                let n = sp.list.iter().filter(|f| f.tone == t).count();
                let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 14.0), egui::Sense::hover());
                ui.painter().circle_filled(r.center(), 4.0, t.color());
                ui.label(RichText::new(format!("{n} {}", t.name())).small());
                ui.add_space(4.0);
            }
            if sp.pending > 0 {
                ui.spinner();
                ui.label(RichText::new("Checking…").small().weak());
            }
        });
        if no_dicts {
            ui.label(RichText::new("No spelling dictionaries are installed (hunspell-en-us, hunspell-fr): Harper checks English spelling.").small().weak());
        }
        if !grammar {
            ui.label(RichText::new("Grammar is off (Edit > Spelling and Grammar > Check Grammar While Typing).").small().weak());
        }
        ui.add_space(2.0);
        // every issue: a row each
        egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(6).inner_margin(4).show(ui, |ui| {
            ui.set_width(ui.available_width());
            egui::ScrollArea::vertical().id_salt("spelling-list").max_height(132.0).auto_shrink([false, false]).show(ui, |ui| {
                if sp.list.is_empty() {
                    ui.label(RichText::new(if sp.pending > 0 { "Checking the document…" } else { "No spelling or grammar issues found." }).weak());
                }
                for (i, f) in sp.list.iter().enumerate() {
                    let sel = i == sp.cur;
                    let r = ui
                        .horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 16.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 3.5, f.tone.color());
                            let word = if f.word.chars().count() > 28 { format!("{}…", f.word.chars().take(27).collect::<String>()) } else { f.word.clone() };
                            ui.add(egui::Button::selectable(sel, theme::bold(if word.trim().is_empty() { "⎵".to_string() } else { word })).frame_when_inactive(false));
                            ui.label(RichText::new(&f.title).small().color(theme::TEXT_DIM()));
                        })
                        .response;
                    if sel && sp.made.0 != u64::MAX {
                        // (keep the current row in view)
                        if ui.data(|d| d.get_temp::<usize>(egui::Id::unique("spelling-shown"))) != Some(i) {
                            r.scroll_to_me(None);
                            ui.data_mut(|d| d.insert_temp(egui::Id::unique("spelling-shown"), i));
                        }
                    }
                    if ui.interact(r.rect, egui::Id::unique(("spelling-row", i)), egui::Sense::click()).clicked() {
                        pick_row = Some(i);
                    }
                }
            });
        });
        ui.add_space(6.0);
        // the current issue: what's wrong and its suggestions
        if let Some(f) = sp.list.get(sp.cur) {
            ui.horizontal(|ui| {
                ui.label(theme::bold(&f.word).color(f.tone.color()));
                ui.label(RichText::new(format!("{} of {}", sp.cur + 1, sp.list.len())).small().weak());
            });
            ui.label(&f.message);
            let labels: Vec<String> = if f.fixes.is_empty() { sp.guesses.clone() } else { f.fixes.iter().map(|x| x.0.clone()).collect() };
            if labels.is_empty() {
                ui.label(RichText::new(if f.rule.is_some() { "No suggestions" } else { "No Guesses Found" }).weak());
            }
            ui.horizontal_wrapped(|ui| {
                for (i, g) in labels.iter().enumerate() {
                    let tone = f.tone;
                    let r = if sp.pick == i { crate::grammar_ui::suggestion_button(ui, g, tone) } else { ui.add(egui::Button::new(g.as_str()).corner_radius(6)) };
                    if r.clicked() {
                        sp.pick = i;
                    }
                    if r.double_clicked() {
                        act = Some("change");
                    }
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.add_enabled(!labels.is_empty(), egui::Button::new("Change")).clicked() {
                    act = Some("change");
                }
                if ui.button("Ignore").clicked() {
                    act = Some("ignore");
                }
                if f.rule.is_some() {
                    if ui.button("Ignore Rule").on_hover_text(format!("Turn off “{}”", f.title)).clicked() {
                        act = Some("rule");
                    }
                } else if ui.button("Learn").on_hover_text("Add to Dictionary").clicked() {
                    act = Some("learn");
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Next ›").clicked() {
                        act = Some("next");
                    }
                    if ui.button("‹ Previous").clicked() {
                        act = Some("prev");
                    }
                });
            });
        } else if sp.pending == 0 {
            ui.label("No more spelling or grammar issues in this document.");
        }
    });
    if let Some(i) = pick_row {
        sp.cur = i;
        sp.pick = 0;
        describe(&mut sp);
        app.spelling = Some(sp);
        select(app);
        return;
    }
    app.spelling = if open { Some(sp) } else { None };
    match act {
        Some("change") => change(app),
        Some("next") => go(app, 1),
        Some("prev") => previous(app),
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
