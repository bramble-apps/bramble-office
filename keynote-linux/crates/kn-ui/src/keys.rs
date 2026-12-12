//! Settings > Shortcuts, the same in every app of the suite: every menu command by menu,
//! searchable, with its shortcut; click one and press keys to give it another, Esc to cancel,
//! Clear for none, and Restore Defaults for one or for all. A new combination is checked first:
//! another command that has it (swap or replace), the app's own keys outside the menus (Enter,
//! Tab and the arrows in a table), the desktop's and every app's habits (Ctrl+Q, Alt+F4, Ctrl+Y as
//! a second Redo), and keys that would break typing (a letter without Ctrl or Alt) are refused.
//!
//! Each app keeps its own commands, defaults and saved bindings (in its own settings file, as
//! `key:<command>=<shortcut>` lines: [`Bindings::to_text`] / [`Bindings::read`]) and calls
//! [`set_active`] when they load or change; its menus then show [`active`]'s shortcut, and its
//! key table fires it.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::RwLock;

use egui::{Event, Key, KeyboardShortcut, Modifiers};

use crate::theme;

/// A key with its modifiers, as the menus write it ("Ctrl+Shift+Z").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Chord {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

/// Keys that take Shift on most layouts: the same key with or without it.
const SHIFTED: &[Key] = &[Key::Plus, Key::Colon, Key::Pipe, Key::Questionmark, Key::Exclamationmark];

impl Chord {
    pub fn new(ctrl: bool, alt: bool, shift: bool, key: Key) -> Chord {
        let mut c = Chord { ctrl, alt, shift, key };
        // (Shift+[ arrives as "{"; the menus write it Shift+[)
        match c.key {
            Key::OpenCurlyBracket => (c.key, c.shift) = (Key::OpenBracket, true),
            Key::CloseCurlyBracket => (c.key, c.shift) = (Key::CloseBracket, true),
            k if SHIFTED.contains(&k) => c.shift = false,
            _ => {}
        }
        c
    }

    /// A key press as egui reports it.
    pub fn from_event(m: Modifiers, key: Key) -> Chord {
        Chord::new(m.command || m.ctrl, m.alt, m.shift, key)
    }

    /// "Ctrl+Shift+Z" (also "Ctrl++", "Ctrl+{"); None for Super (the desktop keeps those) or a
    /// key egui doesn't know.
    pub fn parse(s: &str) -> Option<Chord> {
        let (mut ctrl, mut alt, mut shift) = (false, false, false);
        let mut key = None;
        for p in s.split('+').filter(|p| !p.is_empty()) {
            match p {
                "Ctrl" => ctrl = true,
                "Alt" => alt = true,
                "Shift" => shift = true,
                "Super" => return None,
                k => key = Some(k),
            }
        }
        // "Ctrl++" splits into an empty last part
        let key = key.unwrap_or(if s.ends_with('+') { "+" } else { "" });
        let k = match key {
            "Left" => Key::ArrowLeft,
            "Right" => Key::ArrowRight,
            "Up" => Key::ArrowUp,
            "Down" => Key::ArrowDown,
            "+" => Key::Plus,
            "-" => Key::Minus,
            "=" => Key::Equals,
            "." => Key::Period,
            "," => Key::Comma,
            "\\" => Key::Backslash,
            "/" => Key::Slash,
            "[" => Key::OpenBracket,
            "]" => Key::CloseBracket,
            "{" => Key::OpenCurlyBracket,
            "}" => Key::CloseCurlyBracket,
            ";" => Key::Semicolon,
            ":" => Key::Colon,
            "'" => Key::Quote,
            "`" => Key::Backtick,
            "Esc" => Key::Escape,
            "" => return None,
            k => Key::from_name(k)?,
        };
        Some(Chord::new(ctrl, alt, shift, k))
    }

    /// The key's name as the menus write it.
    pub fn key_text(key: Key) -> &'static str {
        match key {
            Key::Minus => "-",
            Key::Quote => "'",
            Key::Escape => "Esc",
            Key::Colon | Key::Comma | Key::Period | Key::Plus | Key::Equals | Key::Semicolon | Key::Backslash | Key::Slash | Key::Pipe | Key::Questionmark | Key::Exclamationmark | Key::OpenBracket | Key::CloseBracket | Key::OpenCurlyBracket | Key::CloseCurlyBracket | Key::Backtick => key.symbol_or_name(),
            k => k.name(),
        }
    }

    pub fn text(&self) -> String {
        let mut s = String::new();
        for (on, m) in [(self.ctrl, "Ctrl+"), (self.alt, "Alt+"), (self.shift, "Shift+")] {
            if on {
                s.push_str(m);
            }
        }
        s.push_str(Chord::key_text(self.key));
        s
    }

    /// As egui matches it (Ctrl is Command off the Mac).
    pub fn shortcut(&self) -> KeyboardShortcut {
        let mut m = Modifiers::NONE;
        if self.ctrl {
            m |= Modifiers::COMMAND;
        }
        if self.alt {
            m |= Modifiers::ALT;
        }
        if self.shift {
            m |= Modifiers::SHIFT;
        }
        KeyboardShortcut::new(m, self.key)
    }

    fn bare(&self) -> bool {
        !self.ctrl && !self.alt
    }
}

/// Takes a press of exactly `c` from this frame's input (egui's own matching lets extra Alt or
/// Shift through, so Ctrl+Alt+T would run Ctrl+T's command).
pub fn consume(i: &mut egui::InputState, c: Chord) -> bool {
    let at = i.events.iter().position(|e| matches!(e, Event::Key { key, pressed: true, modifiers, .. } if *key == c.key && Chord::from_event(*modifiers, *key) == c));
    if let Some(at) = at {
        i.events.remove(at);
        // the character the same press typed (Alt+/ still sends "/"): a shortcut types nothing
        let next_key = i.events[at..].iter().position(|e| matches!(e, Event::Key { pressed: true, .. })).map_or(i.events.len(), |n| at + n);
        if let Some(t) = i.events[at..next_key].iter().position(|e| matches!(e, Event::Text(_))) {
            i.events.remove(at + t);
        }
    }
    at.is_some()
}

/// The shortcut text in the menus' form ("Ctrl+{" -> "Ctrl+Shift+["); None when it can't be read.
pub fn normalize(s: &str) -> Option<String> {
    Chord::parse(s).map(|c| c.text())
}

