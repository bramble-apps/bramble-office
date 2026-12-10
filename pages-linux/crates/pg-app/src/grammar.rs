//! Grammar, style and spelling checks with Harper (harper-core, Apache-2.0, by Automattic:
//! https://github.com/Automattic/harper). It runs on this computer, nothing leaves it.
//!
//! One background thread lints paragraphs as they are asked for ([`issues`]): the answer for a
//! paragraph's text is kept, so only paragraphs that changed are linted again, and a long
//! document costs nothing more once it has been read. The canvas asks for the paragraphs in view
//! (the caret's one only once typing pauses); the Spelling and Grammar window for all of them.
//!
//! Spelling stays the system spell checker's (kn_ui::spell: the user's languages and learned
//! words): Harper's own spell check only runs when no Hunspell dictionary is installed, so a word
//! is never marked twice. Words the user adds go to both.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

/// What an issue is, broadly (colours come from its kind, kind_color).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tone {
    Spelling,
    Grammar,
    Style,
}

/// What a suggestion does to the flagged text.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Fix {
    Replace(String),
    /// Insert after the flagged text.
    Insert(String),
    Remove,
    /// Remove, and this many bytes after it (the comma and space after a filler).
    Cut(usize),
}

impl Fix {
    /// The button's text.
    pub fn label(&self, flagged: &str) -> String {
        match self {
            Fix::Replace(s) if s.is_empty() => format!("Remove “{flagged}”"),
            Fix::Replace(s) => s.clone(),
            Fix::Insert(s) => format!("Add “{}”", s.trim()),
            Fix::Remove | Fix::Cut(_) => format!("Remove “{flagged}”"),
        }
    }
    /// The edit for flagged bytes `a..b`: the range to replace and its new text.
    pub fn edit(&self, a: usize, b: usize) -> (usize, usize, String) {
        match self {
            Fix::Replace(s) => (a, b, s.clone()),
            Fix::Insert(s) => (b, b, s.clone()),
            Fix::Remove => (a, b, String::new()),
            Fix::Cut(n) => (a, b + n, String::new()),
        }
    }
}

/// One problem Harper found in a paragraph (byte offsets into the paragraph's text).
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub start: usize,
    pub end: usize,
    /// Harper's rule ("RepeatedWords"), for Ignore Rule and the settings.
    pub rule: String,
    /// Harper's kind ("Agreement", "Style"…).
    pub kind: &'static str,
    pub tone: Tone,
    pub message: String,
    pub fixes: Vec<Fix>,
}

impl Issue {
    /// The issue's key for Ignore (this rule on these words with a few words around, so the same
    /// sentence elsewhere or after an unrelated edit stays ignored).
    pub fn ignore_key(&self, para: &str) -> u64 {
        let a = floor(para, self.start.saturating_sub(24));
        let b = ceil(para, (self.end + 24).min(para.len()));
        let mut h = std::collections::hash_map::DefaultHasher::new();
        (&self.rule, &para[a..b], self.start - a).hash(&mut h);
        h.finish()
    }
}

