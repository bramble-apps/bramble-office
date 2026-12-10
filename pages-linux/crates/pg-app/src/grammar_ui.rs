//! The grammar checker's UI (grammar.rs does the checking): the card that opens on a click on
//! an underlined word (its explanation, suggestions, Ignore, Ignore Rule, Add to Dictionary),
//! the fixes and ignores themselves, and Settings > Grammar (English dialect, Harper's rules in
//! its groups, the user's dictionary).

use egui::{Color32, RichText, pos2, vec2};
use kn_ui::theme;

use crate::app::{App, Cursor, Owner};
use crate::canvas::Mark;
use crate::grammar::{self, Fix, Issue, Tone};

/// The open card: the marked words (stored bytes in the body) and what is wrong with them.
#[derive(Clone, Debug)]
pub struct Pop {
    pub a: usize,
    pub b: usize,
    /// The paragraph's shown text (for the ignore key).
    pub para: String,
    pub word: String,
    /// Harper's issue (None: a misspelled word, with the spell checker's guesses).
    pub issue: Option<Issue>,
    pub guesses: Vec<String>,
    /// The text's version when it opened (an edit closes it).
    pub version: u64,
    /// Frames since it opened (the click that opened it doesn't close it).
    pub age: u32,
}

/// A click on a marked word: its card.
pub fn open(app: &mut App, m: &Mark) {
    if let Some(a) = app.layout.as_ref().and_then(|l| l.body.as_ref()).map(|b| b.to_stored(m.a)) {
        if crate::spelling::focus(app, a) {
            return;
        }
    }
    let Some(body) = app.layout.as_ref().and_then(|l| l.body.as_ref()) else { return };
    let Some(p) = body.tb.paragraphs.get(m.para) else { return };
    let para = body.tb.text[p.start..p.end].to_string();
    let word = body.tb.text.get(m.a..m.b).unwrap_or("").to_string();
    let (a, b) = (body.to_stored(m.a), body.to_stored(m.b));
    let guesses = if m.issue.is_none() { kn_ui::spell::suggestions(&word) } else { Vec::new() };
    app.grammar_pop = Some(Pop { a, b, para, word, issue: m.issue.clone(), guesses, version: app.version, age: 0 });
}

/// The grammar mark under the caret (the right-click menu's), if grammar is checked.
pub fn issue_at(app: &App, c: Cursor) -> Option<Pop> {
    if !app.settings.grammar || c.owner != Owner::Body {
        return None;
    }
    let body = app.layout.as_ref()?.body.as_ref()?;
    let (sa, sb) = (body.to_shown(c.range().0), body.to_shown(c.range().1));
    let pi = body.para_at(sa);
    let p = body.tb.paragraphs.get(pi)?;
    let para = &body.tb.text[p.start..p.end];
    let found = grammar::issues(para, true)?;
    let i = found.iter().find(|i| p.start + i.start <= sa && sb <= p.start + i.end.max(i.start + 1))?;
    let (a, b) = (p.start + i.start, p.start + i.end);
    Some(Pop { a: body.to_stored(a), b: body.to_stored(b), para: para.to_string(), word: body.tb.text[a..b].to_string(), issue: Some(i.clone()), guesses: Vec::new(), version: app.version, age: 0 })
}

/// Replaces stored bytes `a..b` of the body with `text` (one undo step).
pub fn apply(app: &mut App, a: usize, b: usize, text: &str, label: &str) {
    let Some(st) = app.wb.as_ref().and_then(|w| w.body_storage()) else { return };
    app.cursor = Some(Cursor { storage: st, owner: Owner::Body, anchor: a, caret: b, goal_x: None });
    crate::text::replace_selection(app, text, label, false);
}

/// The menu actions of a fix: "gfix:<a>:<b>:<text>" (stored bytes).
pub fn fix_action(a: usize, b: usize, f: &Fix) -> String {
    let (a, b, t) = f.edit(a, b);
    format!("gfix:{a}:{b}:{t}")
}

/// Runs "gfix", "gignore", "grule" (menus::menu_action).
pub fn action(app: &mut App, kind: &str, rest: &str) {
    match kind {
        "gfix" => {
            let mut p = rest.splitn(3, ':');
            if let (Some(a), Some(b), Some(t)) = (p.next().and_then(|v| v.parse().ok()), p.next().and_then(|v| v.parse().ok()), p.next()) {
                apply(app, a, b, t, "Grammar");
            }
        }
        "gignore" => {
            if let Ok(k) = rest.parse() {
                grammar::ignore(k);
            }
        }
        "grule" => match rest.strip_prefix("readability:") {
            Some(kind) => crate::spelling::toggle_kind(app, kind, false),
            None => set_rule(&mut app.settings, rest, false),
        },
        _ => {}
    }
    app.grammar_pop = None;
}