/// One command the page lists.
#[derive(Clone, Debug)]
pub struct Command {
    /// Its menu in the menu bar (the page's groups, in the order they come).
    pub menu: String,
    /// The name the app runs it by (unique; the saved bindings use it).
    pub name: String,
    /// What the page shows ("Font > Bold"): its place under the menu.
    pub label: String,
    pub default: Option<String>,
    /// Shown on the page (commands that don't work yet are still checked for conflicts).
    pub listed: bool,
}

/// A key the app uses outside its menus (Enter, Tab and the arrows in a table).
#[derive(Clone, Debug)]
pub struct Fixed {
    pub chord: String,
    /// What it does there ("adds a row below the selected cell").
    pub what: String,
}

impl Fixed {
    pub fn new(chord: &str, what: impl Into<String>) -> Fixed {
        Fixed { chord: chord.to_string(), what: what.into() }
    }
}

/// The keys every text field here uses with Ctrl or Alt (words, the text's ends).
pub fn text_keys() -> Vec<Fixed> {
    vec![
        Fixed::new("Ctrl+Left", "goes to the previous word in text"),
        Fixed::new("Ctrl+Right", "goes to the next word in text"),
        Fixed::new("Ctrl+Shift+Left", "selects to the previous word in text"),
        Fixed::new("Ctrl+Shift+Right", "selects to the next word in text"),
        Fixed::new("Ctrl+Home", "goes to the start of the text"),
        Fixed::new("Ctrl+End", "goes to the end of the text"),
        Fixed::new("Ctrl+Backspace", "deletes a word in text"),
        Fixed::new("Ctrl+Delete", "deletes a word in text"),
    ]
}

/// The custom shortcuts: command name -> shortcut ("" for none). Commands not in it keep their
/// default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bindings(BTreeMap<String, String>);

impl Bindings {
    /// The command's shortcut now (its custom one, else its default).
    pub fn shortcut(&self, cmd: &str, default: Option<&str>) -> Option<String> {
        match self.0.get(cmd) {
            Some(s) if s.is_empty() => None,
            Some(s) => Some(s.clone()),
            None => default.map(|d| normalize(d).unwrap_or_else(|| d.to_string())),
        }
    }

    pub fn chord(&self, cmd: &str, default: Option<&str>) -> Option<Chord> {
        self.shortcut(cmd, default).and_then(|s| Chord::parse(&s))
    }

    /// Give `cmd` this chord (None: no shortcut); its default again drops the custom entry.
    pub fn set(&mut self, cmd: &str, chord: Option<Chord>, default: Option<&str>) {
        if chord == default.and_then(Chord::parse) && (chord.is_some() || default.is_none()) {
            self.0.remove(cmd);
        } else {
            self.0.insert(cmd.to_string(), chord.map(|c| c.text()).unwrap_or_default());
        }
    }

    pub fn reset(&mut self, cmd: &str) {
        self.0.remove(cmd);
    }

    pub fn reset_all(&mut self) {
        self.0.clear();
    }

    pub fn is_custom(&self, cmd: &str) -> bool {
        self.0.contains_key(cmd)
    }

    /// How many commands have a custom shortcut.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Lines for a settings file: `key:<command>=<shortcut or none>` ('=' and '%' in a name
    /// written %3D / %25).
    pub fn to_text(&self) -> String {
        self.0.iter().map(|(k, v)| format!("key:{}={}\n", k.replace('%', "%25").replace('=', "%3D"), if v.is_empty() { "none" } else { v })).collect()
    }

    /// Takes a settings line's key and value if it is one of [`Bindings::to_text`]'s.
    pub fn read(&mut self, k: &str, v: &str) -> bool {
        let Some(name) = k.strip_prefix("key:") else { return false };
        let name = name.replace("%3D", "=").replace("%25", "%");
        if v == "none" {
            self.0.insert(name, String::new());
        } else if let Some(s) = normalize(v) {
            self.0.insert(name, s);
        }
        true
    }
}

static ACTIVE: RwLock<Bindings> = RwLock::new(Bindings(BTreeMap::new()));
static GENERATION: AtomicU64 = AtomicU64::new(0);

/// The app's bindings now (each app runs alone, so one set per process).
pub fn set_active(b: &Bindings) {
    let Ok(mut a) = ACTIVE.write() else { return };
    if *a != *b {
        *a = b.clone();
        GENERATION.fetch_add(1, Ordering::Relaxed);
    }
}

/// A command's shortcut with the active bindings.
pub fn active(cmd: &str, default: Option<&str>) -> Option<String> {
    match ACTIVE.read() {
        Ok(a) => a.shortcut(cmd, default),
        Err(_) => default.map(str::to_string),
    }
}

/// Whether the active bindings give `cmd` a custom shortcut (or none instead of its own): an
/// app's hard-wired keys for it step aside then.
pub fn active_custom(cmd: &str) -> bool {
    ACTIVE.read().is_ok_and(|a| a.is_custom(cmd))
}

/// The active bindings' custom shortcuts (for an app whose own key list fires the defaults).
pub fn active_customs() -> Vec<(String, Chord)> {
    match ACTIVE.read() {
        Ok(a) => a.0.iter().filter_map(|(k, v)| Some((k.clone(), Chord::parse(v)?))).collect(),
        Err(_) => Vec::new(),
    }
}

/// Goes up each time the active bindings change (key tables built from them rebuild then).
pub fn generation() -> u64 {
    GENERATION.load(Ordering::Relaxed)
}

/// What a new combination would run into.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Check {
    /// It can't be used at all (why).
    pub refused: Option<String>,
    /// Commands that have it now.
    pub taken: Vec<String>,
    /// The app's own keys that use it (what they do).
    pub fixed: Vec<String>,
    /// The desktop's or every app's habits it goes against.
    pub warnings: Vec<String>,
}

impl Check {
    pub fn is_clear(&self) -> bool {
        self.refused.is_none() && self.taken.is_empty() && self.fixed.is_empty() && self.warnings.is_empty()
    }
}

/// Combinations the desktop takes before any app sees them.
const DESKTOP_TAKES: &[(&str, &str)] = &[
    ("Alt+F4", "the desktop closes the window with it"),
    ("Alt+Tab", "the desktop switches windows with it"),
    ("Alt+Shift+Tab", "the desktop switches windows with it"),
    ("Ctrl+Alt+Delete", "the system keeps it"),
    ("Ctrl+Alt+Backspace", "the system keeps it"),
];