fn floor(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}
fn ceil(s: &str, mut i: usize) -> usize {
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

/// A kind's colour (Harper's Problems pane: red spelling, orange repetition, blue word choice
/// and style, cyan miscellaneous…); a misspelled word (no kind) is "Spelling".
pub fn kind_color(kind: &str) -> egui::Color32 {
    let (r, g, b) = match kind {
        // (Readability's: sentences yellow and red, weakeners blue, plainer words violet)
        "VeryHard" => (0xe0, 0x3e, 0x3e),
        "Hard" => (0xe0, 0xa1, 0x0b),
        "Adverb" | "Passive" | "Qualifier" | "Intensifier" | "WeakVerb" | "Filler" | "HiddenAction" | "Negative" => (0x1e, 0x9b, 0xd7),
        "Simpler" => (0x8b, 0x4f, 0xe8),
        "Spelling" => (0xe5, 0x48, 0x4d),
        "Typo" => (0xee, 0x5a, 0x3c),
        "Repetition" => (0xc4, 0x5a, 0x0c),
        "WordChoice" | "Style" => (0x2f, 0x6f, 0xe4),
        "Usage" | "Regionalism" | "Nonstandard" => (0x5b, 0x5f, 0xe0),
        "Capitalization" | "Formatting" => (0x8b, 0x5c, 0xf6),
        "Punctuation" => (0xd9, 0x8a, 0x06),
        "Agreement" | "Grammar" | "WordOrder" | "BoundaryError" => (0x2e, 0xa0, 0x43),
        "Redundancy" | "Readability" | "Enhancement" => (0x0d, 0x94, 0x88),
        "Eggcorn" | "Malapropism" => (0xdb, 0x27, 0x77),
        _ => (0x1a, 0xa9, 0xd6),
    };
    egui::Color32::from_rgb(r, g, b)
}

/// A kind's name for people ("WordChoice" → "Word Choice").
pub fn kind_name(kind: &str) -> String {
    if crate::readability::is_ours(kind) {
        return crate::readability::title(kind).to_string();
    }
    let mut out = String::new();
    for (i, c) in kind.chars().enumerate() {
        if i > 0 && c.is_uppercase() {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Harper's kinds → underline colour.
pub fn tone_of(kind: &str) -> Tone {
    match kind {
        "Spelling" => Tone::Spelling,
        // (style: a better way to say it; the rest, Harper's default kind among them, is wrong)
        "Style" | "Enhancement" | "Readability" | "Redundancy" | "WordChoice" | "Usage" | "Regionalism" | "Nonstandard" | "Formatting" => Tone::Style,
        _ => Tone::Grammar,
    }
}

/// Dialects (Settings > Grammar > English): 0 is the system language's.
pub const DIALECTS: [&str; 6] = ["Automatic", "American", "British", "Canadian", "Australian", "Indian"];

/// The system language's dialect (an index into [`DIALECTS`], never 0).
pub fn system_dialect() -> u8 {
    let lang = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().filter_map(|k| std::env::var(k).ok()).find(|v| !v.is_empty()).unwrap_or_default();
    match lang.split('.').next().unwrap_or("") {
        "en_GB" | "en_IE" | "en_NZ" | "en_ZA" => 2,
        "en_CA" | "fr_CA" => 3,
        "en_AU" => 4,
        "en_IN" => 5,
        _ => 1,
    }
}

/// What the checker runs with (from Letters' settings).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Config {
    /// An index into [`DIALECTS`].
    pub dialect: u8,
    /// Rules switched away from Harper's defaults.
    pub rules: BTreeMap<String, bool>,
    /// Harper checks spelling too (no system dictionaries).
    pub spelling: bool,
    /// The user's words (Add to Dictionary / Learn Spelling).
    pub words: Vec<String>,
}

/// Settings text ("Rule=1,Other=0") ↔ rule switches.
pub fn rules_from_str(s: &str) -> BTreeMap<String, bool> {
    s.split(',').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (k.trim().to_string(), v.trim() == "1")).filter(|(k, _)| !k.is_empty()).collect()
}
pub fn rules_to_str(r: &BTreeMap<String, bool>) -> String {
    r.iter().map(|(k, v)| format!("{k}={}", if *v { 1 } else { 0 })).collect::<Vec<_>>().join(",")
}

/// One of Harper's rules, for the settings.
#[derive(Clone, Debug)]
pub struct Rule {
    pub name: String,
    pub label: String,
    pub description: String,
    pub default: bool,
}

/// Harper's rules in its own groups (Settings > Grammar).
#[derive(Clone, Debug, Default)]
pub struct Catalogue {
    pub groups: Vec<(String, String, Vec<Rule>)>,
}

impl Catalogue {
    pub fn rule(&self, name: &str) -> Option<&Rule> {
        self.groups.iter().flat_map(|g| g.2.iter()).find(|r| r.name == name)
    }
}

/// "RepeatedWords" → "Repeated Words".
pub fn rule_label(name: &str) -> String {
    let mut out = String::new();
    let cs: Vec<char> = name.chars().collect();
    for (i, &c) in cs.iter().enumerate() {
        if i > 0 && c.is_uppercase() && (cs[i - 1].is_lowercase() || cs.get(i + 1).is_some_and(|n| n.is_lowercase()) && cs[i - 1].is_uppercase()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Harper's messages and descriptions are Markdown: plain text for our labels.
pub fn plain(md: &str) -> String {
    let mut s = md.replace("**", "").replace('`', "").replace("__", "");
    // [text](link) → text
    while let (Some(a), Some(m)) = (s.find('['), s.find("](")) {
        if m < a {
            break;
        }
        let Some(e) = s[m..].find(')').map(|e| m + e) else { break };
        let text = s[a + 1..m].to_string();
        s.replace_range(a..=e, &text);
    }
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Harper's character span → the paragraph's bytes. `bytes[i]` is the byte where char i starts
/// (one more entry at the end: the text's length).
pub fn char_to_byte_table(text: &str) -> Vec<usize> {
    let mut v: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    v.push(text.len());
    v
}

pub fn map_span(bytes: &[usize], start: usize, end: usize) -> (usize, usize) {
    let last = bytes.len().saturating_sub(1);
    let a = bytes.get(start.min(last)).copied().unwrap_or(0);
    let b = bytes.get(end.min(last)).copied().unwrap_or(a);
    (a, b.max(a))
}

#[cfg(not(target_arch = "wasm32"))]
mod engine {
    use super::*;
    use harper_core::linting::{Lint, LintGroup, Suggestion};
    use harper_core::spell::{Dictionary, FstDictionary, MergedDictionary, MutableDictionary};
    use harper_core::{Dialect, DictWordMetadata, Document};

    pub struct Checker {
        dict: Arc<MergedDictionary>,
        group: LintGroup,
        cfg: Config,
    }

    fn dialect(i: u8) -> Dialect {
        match if i == 0 { system_dialect() } else { i } {
            2 => Dialect::British,
            3 => Dialect::Canadian,
            4 => Dialect::Australian,
            5 => Dialect::Indian,
            _ => Dialect::American,
        }
    }

    fn dictionary(words: &[String]) -> Arc<MergedDictionary> {
        let mut d = MergedDictionary::new();
        d.add_dictionary(FstDictionary::curated());
        if !words.is_empty() {
            let mut own = MutableDictionary::new();
            for w in words {
                own.append_word_str(w, DictWordMetadata::default());
            }
            d.add_dictionary(Arc::new(own));
        }
        Arc::new(d)
    }

    impl Checker {
        pub fn new(cfg: &Config) -> Checker {
            let dict = dictionary(&cfg.words);
            let mut group = LintGroup::new_curated(dict.clone(), dialect(cfg.dialect));
            Self::switch(&mut group, cfg);
            Checker { dict, group, cfg: cfg.clone() }
        }

        fn switch(group: &mut LintGroup, cfg: &Config) {
            group.config = harper_core::linting::FlatConfig::new_curated();
            for (k, v) in &cfg.rules {
                group.config.set_rule_enabled(k, *v);
            }
            if !cfg.spelling {
                group.config.set_rule_enabled("SpellCheck", false);
            }
        }

        /// Takes new settings (rebuilt only when the dialect or the words change).
        pub fn configure(&mut self, cfg: &Config) {
            if cfg.dialect != self.cfg.dialect || cfg.words != self.cfg.words {
                *self = Checker::new(cfg);
            } else if *cfg != self.cfg {
                Self::switch(&mut self.group, cfg);
                self.cfg = cfg.clone();
            }
        }

        pub fn lint(&mut self, text: &str) -> Vec<Issue> {
            if text.trim().is_empty() {
                return Vec::new();
            }
            let doc = Document::new_plain_english(text, self.dict.as_ref());
            let mut out = Vec::new();
            for (rule, lints) in self.group.organized_lints(&doc) {
                for l in lints {
                    out.push(to_issue(text, &rule, &l));
                }
            }
            out.retain(|i| !false_alarm(text, i));
            tidy(&mut out);
            out
        }

        pub fn catalogue(&self) -> Catalogue {
            let desc: HashMap<String, String> = self.group.all_descriptions().into_iter().map(|(k, v)| (k.to_string(), plain(v))).collect();
            let defaults = harper_core::linting::FlatConfig::new_curated();
            let mut seen = HashSet::new();
            let mut groups = Vec::new();
            let mut loose = Vec::new();
            let rule = |name: &str| Rule { name: name.to_string(), label: rule_label(name), description: desc.get(name).cloned().unwrap_or_default(), default: defaults.is_rule_enabled(name) };
            use harper_core::linting::{HumanReadableSetting as Setting, HumanReadableStructuredConfig as Tree};
            fn names(s: &Tree, out: &mut Vec<String>) {
                for x in &s.settings {
                    match x {
                        Setting::Bool { name, .. } => out.push(name.clone()),
                        Setting::OneOfMany { names: n, .. } => out.extend(n.iter().cloned()),
                        Setting::Group { child, .. } => names(child, out),
                    }
                }
            }
            let tree = Tree::from_structured_config(&harper_core::linting::StructuredConfig::curated());
            for s in tree.settings {
                match s {
                    Setting::Group { label, description, child } => {
                        let mut n = Vec::new();
                        names(&child, &mut n);
                        let mut rules: Vec<Rule> = n.iter().filter(|k| desc.contains_key(*k) && seen.insert((*k).clone())).map(|k| rule(k)).collect();
                        rules.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
                        groups.push((label.unwrap_or_else(|| "Rules".into()), plain(&description), rules));
                    }
                    other => {
                        let mut n = Vec::new();
                        names(&Tree { settings: vec![other] }, &mut n);
                        loose.extend(n);
                    }
                }
            }
            let mut rest: Vec<Rule> = loose.iter().chain(self.group.iter_keys().map(|k| k.to_string()).collect::<Vec<_>>().iter()).filter(|k| seen.insert((*k).clone())).map(|k| rule(k)).collect();
            rest.sort_by(|a, b| a.label.to_lowercase().cmp(&b.label.to_lowercase()));
            if !rest.is_empty() {
                groups.push(("Other Rules".to_string(), "Rules outside Harper's groups.".to_string(), rest));
            }
            Catalogue { groups }
        }

        #[cfg(test)]
        pub fn knows(&self, word: &str) -> bool {
            self.dict.contains_word_str(word)
        }
    }

    pub fn to_issue(text: &str, rule: &str, l: &Lint) -> Issue {
        let bytes = char_to_byte_table(text);
        let (start, end) = map_span(&bytes, l.span.start, l.span.end);
        let kind: &'static str = KINDS.iter().copied().find(|k| *k == l.lint_kind.to_string_key()).unwrap_or("Miscellaneous");
        let mut fixes: Vec<Fix> = Vec::new();
        for s in &l.suggestions {
            let f = match s {
                Suggestion::ReplaceWith(c) => Fix::Replace(c.iter().collect()),
                Suggestion::InsertAfter(c) => Fix::Insert(c.iter().collect()),
                Suggestion::Remove => Fix::Remove,
            };
            // (one of "They're" and "They’re")
            let same = |x: &Fix| match (x, &f) {
                (Fix::Replace(a), Fix::Replace(b)) | (Fix::Insert(a), Fix::Insert(b)) => a.replace('’', "'") == b.replace('’', "'"),
                (a, b) => a == b,
            };
            if !fixes.iter().any(same) {
                fixes.push(f);
            }
        }
        Issue { start, end, rule: rule.to_string(), kind, tone: tone_of(kind), message: plain(&l.message), fixes }
    }

    const KINDS: &[&str] = &[
        "Agreement", "BoundaryError", "Capitalization", "Eggcorn", "Enhancement", "Formatting", "Grammar", "Malapropism", "Miscellaneous", "Nonstandard", "Punctuation", "Readability", "Redundancy", "Regionalism", "Repetition", "Spelling", "Style", "Typo", "Usage", "WordChoice", "WordOrder",
    ];
}

#[cfg(not(target_arch = "wasm32"))]
pub use engine::Checker;

/// In order, one issue per place (the first rule's when two flag the same words), none empty
/// unless it inserts.
/// Harper's flags known to be wrong here: "Nominal Wants" after a causative verb and its object
/// ("makes someone want to", "let them want", "helped him want"), where the bare verb is right.
pub fn false_alarm(text: &str, i: &Issue) -> bool {
    if i.rule != "NominalWants" {
        return false;
    }
    let before: Vec<String> = text[..i.start.min(text.len())].split_whitespace().rev().take(3).map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).collect();
    const CAUSE: &[&str] = &["make", "makes", "made", "making", "let", "lets", "letting", "help", "helps", "helped", "helping", "have", "has", "had", "having", "see", "saw", "watch", "watched", "hear", "heard"];
    before.iter().skip(1).any(|w| CAUSE.contains(&w.as_str()))
}

pub fn tidy(v: &mut Vec<Issue>) {
    v.sort_by(|a, b| (a.start, std::cmp::Reverse(a.end)).cmp(&(b.start, std::cmp::Reverse(b.end))));
    let mut end = 0usize;
    let mut first = true;
    v.retain(|i| {
        if i.start == i.end && !i.fixes.iter().any(|f| matches!(f, Fix::Insert(_))) {
            return false;
        }
        let keep = first || i.start >= end;
        if keep {
            end = i.end;
            first = false;
        }
        keep
    });
}

// ---- the background checker ----

struct Shared {
    cfg: Config,
    /// Settings generation: answers for older settings are dropped.
    generation: u64,
    cache: HashMap<u64, Arc<Vec<Issue>>>,
    queue: VecDeque<(u64, String)>,
    queued: HashSet<u64>,
    ctx: Option<egui::Context>,
    catalogue: Option<Arc<Catalogue>>,
    started: bool,
}

static SHARED: OnceLock<(Mutex<Shared>, Condvar)> = OnceLock::new();
/// Issues the user ignored (until the app quits), by [`Issue::ignore_key`].
static IGNORED: Mutex<Option<HashSet<u64>>> = Mutex::new(None);

fn shared() -> &'static (Mutex<Shared>, Condvar) {
    SHARED.get_or_init(|| (Mutex::new(Shared { cfg: Config::default(), generation: 0, cache: HashMap::new(), queue: VecDeque::new(), queued: HashSet::new(), ctx: None, catalogue: None, started: false }), Condvar::new()))
}

fn key(text: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut h);
    h.finish()
}

/// Settings changed: the answers so far are dropped when they matter.
pub fn configure(cfg: Config, ctx: &egui::Context) {
    let (m, cv) = shared();
    let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
    if s.ctx.is_none() {
        s.ctx = Some(ctx.clone());
    }
    if s.cfg != cfg {
        s.cfg = cfg;
        s.generation += 1;
        s.cache.clear();
        s.queue.clear();
        s.queued.clear();
        cv.notify_all();
    }
}

/// The settings generation (changes whenever the answers do).
pub fn generation() -> u64 {
    let (m, _) = shared();
    let s = m.lock().unwrap_or_else(|e| e.into_inner());
    s.generation * 1_000_003 + s.cache.len() as u64
}

/// A paragraph's issues, or None while it is being checked (it is queued; `urgent` puts it
/// first). Ignored issues are left out.
pub fn issues(text: &str, urgent: bool) -> Option<Arc<Vec<Issue>>> {
    let k = key(text);
    let (m, cv) = shared();
    let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = s.cache.get(&k) {
        let v = v.clone();
        drop(s);
        return Some(without_ignored(text, v));
    }
    if s.queued.insert(k) {
        if urgent {
            s.queue.push_front((k, text.to_string()));
        } else {
            s.queue.push_back((k, text.to_string()));
        }
    } else if urgent {
        if let Some(i) = s.queue.iter().position(|(q, _)| *q == k) {
            let job = s.queue.remove(i).unwrap();
            s.queue.push_front(job);
        }
    }
    start(&mut s);
    cv.notify_all();
    None
}

/// Paragraphs still waiting to be checked (or being checked).
pub fn pending() -> usize {
    let (m, _) = shared();
    m.lock().map(|s| s.queued.len()).unwrap_or(0)
}

fn without_ignored(text: &str, v: Arc<Vec<Issue>>) -> Arc<Vec<Issue>> {
    let ig = IGNORED.lock().unwrap_or_else(|e| e.into_inner());
    match ig.as_ref() {
        Some(set) if !set.is_empty() && v.iter().any(|i| set.contains(&i.ignore_key(text))) => Arc::new(v.iter().filter(|i| !set.contains(&i.ignore_key(text))).cloned().collect()),
        _ => v,
    }
}

/// How many issues were ignored (the canvas's marks are worked out again when it changes).
pub fn ignored_count() -> u64 {
    IGNORED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.len() as u64).unwrap_or(0)
}

/// Was this issue of paragraph `text` ignored?
pub fn is_ignored(text: &str, i: &Issue) -> bool {
    IGNORED.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.contains(&i.ignore_key(text)))
}

/// Ignore: this issue isn't shown again until Letters quits.
pub fn ignore(key: u64) {
    IGNORED.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashSet::new).insert(key);
    if let Some(c) = shared().0.lock().ok().and_then(|s| s.ctx.clone()) {
        c.request_repaint();
    }
}

