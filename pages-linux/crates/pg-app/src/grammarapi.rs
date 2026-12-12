//! Grammar (Harper), spelling and Readability as data, for the Flutter front end (ffi.rs
//! lt_grammar), which draws them itself: the marks on the pages, a mark's card, Format >
//! Review's Problems pane (its Grammar and Readability sides) and Settings > Grammar. The
//! checking stays the desktop's (grammar.rs, readability.rs, spelling.rs, grammar_ui.rs); this
//! only says what they found, in page points, and runs what the front end's controls do.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::hash::{Hash, Hasher};

use serde_json::{Value, json};

use crate::app::{App, Cursor, InspMode, Owner};
use crate::canvas::Mark;
use crate::grammar;
use crate::readability as rd;

/// A colour as 0xAARRGGBB.
fn argb(c: egui::Color32) -> u32 {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    (u32::from(a) << 24) | (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

fn kind_argb(kind: &str) -> u32 {
    argb(grammar::kind_color(kind))
}

thread_local! {
    /// The marks the last "marks" answer listed (by their place in it), for "open".
    static MARKS: RefCell<Vec<Mark>> = const { RefCell::new(Vec::new()) };
    /// Misspelled words of a paragraph's text (by hash).
    static SPELL: RefCell<HashMap<u64, Vec<(usize, usize)>>> = RefCell::new(HashMap::new());
}

/// lt_grammar: `method` with `args`, the answer as JSON.
pub fn call(app: &mut App, ctx: &egui::Context, method: &str, v: &Value) -> Value {
    match method {
        "marks" => marks(app, v),
        "open" => open(app, v),
        "card" => card(app),
        "act" => {
            let a = v["action"].as_str().unwrap_or_default().to_string();
            crate::menus::menu_action(app, ctx, &a);
            app.grammar_pop = None;
            // (a word learned or ignored: spelling is worked out again)
            SPELL.with(|m| m.borrow_mut().clear());
            crate::spelling::force(app);
            Value::Null
        }
        "close" => {
            app.grammar_pop = None;
            Value::Null
        }
        "problems" => problems(app),
        "pane" => {
            pane_do(app, v);
            problems(app)
        }
        "settings" => settings(app),
        "set" => {
            set(app, v);
            settings(app)
        }
        _ => Value::Null,
    }
}

/// Is the Problems pane open on its Readability side (the pages show its tints)?
fn readability_on(app: &App) -> bool {
    crate::spelling::readability_open(app)
}

/// The marks on pages `first`…`last` ({first, last, settled}): spelling, Harper's grammar and
/// style, and Readability's while its side of the pane is open. `settled`: typing has paused,
/// so the caret's paragraph gets its grammar marks too (the desktop waits 0.6 s).
/// {marks: [{i, kind, color, ours, sentence, fill, rects: [[page, x0, y0, x1, y1]…]}],
/// pending (paragraphs Harper is still reading: ask again soon), writing, readability}.
fn marks(app: &mut App, v: &Value) -> Value {
    let grammar_on = app.settings.grammar;
    let read_on = readability_on(app);
    let spell_on = app.settings.spell_check;
    let settled = v["settled"].as_bool().unwrap_or(true);
    let mut out: Vec<Mark> = Vec::new();
    let mut pending = 0;
    let mut list = Vec::new();
    if spell_on || grammar_on || read_on {
        let Some(l) = app.layout.as_ref() else { return json!({ "marks": [], "pending": 0 }) };
        let Some(body) = &l.body else { return json!({ "marks": [], "pending": 0 }) };
        let n = l.page_count();
        let first = v["first"].as_u64().unwrap_or(0) as usize;
        let last = (v["last"].as_u64().unwrap_or(u64::MAX) as usize).min(n.saturating_sub(1));
        let caret = match app.cursor {
            Some(Cursor { owner: Owner::Body, caret, .. }) => Some(body.to_shown(caret)),
            _ => None,
        };
        let caret_para = caret.map(|c| body.para_at(c));
        let paras: BTreeSet<usize> = (first..=last).filter(|&pi| pi < n).flat_map(|pi| l.pages[pi].lines.iter().map(|line| line.para)).collect();
        for para in paras {
            let Some(p) = body.tb.paragraphs.get(para) else { continue };
            let text = &body.tb.text[p.start..p.end];
            let typing = caret_para == Some(para) && !settled;
            let bad = if spell_on {
                let mut h = std::collections::hash_map::DefaultHasher::new();
                text.hash(&mut h);
                let k = h.finish();
                SPELL.with(|m| m.borrow_mut().entry(k).or_insert_with(|| kn_ui::spell::misspelled(text)).clone())
            } else {
                Vec::new()
            };
            for &(a, b) in &bad {
                let (a, b) = (p.start + a, p.start + b);
                // (the word being typed isn't marked yet)
                if caret.is_some_and(|c| c >= a && c <= b) {
                    continue;
                }
                out.push(Mark { a, b, para, issue: None });
            }
            if grammar_on && !typing {
                match grammar::issues(text, true) {
                    Some(found) => {
                        for i in found.iter() {
                            // (a word the spell checker marks already isn't marked twice)
                            if bad.iter().any(|&(a, b)| a < i.end.max(i.start + 1) && i.start < b) {
                                continue;
                            }
                            out.push(Mark { a: p.start + i.start, b: p.start + i.end, para, issue: Some(i.clone()) });
                        }
                    }
                    None => pending += 1,
                }
            }
            if read_on {
                for i in crate::spelling::readability_marks(app, text) {
                    out.push(Mark { a: p.start + i.start, b: p.start + i.end, para, issue: Some(i) });
                }
            }
        }
        for (k, m) in out.iter().enumerate() {
            let kind = m.issue.as_ref().map(|i| i.kind).unwrap_or("Spelling");
            let ours = rd::is_ours(kind);
            let rects: Vec<Value> = crate::canvas::mark_rects(l, m).into_iter().map(|(pi, r)| json!([pi, r.min.x, r.min.y, r.max.x, r.max.y])).collect();
            if rects.is_empty() {
                continue;
            }
            list.push(json!({
                "i": k,
                "kind": kind,
                "color": argb(m.color()),
                "ours": ours,
                "sentence": matches!(kind, "Hard" | "VeryHard"),
                "fill": argb(crate::canvas::fill_of(if ours { kind } else { "Writing" })),
                "rects": rects,
            }));
        }
    }
    MARKS.with(|m| *m.borrow_mut() = out);
    SPELL.with(|m| {
        if m.borrow().len() > 4000 {
            m.borrow_mut().clear();
        }
    });
    json!({ "marks": list, "pending": pending, "writing": read_on, "readability": read_on })
}

/// A tap on mark `i` (of the last "marks"): its card ({focus: true} when the Problems pane's
/// Grammar side is open: its card there opens instead, as the desktop's).
fn open(app: &mut App, v: &Value) -> Value {
    let i = v["i"].as_u64().unwrap_or(u64::MAX) as usize;
    let Some(m) = MARKS.with(|m| m.borrow().get(i).cloned()) else { return Value::Null };
    app.grammar_pop = None;
    crate::grammar_ui::open(app, &m);
    if app.grammar_pop.is_none() {
        return json!({ "focus": true });
    }
    card(app)
}

/// The open card (grammar_ui::popover's content): {kind, color, title, info, message, ours,
/// none (the "No suggestions" line, or null), fixes: [{label, action}], ignore (its action),
/// links: [{label, action}], rects (the marked words, page points)}.
fn card(app: &App) -> Value {
    let Some(pop) = &app.grammar_pop else { return Value::Null };
    let (kind, title, message, fixes) = crate::grammar_ui::card_content(pop);
    let ours = rd::is_ours(kind);
    let fixes: Vec<Value> = fixes.iter().map(|(label, a)| json!({ "label": if ours && label.starts_with("Remove") { "Remove" } else { label.as_str() }, "action": a })).collect();
    let none = if fixes.is_empty() && !ours { Some(if pop.issue.is_some() { "No suggestions" } else { "No Guesses Found" }) } else { None };
    let mut links = Vec::new();
    let ignore = match &pop.issue {
        Some(i) => {
            if ours {
                links.push(json!({ "label": "Hide These Highlights", "action": format!("grule:{}", i.rule), "tip": format!("Hide every “{title}” highlight (the eye in its card shows them again)") }));
            } else {
                links.push(json!({ "label": "Ignore Rule", "action": format!("grule:{}", i.rule), "tip": format!("Turn off “{title}” (Settings > Grammar)") }));
            }
            if i.tone == grammar::Tone::Spelling && !ours {
                links.push(json!({ "label": "Add to Dictionary", "action": format!("learn:{}", pop.word) }));
            }
            format!("gignore:{}", i.ignore_key(&pop.para))
        }
        None => {
            links.push(json!({ "label": "Add to Dictionary", "action": format!("learn:{}", pop.word) }));
            format!("ignore:{}", pop.word)
        }
    };
    let info = if ours { crate::grammar_ui::info_of(kind).to_string() } else { format!("“{title}”: a rule of Harper, the grammar checker. Settings > Grammar lists them all.") };
    let rects: Vec<Value> = app
        .layout
        .as_ref()
        .and_then(|l| l.body.as_ref().map(|b| (l, b)))
        .map(|(l, b)| crate::canvas::range_rects(l, b.to_shown(pop.a), b.to_shown(pop.b)).into_iter().map(|(pi, r)| json!([pi, r.min.x, r.min.y, r.max.x, r.max.y])).collect())
        .unwrap_or_default();
    json!({
        "kind": kind,
        "color": kind_argb(kind),
        "title": if ours { title.clone() } else { grammar::kind_name(kind) },
        "info": info,
        "message": message,
        "ours": ours,
        "none": none,
        "fixes": fixes,
        "ignore": ignore,
        "links": links,
        "rects": rects,
    })
}

// ---- Format > Review: the Problems pane ----

/// The pane's state (spelling.rs pane): {tab (0 Grammar, 1 Readability), pending, grammar,
/// noDicts, count, kinds: [{kind, name, color, n}], list: [{kind, name, color, word, before,
/// after, title, message, fixes, ours, spelling}], cur, guesses, report (Readability)}.
fn problems(app: &mut App) -> Value {
    if app.spelling.is_none() {
        app.spelling = Some(crate::spelling::Spelling::for_pane());
    }
    crate::spelling::refresh(app);
    let Some(sp) = app.spelling.as_ref() else { return Value::Null };
    let tab = app.problems_tab;
    let mut kinds: Vec<(&'static str, usize)> = Vec::new();
    for f in &sp.list {
        match kinds.iter_mut().find(|k| k.0 == f.kind) {
            Some(k) => k.1 += 1,
            None => kinds.push((f.kind, 1)),
        }
    }
    let list: Vec<Value> = sp
        .list
        .iter()
        .map(|f| {
            let ours = f.rule.as_ref().is_some_and(|r| r.0.starts_with("readability:"));
            json!({
                "kind": f.kind,
                "name": grammar::kind_name(f.kind),
                "color": kind_argb(f.kind),
                "word": f.word,
                "before": f.before,
                "after": f.after,
                "title": f.title,
                "message": f.message,
                "fixes": f.fixes.iter().map(|x| x.0.clone()).collect::<Vec<_>>(),
                "ours": ours,
                "spelling": f.rule.is_none(),
            })
        })
        .collect();
    let report = sp.report.as_ref().filter(|_| tab == 1).map(|r| report(app, r, sp.writing));
    json!({
        "tab": tab,
        "pending": sp.pending,
        "grammar": app.settings.grammar,
        "noDicts": kn_ui::spell::dicts().is_some_and(|d| d.is_empty()),
        "count": sp.list.len(),
        "kinds": kinds.iter().map(|(k, n)| json!({ "kind": k, "name": grammar::kind_name(k), "color": kind_argb(k), "n": n })).collect::<Vec<_>>(),
        "list": list,
        "cur": sp.cur,
        "guesses": sp.guesses,
        "report": report,
    })
}

/// The Readability side's top (spelling.rs readability_header): the grade and its verdict, the
/// counts, and a card per kind of mark with its eye.
fn report(app: &App, r: &rd::Report, writing: usize) -> Value {
    let g = r.grade();
    let verdict = rd::verdict(g, r.counts.words);
    let gc = match verdict {
        "Good" => 0xff3fa34d_u32,
        "OK" => 0xffd98a06,
        _ => 0xffe03e3e,
    };
    let hidden = crate::spelling::hidden(app);
    let shown = |k: &str| !hidden.iter().any(|h| h == k);
    let c = &r.counts;
    let line = |k: &str, text: String| json!({ "kind": k, "n": r.n(k), "line": text, "shown": shown(k), "color": kind_argb(k), "title": rd::title(k) });
    let sentences: Vec<Value> = ["VeryHard", "Hard"].iter().map(|k| line(k, rd::sentence_line(k, r.n(k), c.sentences))).collect();
    let total: usize = rd::WEAKENERS.iter().map(|k| r.by_kind[rd::KINDS.iter().position(|x| x.0 == *k).unwrap_or(0)]).sum();
    json!({
        "grade": g,
        "gradeText": rd::grade_text(g),
        "verdict": verdict,
        "verdictLine": if verdict == "Good" { "Good.".to_string() } else { format!("{verdict}. Aim for {}.", rd::TARGET) },
        "gradeColor": gc,
        "info": format!("The reading grade (Automated Readability Index: letters per word and words per sentence) of the text. Lower is easier. Aim for grade {} or lower, an average adult reader. Fewer than 14 words is always Good.", rd::TARGET),
        "words": c.words,
        "stats": [["Letters", c.letters.to_string()], ["Characters", c.chars.to_string()], ["Words", c.words.to_string()], ["Sentences", c.sentences.to_string()], ["Paragraphs", c.paragraphs.to_string()], ["Reading time", r.reading_time()]],
        "sentences": sentences,
        "writing": writing,
        "writingLine": if writing == 0 { "writing issues. Nice work." } else if writing == 1 { "writing issue." } else { "writing issues." },
        "writingColor": 0xff3fa34d_u32,
        "weakeners": {
            "total": total,
            "line": if total == 1 { "weakener." } else { "weakeners." },
            "hidden": rd::WEAKENERS.iter().filter(|k| !shown(k)).count(),
            "color": kind_argb("Adverb"),
            "lines": rd::WEAKENERS.iter().map(|k| line(k, rd::kind_line(r, k))).collect::<Vec<_>>(),
        },
        "simpler": line("Simpler", rd::kind_line(r, "Simpler")),
    })
}

/// What the pane's controls do: {do: tab (tab), pick (i), change (j: the fix), ignore, learn,
/// rule, toggle (kind, show), writing}.
fn pane_do(app: &mut App, v: &Value) {
    use crate::spelling as sp;
    match v["do"].as_str().unwrap_or_default() {
        "tab" => {
            app.problems_tab = v["tab"].as_u64().unwrap_or(0).min(1) as usize;
            sp::force(app);
        }
        "writing" => {
            app.problems_tab = 0;
            sp::force(app);
        }
        "pick" => {
            let i = v["i"].as_u64().unwrap_or(0) as usize;
            if let Some(s) = app.spelling.as_mut().filter(|s| i < s.list.len()) {
                s.cur = i;
                s.pick = 0;
                sp::describe(s);
                sp::select(app);
            }
        }
        "change" => {
            if let Some(s) = app.spelling.as_mut() {
                s.pick = v["j"].as_u64().unwrap_or(0) as usize;
            }
            sp::change(app);
        }
        "ignore" => sp::ignore(app),
        "learn" => sp::learn(app),
        "rule" => sp::ignore_rule(app),
        "toggle" => {
            let k = v["kind"].as_str().unwrap_or_default().to_string();
            sp::toggle_kind(app, &k, v["show"].as_bool().unwrap_or(true));
        }
        _ => {}
    }
    SPELL.with(|m| m.borrow_mut().clear());
}

/// Format's tabs for body text: Text and Review (the Problems pane).
pub fn insp_tab(app: &mut App, tab: usize) {
    app.insp_mode = if tab == 1 { InspMode::Problems } else { InspMode::Format };
    if tab == 1 {
        crate::spelling::force(app);
    }
}

// ---- Settings > Grammar ----

/// {grammar, dialect, dialects, loading (Harper's rules not read yet: ask again), count,
/// total, customized, groups: [{label, desc, on, rules: [{name, label, desc, on, locked}]}],
/// words, spellingNote}.
fn settings(app: &App) -> Value {
    let s = &app.settings;
    let auto = format!("Automatic ({})", grammar::DIALECTS[grammar::system_dialect() as usize]);
    let dialects: Vec<String> = (0..grammar::DIALECTS.len()).map(|i| if i == 0 { auto.clone() } else { grammar::DIALECTS[i].to_string() }).collect();
    let spelling_note = kn_ui::spell::dicts().is_some_and(|d| !d.is_empty());
    let rules = grammar::rules_from_str(&s.grammar_rules);
    let on = |r: &grammar::Rule| rules.get(&r.name).copied().unwrap_or(r.default);
    let mut out = json!({
        "grammar": s.grammar,
        "dialect": s.grammar_dialect,
        "dialects": dialects,
        "customized": !rules.is_empty(),
        "words": kn_ui::spell::words(),
        "spellingNote": spelling_note,
    });
    match grammar::catalogue() {
        None => out["loading"] = json!(true),
        Some(cat) => {
            let total: usize = cat.groups.iter().map(|g| g.2.len()).sum();
            let count: usize = cat.groups.iter().flat_map(|g| g.2.iter()).filter(|r| on(r)).count();
            out["total"] = json!(total);
            out["count"] = json!(count);
            out["groups"] = cat
                .groups
                .iter()
                .map(|(label, desc, list)| {
                    json!({
                        "label": label,
                        "desc": desc,
                        "on": list.iter().filter(|r| on(r)).count(),
                        "rules": list.iter().map(|r| json!({ "name": r.name, "label": r.label, "desc": r.description, "on": on(r), "locked": r.name == "SpellCheck" && spelling_note })).collect::<Vec<_>>(),
                    })
                })
                .collect();
        }
    }
    out
}

/// A change in Settings > Grammar: {grammar}, {dialect}, {rule, on}, {group, on}, {restore},
/// {learn}, {forget}; saved as the desktop saves it.
fn set(app: &mut App, v: &Value) {
    let s = &mut app.settings;
    if let Some(b) = v["grammar"].as_bool() {
        s.grammar = b;
    }
    if let Some(d) = v["dialect"].as_u64() {
        s.grammar_dialect = (d as usize).min(grammar::DIALECTS.len() - 1) as u8;
    }
    if let Some(name) = v["rule"].as_str() {
        crate::grammar_ui::set_rule(s, name, v["on"].as_bool().unwrap_or(true));
    }
    if let (Some(g), Some(cat)) = (v["group"].as_u64(), grammar::catalogue()) {
        if let Some((_, _, list)) = cat.groups.get(g as usize) {
            let mut rules = grammar::rules_from_str(&s.grammar_rules);
            for r in list {
                crate::grammar_ui::set(&mut rules, r, v["on"].as_bool().unwrap_or(true));
            }
            s.grammar_rules = grammar::rules_to_str(&rules);
        }
    }
    if v["restore"].as_bool() == Some(true) {
        s.grammar_rules.clear();
    }
    if let Some(w) = v["learn"].as_str().map(str::trim).filter(|w| !w.is_empty()) {
        kn_ui::spell::learn(w);
        app.canvas.forget_spelling();
    }
    if let Some(w) = v["forget"].as_str() {
        kn_ui::spell::forget(w);
        app.canvas.forget_spelling();
    }
    app.settings.save();
    SPELL.with(|m| m.borrow_mut().clear());
    crate::spelling::force(app);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_are_argb() {
        assert_eq!(argb(egui::Color32::from_rgb(0x12, 0x34, 0x56)), 0xff123456);
        assert_eq!(kind_argb("Spelling"), 0xffe5484d);
    }
}