/// Combinations many desktops use: they may never reach the app.
const DESKTOP_USES: &[(&str, &str)] = &[
    ("Ctrl+Alt+Left", "switches workspaces on many desktops"),
    ("Ctrl+Alt+Right", "switches workspaces on many desktops"),
    ("Ctrl+Alt+Up", "switches workspaces on many desktops"),
    ("Ctrl+Alt+Down", "switches workspaces on many desktops"),
    ("Ctrl+Alt+T", "opens a terminal on many desktops"),
    ("Ctrl+Alt+L", "locks the screen on many desktops"),
    ("Ctrl+Alt+D", "shows the desktop on many desktops"),
    ("Alt+Space", "opens the window menu on many desktops"),
    ("Alt+F1", "opens the desktop's launcher on many desktops"),
    ("Alt+F2", "opens the desktop's run dialog on many desktops"),
    ("Alt+F7", "moves the window on many desktops"),
    ("Alt+F8", "resizes the window on many desktops"),
    ("Alt+F10", "maximizes the window on many desktops"),
];

/// What these do in nearly every app (and still do in text fields here).
const HABITS: &[(&str, &str)] = &[
    ("Ctrl+Q", "Quit"),
    ("Ctrl+W", "Close"),
    ("Ctrl+S", "Save"),
    ("Ctrl+Z", "Undo"),
    ("Ctrl+Shift+Z", "Redo"),
    ("Ctrl+Y", "Redo"),
    ("Ctrl+X", "Cut"),
    ("Ctrl+C", "Copy"),
    ("Ctrl+V", "Paste"),
    ("Ctrl+A", "Select All"),
];

/// Pairs that do the same thing: Ctrl+Y redoes as Ctrl+Shift+Z does.
const SAME: &[(&str, &str)] = &[("Ctrl+Y", "Ctrl+Shift+Z")];

/// Why a combination can never be a shortcut, if it can't.
pub fn refused(c: Chord) -> Option<String> {
    let t = c.text();
    if c.bare() {
        if c.key == Key::Escape {
            return Some("Esc cancels: it can't be a shortcut on its own.".into());
        }
        // (letters, digits, punctuation and Space type something)
        let typing = c.key.name().chars().count() == 1
            || matches!(
                c.key,
                Key::Space | Key::Colon | Key::Comma | Key::Minus | Key::Period | Key::Plus | Key::Equals | Key::Semicolon | Key::Backslash | Key::Slash | Key::Pipe | Key::Questionmark | Key::Exclamationmark | Key::OpenBracket | Key::CloseBracket | Key::OpenCurlyBracket | Key::CloseCurlyBracket | Key::Backtick | Key::Quote
            );
        if typing {
            return Some(format!("{t} on its own would run the command instead of typing: add Ctrl or Alt."));
        }
        if matches!(c.key, Key::Enter | Key::Tab | Key::Backspace | Key::Delete | Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown | Key::Home | Key::End | Key::PageUp | Key::PageDown) {
            return Some(format!("{t} moves or edits in text and tables: add Ctrl or Alt."));
        }
    }
    DESKTOP_TAKES.iter().find(|(s, _)| Chord::parse(s) == Some(c)).map(|(_, why)| format!("{t} can't be used: {why}."))
}

/// What giving `cmd` the combination `c` would run into, with the bindings `b`.
pub fn check(c: Chord, cmd: &str, commands: &[Command], b: &Bindings, fixed: &[Fixed]) -> Check {
    let mut out = Check { refused: refused(c), ..Default::default() };
    if out.refused.is_some() {
        return out;
    }
    let t = c.text();
    for k in commands {
        if k.name != cmd && b.chord(&k.name, k.default.as_deref()) == Some(c) {
            out.taken.push(k.name.clone());
        }
    }
    for f in fixed {
        if Chord::parse(&f.chord) == Some(c) {
            out.fixed.push(f.what.clone());
        }
    }
    for (s, why) in DESKTOP_USES {
        if Chord::parse(s) == Some(c) {
            out.warnings.push(format!("{t} {why}; it may never reach the app."));
        }
    }
    // (none for the command that has it by default: Quit on Ctrl+Q)
    let own = commands.iter().find(|k| k.name == cmd).and_then(|k| k.default.as_deref()).and_then(Chord::parse);
    let same = |a: Chord| own == Some(a) || SAME.iter().any(|(x, y)| [Chord::parse(x), Chord::parse(y)].contains(&Some(a)) && [Chord::parse(x), Chord::parse(y)].contains(&own));
    if !same(c) {
        if let Some((_, role)) = HABITS.iter().find(|(s, _)| Chord::parse(s) == Some(c)) {
            out.warnings.push(format!("{t} is {role} in nearly every app, and stays {role} in text fields here."));
        }
        for (a, b2) in SAME {
            if Chord::parse(a) == Some(c) {
                out.warnings.push(format!("{t} also redoes (as {b2} does) while editing text and on the canvas."));
            }
        }
    }
    out
}

fn default_of<'a>(commands: &'a [Command], cmd: &str) -> Option<&'a str> {
    commands.iter().find(|k| k.name == cmd).and_then(|k| k.default.as_deref())
}

/// The page's own state between frames.
#[derive(Clone, Default)]
struct State {
    query: String,
    /// The command whose field is waiting for keys.
    recording: Option<String>,
    /// A combination waiting on the conflict prompt: command, chord, what it runs into.
    pending: Option<(String, Chord, Check)>,
    /// Menus opened on the page.
    open: Vec<String>,
}

fn recording_id() -> egui::Id {
    egui::Id::unique("kn-keys-recording")
}

/// Whether a shortcut field is waiting for keys (or its prompt is up): Esc and the app's own
/// shortcuts are the field's then.
pub fn recording(ctx: &egui::Context) -> bool {
    let now = ctx.cumulative_frame_nr();
    ctx.data(|d| d.get_temp::<u64>(recording_id())).is_some_and(|f| f + 1 >= now)
}

/// Removes the text a press of one of `customs` typed (the Text event after its key event).
fn drop_shortcut_text(events: &mut Vec<Event>, customs: &[(String, Chord)]) {
    let mut k = 0;
    while k < events.len() {
        if let Event::Key { key, pressed: true, modifiers, .. } = &events[k] {
            let c = Chord::from_event(*modifiers, *key);
            if customs.iter().any(|(_, x)| *x == c) {
                let next_key = events[k + 1..].iter().position(|e| matches!(e, Event::Key { pressed: true, .. })).map_or(events.len(), |n| k + 1 + n);
                if let Some(t) = events[k + 1..next_key].iter().position(|e| matches!(e, Event::Text(_))) {
                    events.remove(k + 1 + t);
                }
            }
        }
        k += 1;
    }
}