/// Switches one of Harper's rules (saved with the settings).
pub fn set_rule(s: &mut crate::settings::Settings, rule: &str, on: bool) {
    let mut rules = grammar::rules_from_str(&s.grammar_rules);
    let default = grammar::catalogue().and_then(|c| c.rule(rule).map(|r| r.default));
    if default == Some(on) {
        rules.remove(rule);
    } else {
        rules.insert(rule.to_string(), on);
    }
    s.grammar_rules = grammar::rules_to_str(&rules);
    s.save();
}

thread_local! {
    static SYNCED: std::cell::RefCell<Option<(u8, String, bool, u64)>> = const { std::cell::RefCell::new(None) };
}

/// Hands the settings to the checker when they change (each frame; cheap otherwise).
pub fn sync(app: &App, ctx: &egui::Context) {
    let s = &app.settings;
    // (Harper checks spelling only when no system dictionary is there to do it)
    let spelling = s.spell_check && kn_ui::spell::dicts().is_some_and(|d| d.is_empty());
    let key = (s.grammar_dialect, s.grammar_rules.clone(), spelling, kn_ui::spell::words_version());
    if SYNCED.with(|k| k.borrow().as_ref() == Some(&key)) {
        return;
    }
    grammar::configure(grammar::Config { dialect: s.grammar_dialect, rules: grammar::rules_from_str(&s.grammar_rules), spelling, words: kn_ui::spell::words() }, ctx);
    SYNCED.with(|k| *k.borrow_mut() = Some(key));
}

/// A rule's name for people ("Repeated Words").
pub fn rule_title(rule: &str) -> String {
    if let Some(kind) = rule.strip_prefix("readability:") {
        return crate::readability::title(kind).to_string();
    }
    grammar::catalogue().and_then(|c| c.rule(rule).map(|r| r.label.clone())).unwrap_or_else(|| grammar::rule_label(rule))
}

pub fn dot(ui: &mut egui::Ui, c: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.0, c);
}

/// The card's frame (the toolbar popovers').
pub fn card_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(kn_ui::usertheme::color("panel-bg", theme::PANEL_BG()))
        .stroke(egui::Stroke::new(1.0, kn_ui::usertheme::color("control-border", theme::gray(0x48))))
        .corner_radius(10)
        .inner_margin(12)
        .shadow(egui::Shadow { offset: [0, 4], blur: 16, spread: 0, color: Color32::from_black_alpha(90) })
}

/// An ⓘ: its text on hover, and a click shows it (or hides it) under the title, `open` kept by
/// the caller. Drawn here at one size, brighter on hover.
pub fn info_button(ui: &mut egui::Ui, tip: &str, open: &mut bool) {
    let (r, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), egui::Sense::click());
    let c = if *open || resp.hovered() { theme::TEXT() } else { theme::TEXT_DIM() };
    theme::centered(ui.painter(), r.center(), "ⓘ", egui::FontId::proportional(13.0), c);
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let resp = if *open { resp } else { resp.on_hover_text(tip) };
    if resp.clicked() {
        *open = !*open;
    }
}