/// Harper's rules (None until the checker has started; it starts now).
pub fn catalogue() -> Option<Arc<Catalogue>> {
    let (m, cv) = shared();
    let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
    if s.catalogue.is_none() {
        start(&mut s);
        cv.notify_all();
    }
    s.catalogue.clone()
}

#[cfg(target_arch = "wasm32")]
fn start(_s: &mut Shared) {}

#[cfg(not(target_arch = "wasm32"))]
fn start(s: &mut Shared) {
    if s.started {
        return;
    }
    s.started = true;
    let _ = std::thread::Builder::new().name("grammar".into()).spawn(|| {
        let (m, cv) = shared();
        let cfg = m.lock().unwrap_or_else(|e| e.into_inner()).cfg.clone();
        let mut checker = Checker::new(&cfg);
        {
            let cat = Arc::new(checker.catalogue());
            let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
            s.catalogue = Some(cat);
            if let Some(c) = &s.ctx {
                c.request_repaint();
            }
        }
        let mut last_paint = web_time::Instant::now();
        loop {
            let (job, cfg, generation, ctx) = {
                let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
                while s.queue.is_empty() {
                    s = cv.wait(s).unwrap_or_else(|e| e.into_inner());
                }
                let job = s.queue.pop_front().unwrap();
                (job, s.cfg.clone(), s.generation, s.ctx.clone())
            };
            checker.configure(&cfg);
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| checker.lint(&job.1))).unwrap_or_default();
            let mut s = m.lock().unwrap_or_else(|e| e.into_inner());
            s.queued.remove(&job.0);
            if s.generation == generation {
                if s.cache.len() > 50_000 {
                    s.cache.clear();
                }
                s.cache.insert(job.0, Arc::new(found));
            }
            // (repaint when the queue is done, and now and then while a long document is read)
            if let Some(c) = ctx {
                if s.queue.is_empty() || last_paint.elapsed().as_millis() > 150 {
                    c.request_repaint();
                    last_paint = web_time::Instant::now();
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn char_spans_become_byte_ranges() {
        // two-byte é and a four-byte emoji before the flagged words
        let t = "Café 😀 is is fine.";
        let bytes = char_to_byte_table(t);
        assert_eq!(bytes.len(), t.chars().count() + 1);
        // chars 7..12 = "is is"
        let (a, b) = map_span(&bytes, 7, 12);
        assert_eq!(&t[a..b], "is is");
        // past the end: clamped to the text
        assert_eq!(map_span(&bytes, 7, 99), (a, t.len()));
        assert_eq!(map_span(&bytes, 0, 0), (0, 0));
    }

    #[test]
    fn fixes_edit_the_right_bytes() {
        assert_eq!(Fix::Replace("an".into()).edit(3, 4, ), (3, 4, "an".to_string()));
        assert_eq!(Fix::Insert(",".into()).edit(3, 7), (7, 7, ",".to_string()));
        assert_eq!(Fix::Remove.edit(3, 7), (3, 7, String::new()));
        assert_eq!(Fix::Remove.label("the"), "Remove “the”");
    }

    #[test]
    fn labels_and_settings_text() {
        assert_eq!(rule_label("RepeatedWords"), "Repeated Words");
        assert_eq!(rule_label("AnA"), "An A");
        assert_eq!(plain("Use `an` instead of **a**. See [here](https://x)."), "Use an instead of a. See here.");
        let r = rules_from_str("SpellCheck=0,AnA=1");
        assert_eq!(r.get("SpellCheck"), Some(&false));
        assert_eq!(rules_to_str(&r), "AnA=1,SpellCheck=0");
    }

    #[test]
    fn causative_want_is_not_flagged() {
        let i = |s: usize, e: usize| Issue { start: s, end: e, rule: "NominalWants".into(), kind: "Miscellaneous", tone: Tone::Grammar, message: String::new(), fixes: vec![] };
        let t = "Thirty seconds that makes someone want to hear more.";
        let a = t.find("want").unwrap();
        assert!(super::false_alarm(t, &i(a, a + 4)));
        let t = "He want to go.";
        let a = t.find("want").unwrap();
        assert!(!super::false_alarm(t, &i(a, a + 4)));
    }

    #[test]
    fn kinds_have_names_and_colours() {
        assert_eq!(super::kind_name("WordChoice"), "Word Choice");
        assert_eq!(super::kind_name("Spelling"), "Spelling");
        assert_ne!(super::kind_color("Repetition"), super::kind_color("Spelling"));
    }

    #[test]
    fn tidy_keeps_one_issue_per_place() {
        let i = |s, e, r: &str| Issue { start: s, end: e, rule: r.into(), kind: "Grammar", tone: Tone::Grammar, message: String::new(), fixes: vec![Fix::Remove] };
        let mut v = vec![i(10, 14, "B"), i(0, 4, "A"), i(2, 6, "C"), i(20, 20, "Empty")];
        tidy(&mut v);
        assert_eq!(v.iter().map(|x| x.rule.as_str()).collect::<Vec<_>>(), vec!["A", "B"]);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn harper_finds_grammar_with_byte_ranges() {
        let cfg = Config { dialect: 1, ..Default::default() };
        let mut c = Checker::new(&cfg);
        // (a causative "want" isn't flagged: "makes someone want to")
        let w = c.lint("Thirty seconds, said out loud, that makes someone want to hear more.");
        assert!(!w.iter().any(|i| i.rule.contains("Want")), "{w:#?}");
        // "é" before the error: the range must still land on the words
        let t = "Our café is open. This is a apple. I saw the the dog.";
        let v = c.lint(t);
        let an = v.iter().find(|i| i.rule == "AnA").unwrap_or_else(|| panic!("a/an rule: {v:#?}"));
        assert_eq!(&t[an.start..an.end], "a");
        assert!(an.fixes.contains(&Fix::Replace("an".into())));
        assert_eq!(an.tone, Tone::Grammar);
        let rep = v.iter().find(|i| i.rule == "RepeatedWords").expect("repeated words");
        assert!(t[rep.start..rep.end].contains("the"), "{:?}", &t[rep.start..rep.end]);
        // the fix applied at those bytes gives the right sentence
        let (a, b, s) = an.fixes.iter().find(|f| **f == Fix::Replace("an".into())).unwrap().edit(an.start, an.end);
        let mut fixed = t.to_string();
        fixed.replace_range(a..b, &s);
        assert!(fixed.contains("This is an apple."));
        // a switched-off rule says nothing
        let mut off = cfg.clone();
        off.rules.insert("AnA".into(), false);
        c.configure(&off);
        assert!(!c.lint(t).iter().any(|i| i.rule == "AnA"));
        // spelling stays the system spell checker's unless asked
        assert!(!c.lint("This sentance is wrong.").iter().any(|i| i.rule == "SpellCheck"));
        let sp = Checker::new(&Config { spelling: true, ..cfg.clone() }).lint("This sentance is wrong.");
        assert!(sp.iter().any(|i| i.rule == "SpellCheck" && i.tone == Tone::Spelling));
        // the user's words are known
        let mut own = Checker::new(&Config { spelling: true, words: vec!["Brambleish".into()], ..cfg.clone() });
        assert!(own.knows("Brambleish"));
        assert!(!own.lint("It is Brambleish.").iter().any(|i| i.rule == "SpellCheck"));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn dialects_change_spelling() {
        let us = Checker::new(&Config { dialect: 1, spelling: true, ..Default::default() }).lint("The colour of the car is red.");
        let gb = Checker::new(&Config { dialect: 2, spelling: true, ..Default::default() }).lint("The colour of the car is red.");
        assert!(us.iter().any(|i| i.start == 4));
        assert!(!gb.iter().any(|i| i.start == 4));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn catalogue_lists_rules_in_groups() {
        let c = Checker::new(&Config::default()).catalogue();
        assert!(c.groups.len() > 5);
        let all: usize = c.groups.iter().map(|g| g.2.len()).sum();
        assert!(all > 300, "{all}");
        let r = c.rule("RepeatedWords").expect("RepeatedWords");
        assert!(r.default && !r.description.is_empty());
    }

    #[test]
    fn ignore_key_survives_edits_elsewhere() {
        let i = Issue { start: 40, end: 47, rule: "R".into(), kind: "Grammar", tone: Tone::Grammar, message: String::new(), fixes: vec![] };
        let p1 = "Some words come first and then we see the the dog run home.";
        let p2 = "Other words come first and then we see the the dog run home.";
        let j = Issue { start: 41, end: 48, ..i.clone() };
        assert_eq!(i.ignore_key(p1), j.ignore_key(p2));
    }
}