/// Ctrl, Shift, Alt, Super and the lock keys on their own (egui reports them as keys): never a
/// shortcut by themselves.
fn is_modifier(key: Key) -> bool {
    matches!(key, Key::ShiftLeft | Key::ShiftRight | Key::ControlLeft | Key::ControlRight | Key::AltLeft | Key::AltRight | Key::SuperLeft | Key::SuperRight | Key::CapsLock | Key::NumLock | Key::ScrollLock)
}

#[derive(Clone)]
enum Press {
    Cancel,
    Chord(Chord),
}

fn press_id() -> egui::Id {
    egui::Id::unique("kn-keys-press")
}

/// Called first thing each frame (`kn_ui::begin_frame`): while a shortcut field waits for keys,
/// its press is taken here, before the app's menus and shortcut handlers can act on it (they
/// ran Ctrl+B, Ctrl+Shift+K… as commands, so only a bare key ever reached the field).
pub fn begin_frame(ctx: &egui::Context) {
    if !recording(ctx) {
        // a custom shortcut's press (Alt+/) also typed its character, and some apps read typing
        // before their shortcuts: drop the character now, keep the press for the shortcut
        let customs = active_customs();
        if !customs.is_empty() {
            ctx.input_mut(|i| drop_shortcut_text(&mut i.events, &customs));
        }
        return;
    }
    if let Some(p) = take_press_from(ctx) {
        ctx.data_mut(|d| d.insert_temp(press_id(), p));
    }
}

/// The first key press this frame; every key and text event is taken so nothing else acts on it.
fn take_press(ui: &egui::Ui) -> Option<Press> {
    // the press begin_frame kept, else one still in this frame's input
    let kept = ui.ctx().data_mut(|d| {
        let p = d.get_temp::<Press>(press_id());
        d.remove::<Press>(press_id());
        p
    });
    kept.or_else(|| take_press_from(ui.ctx()))
}

fn take_press_from(ctx: &egui::Context) -> Option<Press> {
    ctx.input_mut(|i| {
        let mut out = None;
        let mut clip = None;
        i.events.retain(|e| match e {
            Event::Key { key, pressed, modifiers, .. } => {
                // (a modifier pressed on its own is reported as a key too: wait for the key it goes with)
                if *pressed && out.is_none() && !matches!(key, Key::Copy | Key::Cut | Key::Paste) && !is_modifier(*key) {
                    out = Some(if *key == Key::Escape && !modifiers.any() { Press::Cancel } else { Press::Chord(Chord::from_event(*modifiers, *key)) });
                }
                false
            }
            // (Ctrl+C / X / V may come only as these)
            Event::Copy => {
                clip = clip.or(Some(Key::C));
                false
            }
            Event::Cut => {
                clip = clip.or(Some(Key::X));
                false
            }
            Event::Paste(_) => {
                clip = clip.or(Some(Key::V));
                false
            }
            Event::Text(_) => false,
            _ => true,
        });
        out.or(clip.map(|k| Press::Chord(Chord::new(true, false, false, k))))
    })
}

/// A collapsible menu header: chevron, the menu's name in bold, how many are custom.
fn header(ui: &mut egui::Ui, title: &str, open: bool, custom: usize) -> bool {
    ui.add_space(2.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 26.0), egui::Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::DisclosureTriangle, true, open, title));
    let p = ui.painter();
    let c = egui::pos2(rect.min.x + 6.0, rect.center().y);
    let s = egui::Stroke::new(1.4, theme::TEXT_DIM());
    if open {
        p.line(vec![egui::pos2(c.x - 3.5, c.y - 2.0), egui::pos2(c.x, c.y + 2.0), egui::pos2(c.x + 3.5, c.y - 2.0)], s);
    } else {
        p.line(vec![egui::pos2(c.x - 2.0, c.y - 3.5), egui::pos2(c.x + 2.0, c.y), egui::pos2(c.x - 2.0, c.y + 3.5)], s);
    }
    p.text(egui::pos2(rect.min.x + 20.0, rect.center().y), egui::Align2::LEFT_CENTER, title, egui::FontId::new(14.0, egui::FontFamily::Name("bold".into())), theme::TEXT());
    if custom > 0 {
        p.text(egui::pos2(rect.max.x - 4.0, rect.center().y), egui::Align2::RIGHT_CENTER, format!("{custom} changed"), egui::FontId::proportional(12.0), theme::TEXT_DIM());
    }
    resp.clicked()
}

/// The shortcut field: the combination in a rounded box (accent-outlined while waiting for keys).
fn field(ui: &mut egui::Ui, text: &str, recording: bool, custom: bool) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(128.0, 22.0), egui::Sense::click());
    let hover = resp.hovered() && !recording;
    let fill = if hover { crate::usertheme::color("control-hover-bg", theme::gray(0x44)) } else { theme::CONTROL_BG() };
    let p = ui.painter();
    p.rect_filled(r, 5.0, fill);
    let stroke = if recording { egui::Stroke::new(2.0, theme::ACCENT()) } else { egui::Stroke::new(1.0, theme::SEPARATOR()) };
    p.rect_stroke(r, 5.0, stroke, egui::StrokeKind::Inside);
    let (t, font, col) = if recording {
        ("Type a shortcut".to_string(), egui::FontId::proportional(12.0), theme::TEXT_DIM())
    } else if text.is_empty() {
        ("None".to_string(), egui::FontId::proportional(12.0), theme::TEXT_DIM())
    } else if custom {
        (text.to_string(), egui::FontId::new(13.0, egui::FontFamily::Name("bold".into())), theme::TEXT())
    } else {
        (text.to_string(), egui::FontId::proportional(13.0), theme::TEXT())
    };
    p.text(r.center(), egui::Align2::CENTER_CENTER, t, font, col);
    let (what, name) = (if text.is_empty() { "None" } else { text }, "Shortcut");
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{name}: {what}")));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small round icon button (Restore Default).
fn icon_button(ui: &mut egui::Ui, icon: crate::icons::Icon, tip: &str) -> bool {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(22.0, 22.0), egui::Sense::click());
    if resp.hovered() {
        ui.painter().circle_filled(r.center(), 11.0, crate::usertheme::color("control-hover-bg", theme::gray(0x44)));
    }
    crate::icons::draw(ui.painter(), r.shrink(4.0), icon, theme::TEXT_DIM());
    let tip = tip.to_string();
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip.clone()));
    resp.on_hover_text(tip).clicked()
}

/// What `name` is called on the page ("Format > Font > Bold").
fn full_name(commands: &[Command], name: &str) -> String {
    commands.iter().find(|k| k.name == name).map(|k| format!("{} > {}", k.menu, k.label)).unwrap_or_else(|| name.to_string())
}