/// A plain button with an outline, drawn here (one size; hover only lightens it).
pub fn outline_button(ui: &mut egui::Ui, label: &str) -> egui::Response {
    let font = egui::FontId::proportional(13.5);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, theme::TEXT());
    let (r, resp) = ui.allocate_exact_size(vec2(galley.size().x + 28.0, 30.0), egui::Sense::click());
    let fill = if resp.is_pointer_button_down_on() {
        theme::TEXT().gamma_multiply(0.16)
    } else if resp.hovered() {
        theme::TEXT().gamma_multiply(0.09)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(r, 6.0, fill, egui::Stroke::new(1.0, kn_ui::usertheme::color("control-border", theme::gray(0x58))), egui::StrokeKind::Inside);
    ui.painter().galley(r.center() - galley.size() / 2.0, galley, theme::TEXT());
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A link in the accent colour, drawn here (one size; hover underlines it).
pub fn link_button(ui: &mut egui::Ui, label: &str, size: f32) -> egui::Response {
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(size), theme::ACCENT());
    let (r, resp) = ui.allocate_exact_size(galley.size() + vec2(0.0, 4.0), egui::Sense::click());
    let at = pos2(r.min.x, r.center().y - galley.size().y / 2.0);
    let w = galley.size();
    ui.painter().galley(at, galley, theme::ACCENT());
    if resp.hovered() {
        ui.painter().line_segment([pos2(at.x, at.y + w.y), pos2(at.x + w.x, at.y + w.y)], egui::Stroke::new(1.0, theme::ACCENT()));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A suggestion: a tinted pill in the issue's colour.
pub fn suggestion_button(ui: &mut egui::Ui, label: &str, c: Color32) -> egui::Response {
    // (drawn here: the theme's buttons grow and shrink on hover; this one only brightens)
    let text = if theme::is_light() { c.gamma_multiply(0.85) } else { c.linear_multiply(1.2) };
    let font = egui::FontId::new(13.5, egui::FontFamily::Name("bold".into()));
    let galley = ui.painter().layout_no_wrap(label.to_string(), font, text);
    let (r, resp) = ui.allocate_exact_size(galley.size() + vec2(20.0, 10.0), egui::Sense::click());
    let (fill, edge) = if resp.is_pointer_button_down_on() {
        (0.34, 0.8)
    } else if resp.hovered() {
        (0.24, 0.7)
    } else {
        (0.14, 0.45)
    };
    ui.painter().rect(r, 6.0, c.gamma_multiply(fill), egui::Stroke::new(1.0, c.gamma_multiply(edge)), egui::StrokeKind::Inside);
    ui.painter().galley(r.center() - galley.size() / 2.0, galley, text);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// What the card says: (tone, title, message, fixes as (label, action)).
pub fn card_content(pop: &Pop) -> (&'static str, String, String, Vec<(String, String)>) {
    match &pop.issue {
        Some(i) => {
            let fixes = i.fixes.iter().take(6).map(|f| (f.label(&pop.word), fix_action(pop.a, pop.b, f))).collect();
            (i.kind, rule_title(&i.rule), i.message.clone(), fixes)
        }
        None => {
            let fixes = pop.guesses.iter().take(6).map(|g| (g.clone(), format!("gfix:{}:{}:{g}", pop.a, pop.b))).collect();
            ("Spelling", "Spelling".into(), format!("“{}” isn’t in the dictionary.", pop.word), fixes)
        }
    }
}

/// What a Readability kind is (the card's ⓘ).
fn info_of(kind: &str) -> &'static str {
    match kind {
        "VeryHard" => "Very hard to read: a sentence of 14 words or more at reading grade 14 or higher. Readers lose the thread; split it or cut what isn’t needed.",
        "Hard" => "Hard to read: a sentence of 14 words or more at reading grade 10 to 13. Shorten it or split it.",
        "Adverb" => "Adverbs (words ending in -ly) often prop up a weak verb. Aim for one per three paragraphs or fewer. Hidden at first: the eye in the Weakeners card shows them.",
        "Passive" => "Passive voice hides who does the action (“was thrown”). Aim for one per five sentences or fewer.",
        "Qualifier" => "Qualifiers (“I think”, “maybe”, “just”) hedge what you say and weaken it.",
        "Intensifier" => "Intensifiers (“very”, “really”, “extremely”) add stress but little meaning.",
        "WeakVerb" => "A plain verb with an adverb (“ran quickly”), where one precise verb (“sprinted”) says it better.",
        "Filler" => "Fillers (“basically”, “of course”) add words without adding meaning.",
        "HiddenAction" => "Hidden actions turn a verb into a noun (“made a decision” for “decided”).",
        "Negative" => "Negative or indirect phrases (“did not remember” for “forgot”) make the reader work harder.",
        _ => "A plainer word or phrase says the same (from the US government’s plain-language word list).",
    }
}

/// The card of a clicked mark: above the words with a point at them (below near the top), its
/// title, an ⓘ and a close button, what's wrong, its fixes, then Ignore and the rule's switch.
pub fn popover(app: &mut App, ctx: &egui::Context) {
    let Some(mut pop) = app.grammar_pop.clone() else { return };
    let lines = crate::canvas::screen_rects(app, pop.a, pop.b);
    let (Some(first), true) = (lines.first().copied(), pop.version == app.version) else {
        app.grammar_pop = None;
        return;
    };
    // the marked words' bounds (a sentence over several lines: all of them)
    let anchor = lines.iter().fold(first, |u, r| u.union(*r));
    let (kind, title, message, fixes) = card_content(&pop);
    let col = grammar::kind_color(kind);
    let ours = crate::readability::is_ours(kind);
    let mut act: Option<String> = None;
    let mut close = false;
    const W: f32 = 320.0;
    // inside the canvas, under the toolbar: centred on the words, above them when there's room
    let view = app.canvas.view;
    let top = app.toolbar_band.map(|b| b.max.y.max(view.min.y)).unwrap_or(view.min.y) + 6.0;
    let h_key = egui::Id::unique("grammar-card-h");
    let h: f32 = ctx.data(|d| d.get_temp(h_key)).unwrap_or(190.0);
    let below = anchor.min.y - 14.0 - h < top;
    let x = (anchor.center().x - W / 2.0).clamp(view.min.x + 8.0, (view.max.x - 8.0 - W).max(view.min.x + 8.0));
    let pos = if below { pos2(x, anchor.max.y + 12.0) } else { pos2(x, anchor.min.y - 12.0 - h) };
    // (scrolled out of sight: it fades away, and back as the words return)
    let edge_y = if below { anchor.max.y } else { anchor.min.y };
    let seen = edge_y > top && edge_y < view.max.y - 4.0 && anchor.max.x > view.min.x && anchor.min.x < view.max.x;
    let alpha = ctx.animate_bool_with_time(egui::Id::unique("grammar-card-fade"), seen, 0.15);
    let area = egui::Area::new(egui::Id::unique("grammar-card")).order(egui::Order::Foreground).fixed_pos(pos).interactable(alpha > 0.5);
    let info_tip = if ours { info_of(kind).to_string() } else { format!("“{title}”: a rule of Harper, the grammar checker. Settings > Grammar lists them all.") };
    let info_key = egui::Id::unique(("grammar-card-info", pop.a, pop.b));
    let mut info_open: bool = ctx.data(|d| d.get_temp(info_key)).unwrap_or(false);
    let resp = area.show(ctx, |ui| {
        ui.multiply_opacity(alpha);
        card_frame().inner_margin(egui::Margin::same(16)).show(ui, |ui| {
            ui.set_width(W - 32.0);
            ui.spacing_mut().item_spacing = vec2(8.0, 10.0);
            ui.horizontal(|ui| {
                dot(ui, col);
                ui.label(RichText::new(if ours { title.clone() } else { grammar::kind_name(kind) }).size(16.0).strong());
                info_button(ui, &info_tip, &mut info_open);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (r, x) = ui.allocate_exact_size(vec2(26.0, 24.0), egui::Sense::click());
                    let c = if x.hovered() { theme::TEXT() } else { theme::TEXT_DIM() };
                    ui.painter().rect_stroke(r, 5.0, egui::Stroke::new(1.0, kn_ui::usertheme::color("control-border", theme::gray(0x58))), egui::StrokeKind::Inside);
                    let m = r.center();
                    for d in [vec2(4.5, 4.5), vec2(4.5, -4.5)] {
                        ui.painter().line_segment([m - d, m + d], egui::Stroke::new(1.5, c));
                    }
                    if x.on_hover_text("Close").clicked() {
                        close = true;
                    }
                });
            });
            if info_open {
                egui::Frame::new().fill(ui.visuals().extreme_bg_color).corner_radius(6).inner_margin(8).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&info_tip).size(12.5).color(theme::TEXT_DIM()));
                });
            }
            ui.label(RichText::new(&message).size(14.0).color(if ours { theme::TEXT_DIM() } else { theme::TEXT() }));
            if fixes.is_empty() && !ours {
                ui.label(RichText::new(if pop.issue.is_some() { "No suggestions" } else { "No Guesses Found" }).color(theme::TEXT_DIM()));
            }
            if !fixes.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    for (label, a) in &fixes {
                        // (ours: "Remove" alone, as the words are marked already)
                        let label = if ours && label.starts_with("Remove") { "Remove" } else { label.as_str() };
                        if suggestion_button(ui, label, col).clicked() {
                            act = Some(a.clone());
                        }
                    }
                });
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                let outlined = |ui: &mut egui::Ui, t: &str| outline_button(ui, t);
                let link = |ui: &mut egui::Ui, t: &str| link_button(ui, t, 13.0);
                match &pop.issue {
                    Some(i) => {
                        if outlined(ui, "Ignore").clicked() {
                            act = Some(format!("gignore:{}", i.ignore_key(&pop.para)));
                        }
                        if ours {
                            if link(ui, "Hide These Highlights").on_hover_text(format!("Hide every “{title}” highlight (the eye in its card shows them again)")).clicked() {
                                act = Some(format!("grule:{}", i.rule));
                            }
                        } else if link(ui, "Ignore Rule").on_hover_text(format!("Turn off “{title}” (Settings > Grammar)")).clicked() {
                            act = Some(format!("grule:{}", i.rule));
                        }
                        if i.tone == Tone::Spelling && !ours && link(ui, "Add to Dictionary").clicked() {
                            act = Some(format!("learn:{}", pop.word));
                        }
                    }
                    None => {
                        if outlined(ui, "Ignore").clicked() {
                            act = Some(format!("ignore:{}", pop.word));
                        }
                        if link(ui, "Add to Dictionary").clicked() {
                            act = Some(format!("learn:{}", pop.word));
                        }
                    }
                }
            });
        });
    });
    ctx.data_mut(|d| d.insert_temp(info_key, info_open));
    // the point at the words (at the first or last line's middle)
    let card = resp.response.rect;
    ctx.data_mut(|d| d.insert_temp(h_key, card.height()));
    let near = if below { *lines.last().unwrap_or(&first) } else { first };
    let tip_x = (if lines.len() > 1 { anchor.center().x } else { near.center().x }).clamp(card.min.x + 18.0, card.max.x - 18.0);
    let (base, tip) = if below { (card.min.y + 1.0, card.min.y - 8.0) } else { (card.max.y - 1.0, card.max.y + 8.0) };
    let p = ctx.layer_painter(resp.response.layer_id);
    let fill = kn_ui::usertheme::color("panel-bg", theme::PANEL_BG());
    p.add(egui::Shape::convex_polygon(vec![pos2(tip_x - 9.0, base), pos2(tip_x + 9.0, base), pos2(tip_x, tip)], fill.gamma_multiply(alpha), egui::Stroke::NONE));
    pop.age += 1;
    let (pressed, at, esc) = ctx.input(|i| (i.pointer.any_pressed(), i.pointer.interact_pos(), i.key_pressed(egui::Key::Escape)));
    app.grammar_pop = Some(pop.clone());
    if let Some(a) = act {
        crate::menus::menu_action(app, ctx, &a);
        app.grammar_pop = None;
    } else if close || esc || (pressed && pop.age > 1 && alpha > 0.5 && at.is_some_and(|p| !card.contains(p))) {
        app.grammar_pop = None;
    }
}