/// Settings > Shortcuts: the commands by menu with their shortcuts, editable. `id` keeps the
/// page's state apart; `fixed` are the app's keys outside the menus. Returns whether `b` changed.
pub fn page(ui: &mut egui::Ui, id: &str, commands: &[Command], fixed: &[Fixed], b: &mut Bindings) -> bool {
    let key = egui::Id::unique(("kn-keys", id));
    let mut st: State = ui.data(|d| d.get_temp(key)).unwrap_or_default();
    let before = b.clone();
    if let Some(cmd) = st.recording.clone() {
        match take_press(ui) {
            Some(Press::Cancel) => st.recording = None,
            Some(Press::Chord(c)) => {
                st.recording = None;
                let def = default_of(commands, &cmd);
                if b.chord(&cmd, def) != Some(c) {
                    let chk = check(c, &cmd, commands, b, fixed);
                    if chk.is_clear() {
                        b.set(&cmd, Some(c), def);
                    } else {
                        st.pending = Some((cmd, c, chk));
                    }
                }
            }
            None => {}
        }
    } else if st.pending.is_some() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        st.pending = None;
    }
    ui.horizontal(|ui| {
        let n = b.len();
        let w = (ui.available_width() - 150.0).max(120.0);
        ui.add(egui::TextEdit::singleline(&mut st.query).hint_text("Search").desired_width(w));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let tip = if n == 0 { "Every shortcut is its default.".to_string() } else { format!("{n} {} changed", if n == 1 { "shortcut" } else { "shortcuts" }) };
            if ui.add_enabled(n > 0, egui::Button::new("Restore Defaults")).on_hover_text(tip).on_disabled_hover_text("Every shortcut is its default.").clicked() {
                b.reset_all();
                st.pending = None;
                st.recording = None;
            }
        });
    });
    ui.label(egui::RichText::new("Click a shortcut, then press the new keys (Esc cancels).").small().weak());
    ui.add_space(4.0);
    let q = st.query.trim().to_lowercase();
    let mut menus: Vec<&str> = Vec::new();
    for c in commands.iter().filter(|c| c.listed) {
        if !menus.contains(&c.menu.as_str()) {
            menus.push(&c.menu);
        }
    }
    let mut shown = 0;
    for m in menus {
        let rows: Vec<&Command> = commands
            .iter()
            .filter(|c| c.listed && c.menu == m)
            .filter(|c| q.is_empty() || c.label.to_lowercase().contains(&q) || c.menu.to_lowercase().contains(&q) || b.shortcut(&c.name, c.default.as_deref()).is_some_and(|s| s.to_lowercase().contains(&q)))
            .collect();
        if rows.is_empty() {
            continue;
        }
        shown += rows.len();
        let busy = rows.iter().any(|c| st.recording.as_deref() == Some(&c.name) || st.pending.as_ref().is_some_and(|p| p.0 == c.name));
        let open = !q.is_empty() || busy || st.open.iter().any(|o| o == m);
        let custom = rows.iter().filter(|c| b.is_custom(&c.name)).count();
        if header(ui, m, open, custom) && q.is_empty() && !busy {
            if open {
                st.open.retain(|o| o != m);
            } else {
                st.open.push(m.to_string());
            }
        }
        if !open {
            continue;
        }
        for c in rows {
            row(ui, c, commands, b, &mut st);
        }
        ui.add_space(4.0);
    }
    if shown == 0 {
        ui.label(egui::RichText::new(format!("No commands match “{}”.", st.query.trim())).weak());
    }
    if st.recording.is_some() || st.pending.is_some() {
        let now = ui.ctx().cumulative_frame_nr();
        ui.data_mut(|d| d.insert_temp(recording_id(), now));
        ui.ctx().request_repaint();
    }
    ui.data_mut(|d| d.insert_temp(key, st));
    *b != before
}

/// One command: its name, its shortcut field, and Restore Default when it has a custom one;
/// under it the conflict prompt when its new combination is waiting on one.
fn row(ui: &mut egui::Ui, c: &Command, commands: &[Command], b: &mut Bindings, st: &mut State) {
    let cur = b.shortcut(&c.name, c.default.as_deref());
    let custom = b.is_custom(&c.name);
    let rec = st.recording.as_deref() == Some(c.name.as_str());
    ui.horizontal(|ui| {
        ui.set_min_height(26.0);
        ui.add_space(20.0);
        let w = (ui.available_width() - 200.0).max(60.0);
        ui.allocate_ui_with_layout(egui::vec2(w, 22.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_width(w);
            ui.add(egui::Label::new(&c.label).truncate());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // (Clear while waiting for keys, else Restore Default when changed: one slot)
            ui.allocate_ui_with_layout(egui::vec2(44.0, 22.0), egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.set_width(44.0);
                if rec {
                    if ui.small_button("Clear").on_hover_text("No shortcut").clicked() {
                        b.set(&c.name, None, c.default.as_deref());
                        st.recording = None;
                    }
                } else if custom {
                    let d = c.default.as_deref().and_then(normalize).unwrap_or_else(|| "none".into());
                    if icon_button(ui, crate::icons::Icon::Undo, &format!("Restore Default ({d})")) {
                        b.reset(&c.name);
                        st.pending = None;
                    }
                }
            });
            let r = field(ui, cur.as_deref().unwrap_or(""), rec, custom);
            if r.clicked() {
                st.recording = if rec { None } else { Some(c.name.clone()) };
                st.pending = None;
            }
        });
    });
    let Some((cmd, chord, chk)) = st.pending.clone() else { return };
    if cmd != c.name {
        return;
    }
    let t = chord.text();
    egui::Frame::new().fill(theme::CONTROL_BG()).stroke(egui::Stroke::new(1.0, theme::ACCENT())).corner_radius(6.0).inner_margin(8.0).outer_margin(egui::Margin { left: 20, right: 0, top: 2, bottom: 6 }).show(ui, |ui| {
        ui.set_width(ui.available_width());
        for n in &chk.taken {
            ui.label(format!("{t} is already the shortcut for {}.", full_name(commands, n)));
        }
        for f in &chk.fixed {
            ui.label(format!("{t} also {f}."));
        }
        for w in &chk.warnings {
            ui.label(egui::RichText::new(w).weak());
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let def = c.default.as_deref();
            let mut done = false;
            if !chk.taken.is_empty() {
                // Swap: the other command takes this one's old shortcut
                if let (Some(old), [other]) = (b.chord(&c.name, def), chk.taken.as_slice()) {
                    if ui.button("Swap").on_hover_text(format!("{} gets {}", full_name(commands, other), old.text())).clicked() {
                        b.set(other, Some(old), default_of(commands, other));
                        b.set(&c.name, Some(chord), def);
                        done = true;
                    }
                }
                let tip = if chk.taken.len() == 1 { format!("{} is left without a shortcut", full_name(commands, &chk.taken[0])) } else { "They are left without a shortcut".into() };
                if ui.button("Replace").on_hover_text(tip).clicked() {
                    for o in &chk.taken {
                        b.set(o, None, default_of(commands, o));
                    }
                    b.set(&c.name, Some(chord), def);
                    done = true;
                }
            } else if ui.button("Use Anyway").clicked() {
                b.set(&c.name, Some(chord), def);
                done = true;
            }
            if ui.button("Cancel").clicked() {
                done = true;
            }
            if done {
                st.pending = None;
            }
        });
    });
}

/// A combination waiting on the conflict prompt of a front end that draws the page itself
/// ([`data`] / [`act`]): command, chord, what it runs into.
static PENDING: RwLock<Option<(String, Chord, Check)>> = RwLock::new(None);

/// Settings > Shortcuts as data, for front ends that draw the page themselves (the Android
/// apps): every listed command by menu with its shortcut now, its default and whether it's
/// custom; how many are custom; and the conflict prompt waiting on an answer, if any (what the
/// combination runs into, and whether Swap is offered).
pub fn data(commands: &[Command], b: &Bindings) -> serde_json::Value {
    use serde_json::json;
    let rows: Vec<serde_json::Value> = commands
        .iter()
        .filter(|c| c.listed)
        .map(|c| json!({"menu": c.menu, "name": c.name, "label": c.label, "shortcut": b.shortcut(&c.name, c.default.as_deref()), "default": c.default.as_deref().map(|d| normalize(d).unwrap_or_else(|| d.to_string())), "custom": b.is_custom(&c.name)}))
        .collect();
    let pending = PENDING.read().ok().and_then(|p| p.clone()).map(|(cmd, chord, chk)| {
        let t = chord.text();
        let mut lines: Vec<String> = chk.taken.iter().map(|n| format!("{t} is already the shortcut for {}.", full_name(commands, n))).collect();
        lines.extend(chk.fixed.iter().map(|f| format!("{t} also {f}.")));
        let def = default_of(commands, &cmd);
        let swap = match (b.chord(&cmd, def), chk.taken.as_slice()) {
            (Some(old), [other]) => Some(format!("{} gets {}", full_name(commands, other), old.text())),
            _ => None,
        };
        json!({"name": cmd, "chord": t, "refused": chk.refused, "lines": lines, "warnings": chk.warnings, "taken": !chk.taken.is_empty(), "swap": swap})
    });
    json!({"commands": rows, "changed": b.len(), "pending": pending})
}

/// A change on a front end's Shortcuts page ([`data`]): `{"op": …, "name": command, "chord":
/// "Ctrl+Alt+K"}`. `press` gives the command the combination (checked first: a conflict waits
/// on the prompt, answered by `swap`, `replace`, `use` or `cancel`); `clear` leaves it without
/// one; `reset` and `resetAll` restore defaults. Returns whether `b` changed.
pub fn act(commands: &[Command], fixed: &[Fixed], b: &mut Bindings, v: &serde_json::Value) -> bool {
    let before = b.clone();
    let op = v.get("op").and_then(|x| x.as_str()).unwrap_or_default();
    let name = v.get("name").and_then(|x| x.as_str()).unwrap_or_default().to_string();
    let pending = PENDING.read().ok().and_then(|p| p.clone());
    let mut keep_pending = false;
    match op {
        "press" => {
            let def = default_of(commands, &name);
            match v.get("chord").and_then(|x| x.as_str()).and_then(Chord::parse) {
                Some(c) if b.chord(&name, def) != Some(c) => {
                    let chk = check(c, &name, commands, b, fixed);
                    if chk.is_clear() {
                        b.set(&name, Some(c), def);
                    } else {
                        if let Ok(mut p) = PENDING.write() {
                            *p = Some((name, c, chk));
                        }
                        keep_pending = true;
                    }
                }
                _ => {}
            }
        }
        "clear" => b.set(&name, None, default_of(commands, &name)),
        "reset" => b.reset(&name),
        "resetAll" => b.reset_all(),
        "swap" | "replace" | "use" => {
            if let Some((cmd, chord, chk)) = pending {
                let def = default_of(commands, &cmd);
                if op == "swap" {
                    if let (Some(old), [other]) = (b.chord(&cmd, def), chk.taken.as_slice()) {
                        b.set(other, Some(old), default_of(commands, other));
                    }
                } else if op == "replace" {
                    for o in &chk.taken {
                        b.set(o, None, default_of(commands, o));
                    }
                }
                if chk.refused.is_none() {
                    b.set(&cmd, Some(chord), def);
                }
            }
        }
        _ => {}
    }
    if !keep_pending {
        if let Ok(mut p) = PENDING.write() {
            *p = None;
        }
    }
    *b != before
}