/// Settings > Grammar.
pub fn settings_tab(ui: &mut egui::Ui, s: &mut crate::settings::Settings) {
    kn_ui::settings_grid(ui, "settings-grammar", [16.0, 8.0], |ui| {
        ui.label("Grammar:");
        ui.vertical(|ui| {
            theme::checkbox(ui, &mut s.grammar, "Check grammar while typing");
            ui.label(RichText::new("Grammar and style by Harper. It runs on this computer: nothing you write leaves it.").small().weak());
        });
        ui.end_row();
        ui.label("English:");
        let auto = format!("Automatic ({})", grammar::DIALECTS[grammar::system_dialect() as usize]);
        let name = |i: u8| if i == 0 { auto.clone() } else { grammar::DIALECTS[i as usize].to_string() };
        theme::combo("grammar-dialect").selected_text(name(s.grammar_dialect)).width(200.0).show_ui(ui, |ui| {
            for i in 0..grammar::DIALECTS.len() as u8 {
                ui.selectable_value(&mut s.grammar_dialect, i, name(i));
            }
        });
        ui.end_row();
    });
    ui.add_space(6.0);
    let Some(cat) = grammar::catalogue() else {
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label("Loading Harper’s rules…");
        });
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
        return;
    };
    let mut rules = grammar::rules_from_str(&s.grammar_rules);
    let on = |rules: &std::collections::BTreeMap<String, bool>, r: &grammar::Rule| rules.get(&r.name).copied().unwrap_or(r.default);
    let total: usize = cat.groups.iter().map(|g| g.2.len()).sum();
    let count: usize = cat.groups.iter().flat_map(|g| g.2.iter()).filter(|r| on(&rules, r)).count();
    let find_key = egui::Id::unique("grammar-rule-find");
    let mut find: String = ui.data(|d| d.get_temp(find_key)).unwrap_or_default();
    ui.horizontal(|ui| {
        ui.label(theme::bold("Rules"));
        ui.label(RichText::new(format!("{count} of {total} on")).small().weak());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui.add_enabled(!rules.is_empty(), egui::Button::new("Restore Defaults")).clicked() {
                rules.clear();
            }
            ui.add(egui::TextEdit::singleline(&mut find).hint_text("Find a rule").desired_width(150.0));
        });
    });
    ui.data_mut(|d| d.insert_temp(find_key, find.clone()));
    let needle = find.trim().to_lowercase();
    let spelling_note = kn_ui::spell::dicts().is_some_and(|d| !d.is_empty());
    egui::ScrollArea::vertical().id_salt("grammar-rules").max_height(300.0).auto_shrink([false, true]).show(ui, |ui| {
        for (gi, (label, desc, list)) in cat.groups.iter().enumerate() {
            let shown: Vec<&grammar::Rule> = list.iter().filter(|r| needle.is_empty() || r.label.to_lowercase().contains(&needle) || r.description.to_lowercase().contains(&needle)).collect();
            if shown.is_empty() {
                continue;
            }
            let n_on = list.iter().filter(|r| on(&rules, r)).count();
            let id = format!("grammar-group-{gi}");
            // (closed at first; open while finding)
            let key = ui.scope_id().with(("disclosure", id.as_str()));
            if ui.data(|d| d.get_temp::<bool>(key)).is_none() {
                ui.data_mut(|d| d.insert_temp(key, false));
            }
            let open = theme::disclosure(ui, &id, &format!("{label}  ({n_on}/{})", list.len()), None) || !needle.is_empty();
            if !open {
                continue;
            }
            ui.label(RichText::new(desc).small().weak());
            ui.horizontal(|ui| {
                if ui.small_button("Turn All On").clicked() {
                    for r in list {
                        set(&mut rules, r, true);
                    }
                }
                if ui.small_button("Turn All Off").clicked() {
                    for r in list {
                        set(&mut rules, r, false);
                    }
                }
            });
            for r in shown {
                let mut v = on(&rules, r);
                let spell = r.name == "SpellCheck" && spelling_note;
                let resp = ui.add_enabled_ui(!spell, |ui| theme::checkbox(ui, &mut v, &r.label)).inner;
                let tip = if spell { format!("{}\n\nSpelling uses the system dictionaries (Check Spelling While Typing).", r.description) } else { r.description.clone() };
                if resp.on_hover_text(tip).changed() {
                    set(&mut rules, r, v);
                }
            }
        }
    });
    s.grammar_rules = grammar::rules_to_str(&rules);
    // the user's dictionary (shared with spelling)
    ui.add_space(8.0);
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(theme::bold("Dictionary"));
        ui.label(RichText::new("Words Learn Spelling and Add to Dictionary keep (Letters only)").small().weak());
    });
    let new_key = egui::Id::unique("grammar-new-word");
    let mut new: String = ui.data(|d| d.get_temp(new_key)).unwrap_or_default();
    ui.horizontal(|ui| {
        let r = ui.add(egui::TextEdit::singleline(&mut new).hint_text("Add a word").desired_width(200.0));
        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.add_enabled(!new.trim().is_empty(), egui::Button::new("Add")).clicked() || enter) && !new.trim().is_empty() {
            kn_ui::spell::learn(new.trim());
            new.clear();
        }
    });
    ui.data_mut(|d| d.insert_temp(new_key, new));
    let words = kn_ui::spell::words();
    if words.is_empty() {
        ui.label(RichText::new("No words yet.").weak());
    }
    egui::ScrollArea::vertical().id_salt("grammar-words").max_height(140.0).auto_shrink([false, true]).show(ui, |ui| {
        for w in words {
            ui.horizontal(|ui| {
                ui.label(&w);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.small_button("Remove").clicked() {
                        kn_ui::spell::forget(&w);
                    }
                });
            });
        }
    });
}

fn set(rules: &mut std::collections::BTreeMap<String, bool>, r: &grammar::Rule, v: bool) {
    if v == r.default {
        rules.remove(&r.name);
    } else {
        rules.insert(r.name.clone(), v);
    }
}