/// A hardware keyboard's press on a front end that isn't egui ("Alt+/", "Ctrl+Shift+K"): the
/// command among `commands` that has it now (its custom shortcut, else its default), if any.
pub fn command_for(chord: &str, commands: &[Command]) -> Option<String> {
    let c = Chord::parse(chord)?;
    let b = ACTIVE.read().ok()?.clone();
    commands.iter().find(|k| b.chord(&k.name, k.default.as_deref()) == Some(c)).map(|k| k.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(menu: &str, name: &str, default: Option<&str>) -> Command {
        Command { menu: menu.into(), name: name.into(), label: name.into(), default: default.map(str::to_string), listed: true }
    }

    fn cmds() -> Vec<Command> {
        vec![cmd("Edit", "Undo", Some("Ctrl+Z")), cmd("Edit", "Redo", Some("Ctrl+Shift+Z")), cmd("Format", "Font > Bold", Some("Ctrl+B")), cmd("Format", "Font > Italic", Some("Ctrl+I")), cmd("Values", "Quit Values", Some("Ctrl+Q")), cmd("View", "Show Rulers", None)]
    }

    fn c(s: &str) -> Chord {
        Chord::parse(s).unwrap()
    }

    #[test]
    fn parse_and_text_round_trip() {
        for s in ["Ctrl+Shift+Z", "Ctrl+Alt+N", "Ctrl++", "Ctrl+-", "Ctrl+=", "Alt+Enter", "F2", "Ctrl+Shift+[", "Ctrl+,", "Ctrl+Left", "Ctrl+Space"] {
            assert_eq!(c(s).text(), s, "{s}");
        }
        // the menus' "{" is Shift+[
        assert_eq!(c("Ctrl+{"), c("Ctrl+Shift+["));
        // (Shift is part of +)
        assert_eq!(Chord::from_event(Modifiers::COMMAND | Modifiers::SHIFT, Key::Plus), c("Ctrl++"));
        assert_eq!(Chord::parse("Ctrl+Super+F"), None);
        assert_eq!(c("Ctrl+Shift+Z").shortcut(), KeyboardShortcut::new(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z));
    }

    /// A field waiting for keys gets Ctrl+Shift+K even though the app's shortcut handler (run
    /// before the settings window is drawn) would take that combination.
    #[test]
    fn field_gets_modified_keys_before_app_shortcuts() {
        let ctx = egui::Context::default();
        let k = cmds();
        let mut b = Bindings::default();
        let key = egui::Id::unique(("kn-keys", "t"));
        ctx.data_mut(|d| d.insert_temp(key, State { recording: Some("Show Rulers".into()), ..Default::default() }));
        let mut frame = |events: Vec<Event>, b: &mut Bindings| {
            let input = egui::RawInput { events, ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| {
                crate::begin_frame(ui.ctx());
                // the app's own shortcuts, as every app runs them before its windows
                let mods = Modifiers::COMMAND | Modifiers::SHIFT;
                ui.ctx().input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(mods, Key::K)));
                ui.ctx().input_mut(|i| i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, Key::B)));
                page(ui, "t", &k, &[], b);
            });
            out.textures_delta.clear();
        };
        frame(vec![], &mut b);
        let m = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::SHIFT;
        frame(vec![Event::Key { key: Key::K, physical_key: None, pressed: true, repeat: false, modifiers: m }], &mut b);
        frame(vec![], &mut b);
        assert_eq!(b.chord("Show Rulers", None), Some(c("Ctrl+Shift+K")));
        // and a three-key one with Alt
        ctx.data_mut(|d| d.insert_temp(key, State { recording: Some("Show Rulers".into()), ..Default::default() }));
        frame(vec![], &mut b);
        let m = Modifiers::CTRL | Modifiers::COMMAND | Modifiers::ALT;
        frame(vec![Event::Key { key: Key::R, physical_key: None, pressed: true, repeat: false, modifiers: m }], &mut b);
        frame(vec![], &mut b);
        assert_eq!(b.chord("Show Rulers", None), Some(c("Ctrl+Alt+R")));
        // a real keyboard: Ctrl, then Shift, each its own frame and its own key event, then L
        ctx.data_mut(|d| d.insert_temp(key, State { recording: Some("Show Rulers".into()), ..Default::default() }));
        frame(vec![], &mut b);
        let ev = |key, modifiers| Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        frame(vec![ev(Key::ControlLeft, ctrl)], &mut b);
        frame(vec![], &mut b);
        assert_eq!(b.chord("Show Rulers", None), Some(c("Ctrl+Alt+R")), "Ctrl alone must not be taken");
        frame(vec![ev(Key::ShiftLeft, ctrl | Modifiers::SHIFT)], &mut b);
        frame(vec![ev(Key::L, ctrl | Modifiers::SHIFT)], &mut b);
        frame(vec![], &mut b);
        assert_eq!(b.chord("Show Rulers", None), Some(c("Ctrl+Shift+L")));
    }

    /// At the frame's start, a custom shortcut's typed character goes; other typing stays.
    #[test]
    fn frame_start_drops_custom_shortcut_text() {
        let alt = Modifiers::ALT;
        let mut events = vec![
            Event::Key { key: Key::Slash, physical_key: None, pressed: true, repeat: false, modifiers: alt },
            Event::Text("/".into()),
            Event::Key { key: Key::Slash, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE },
            Event::Text("/".into()),
        ];
        drop_shortcut_text(&mut events, &[("Insert Date & Time".into(), c("Alt+/"))]);
        let texts = events.iter().filter(|e| matches!(e, Event::Text(_))).count();
        assert_eq!(texts, 1, "the plain / typed after it stays");
        assert_eq!(events.len(), 3, "both key presses stay for the shortcut handlers");
    }

    /// A shortcut with Alt (Alt+/ for the date) takes the "/" its press typed too.
    #[test]
    fn consume_takes_the_typed_character() {
        let ctx = egui::Context::default();
        let alt = Modifiers::ALT;
        let events = vec![
            Event::Key { key: Key::Slash, physical_key: None, pressed: true, repeat: false, modifiers: alt },
            Event::Text("/".into()),
            Event::Key { key: Key::A, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE },
            Event::Text("a".into()),
        ];
        let mut out = ctx.run_ui(egui::RawInput { events, ..Default::default() }, |ui| {
            assert!(ui.ctx().input_mut(|i| consume(i, c("Alt+/"))));
            let texts: Vec<String> = ui.ctx().input(|i| i.events.iter().filter_map(|e| if let Event::Text(t) = e { Some(t.clone()) } else { None }).collect());
            // the "a" typed after it stays
            assert_eq!(texts, vec!["a".to_string()]);
        });
        out.textures_delta.clear();
    }

    #[test]
    fn free_combination_is_clear() {
        let k = cmds();
        assert!(check(c("Ctrl+Alt+K"), "Show Rulers", &k, &Bindings::default(), &[]).is_clear());
    }

    #[test]
    fn taken_by_another_command() {
        let k = cmds();
        let chk = check(c("Ctrl+B"), "Show Rulers", &k, &Bindings::default(), &[]);
        assert_eq!(chk.taken, vec!["Font > Bold".to_string()]);
        // its own shortcut isn't a conflict
        assert!(check(c("Ctrl+B"), "Font > Bold", &k, &Bindings::default(), &[]).taken.is_empty());
        // once Bold has moved, Ctrl+B is free; Bold's new combination is taken
        let mut b = Bindings::default();
        b.set("Font > Bold", Some(c("Ctrl+Alt+B")), Some("Ctrl+B"));
        assert!(check(c("Ctrl+B"), "Show Rulers", &k, &b, &[]).is_clear());
        assert_eq!(check(c("Ctrl+Alt+B"), "Show Rulers", &k, &b, &[]).taken, vec!["Font > Bold".to_string()]);
    }

    #[test]
    fn fixed_keys_conflict() {
        let k = cmds();
        let fixed = [Fixed::new("Alt+Enter", "inserts a line break in a cell"), Fixed::new("Ctrl+Down", "goes to the table's last row")];
        let chk = check(c("Alt+Enter"), "Show Rulers", &k, &Bindings::default(), &fixed);
        assert_eq!(chk.fixed, vec!["inserts a line break in a cell".to_string()]);
        assert!(chk.taken.is_empty());
    }

    #[test]
    fn refuses_typing_and_desktop_keys() {
        for s in ["K", "Shift+K", "5", "Space", "Shift+/", "Enter", "Tab", "Shift+Left", "Esc", "Alt+F4", "Alt+Tab"] {
            assert!(refused(c(s)).is_some(), "{s}");
        }
        for s in ["F5", "Shift+F3", "Ctrl+K", "Alt+K", "Ctrl+Enter", "Alt+Left", "Delete+Ctrl"] {
            assert!(refused(c(s)).is_none(), "{s}");
        }
        let chk = check(c("K"), "Show Rulers", &cmds(), &Bindings::default(), &[]);
        assert!(chk.refused.is_some() && chk.taken.is_empty());
    }

    #[test]
    fn warns_on_habits_and_redo_pair() {
        let k = cmds();
        let b = Bindings::default();
        // Ctrl+Q: Quit's (and taken by it)
        let chk = check(c("Ctrl+Q"), "Show Rulers", &k, &b, &[]);
        assert_eq!(chk.taken, vec!["Quit Values".to_string()]);
        assert!(chk.warnings.iter().any(|w| w.contains("Quit")));
        // Quit itself back on Ctrl+Q: no warning
        assert!(check(c("Ctrl+Q"), "Quit Values", &k, &b, &[]).warnings.is_empty());
        // Ctrl+Y isn't a menu shortcut here but redoes all the same
        let chk = check(c("Ctrl+Y"), "Show Rulers", &k, &b, &[]);
        assert!(chk.taken.is_empty() && chk.warnings.iter().any(|w| w.contains("Ctrl+Shift+Z")));
        // Redo moved to Ctrl+Y: the same thing, no warning
        assert!(check(c("Ctrl+Y"), "Redo", &k, &b, &[]).warnings.is_empty());
        // workspace switching
        assert!(!check(c("Ctrl+Alt+Left"), "Show Rulers", &k, &b, &[]).warnings.is_empty());
    }

    #[test]
    fn bindings_set_reset_and_default() {
        let mut b = Bindings::default();
        b.set("Font > Bold", Some(c("Ctrl+Alt+B")), Some("Ctrl+B"));
        assert_eq!(b.shortcut("Font > Bold", Some("Ctrl+B")).as_deref(), Some("Ctrl+Alt+B"));
        assert!(b.is_custom("Font > Bold"));
        // back to its default: not custom any more
        b.set("Font > Bold", Some(c("Ctrl+B")), Some("Ctrl+B"));
        assert!(!b.is_custom("Font > Bold"));
        // cleared: none
        b.set("Font > Bold", None, Some("Ctrl+B"));
        assert_eq!(b.shortcut("Font > Bold", Some("Ctrl+B")), None);
        b.reset("Font > Bold");
        assert_eq!(b.shortcut("Font > Bold", Some("Ctrl+B")).as_deref(), Some("Ctrl+B"));
        // a command with no default given one, then none again
        b.set("Show Rulers", Some(c("F6")), None);
        assert_eq!(b.shortcut("Show Rulers", None).as_deref(), Some("F6"));
        b.set("Show Rulers", None, None);
        assert!(b.is_empty());
    }

    #[test]
    fn bindings_save_and_load() {
        let mut b = Bindings::default();
        b.set("Font > Bold", Some(c("Ctrl+Alt+B")), Some("Ctrl+B"));
        b.set("Quit Values", None, Some("Ctrl+Q"));
        b.set("Zoom > Zoom In", Some(c("Ctrl+=")), Some("Ctrl++"));
        b.set("Odd = 100%", Some(c("F7")), None);
        let text = b.to_text();
        let mut back = Bindings::default();
        let mut other = 0;
        for line in format!("author=me\n{text}").lines() {
            let (k, v) = line.split_once('=').unwrap();
            if !back.read(k.trim(), v.trim()) {
                other += 1;
            }
        }
        assert_eq!(other, 1);
        assert_eq!(back, b);
        assert_eq!(back.shortcut("Quit Values", Some("Ctrl+Q")), None);
        assert_eq!(back.shortcut("Odd = 100%", None).as_deref(), Some("F7"));
    }

    #[test]
    fn page_as_data() {
        let k = cmds();
        let mut b = Bindings::default();
        // a free combination is taken at once
        assert!(act(&k, &[], &mut b, &serde_json::json!({"op": "press", "name": "Show Rulers", "chord": "Ctrl+Alt+K"})));
        assert_eq!(b.shortcut("Show Rulers", None).as_deref(), Some("Ctrl+Alt+K"));
        // one Bold has waits on the prompt; Swap gives Bold Rulers' old one
        assert!(!act(&k, &[], &mut b, &serde_json::json!({"op": "press", "name": "Show Rulers", "chord": "Ctrl+B"})));
        let d = data(&k, &b);
        assert_eq!(d["pending"]["name"], "Show Rulers");
        assert!(d["pending"]["swap"].as_str().is_some_and(|s| s.contains("Ctrl+Alt+K")));
        assert!(act(&k, &[], &mut b, &serde_json::json!({"op": "swap"})));
        assert_eq!(b.shortcut("Font > Bold", Some("Ctrl+B")).as_deref(), Some("Ctrl+Alt+K"));
        assert_eq!(b.shortcut("Show Rulers", None).as_deref(), Some("Ctrl+B"));
        assert!(data(&k, &b)["pending"].is_null());
        assert_eq!(data(&k, &b)["changed"], 2);
        assert!(act(&k, &[], &mut b, &serde_json::json!({"op": "resetAll"})));
        assert!(b.is_empty());
    }

    #[test]
    fn active_bindings() {
        let mut b = Bindings::default();
        b.set("Test > Active", Some(c("Ctrl+Alt+J")), Some("Ctrl+J"));
        let g = generation();
        set_active(&b);
        assert!(generation() > g);
        assert_eq!(active("Test > Active", Some("Ctrl+J")).as_deref(), Some("Ctrl+Alt+J"));
        assert_eq!(active("Test > Other", Some("Ctrl+{")).as_deref(), Some("Ctrl+Shift+["));
        set_active(&Bindings::default());
    }
}
