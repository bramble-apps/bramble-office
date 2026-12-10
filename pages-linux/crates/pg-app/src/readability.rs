//! Readability: the reading grade of the body text, sentences that are hard or very hard to
//! read, and the words that weaken writing (adverbs, passive voice, qualifiers, intensifiers,
//! weak verbs, fillers, hidden actions, negative phrases) or have a plainer alternative.
//! Everything here is worked out on this computer from word lists and counts; the Problems
//! pane's Readability side shows it (spelling.rs) and the canvas tints it (canvas.rs).
//!
//! The grade is the Automated Readability Index: 4.71 × letters per word + 0.5 × words per
//! sentence − 21.43, rounded. A sentence of 14 words or more is hard to read from grade 10 and
//! very hard from grade 14; the target is grade 9 (an average adult reader).

use std::collections::HashMap;
use std::sync::OnceLock;

use crate::grammar::{Fix, Issue, Tone};

/// The grade the text aims for.
pub const TARGET: i32 = 9;
/// Words a minute, for the reading time.
pub const READ_WPM: usize = 240;

/// The kinds, in the pane's order: (key, singular, plural).
pub const KINDS: [(&str, &str, &str); 11] = [
    ("VeryHard", "sentences is very hard to read", "sentences are very hard to read"),
    ("Hard", "sentences is hard to read", "sentences are hard to read"),
    ("Adverb", "adverb", "adverbs"),
    ("Passive", "use of passive voice", "uses of passive voice"),
    ("Qualifier", "qualifier (e.g. “I think” or “maybe”)", "qualifiers (e.g. “I think” or “maybe”)"),
    ("Intensifier", "intensifier", "intensifiers"),
    ("WeakVerb", "weak verb use", "weak verb uses"),
    ("Filler", "filler", "fillers"),
    ("HiddenAction", "hidden action", "hidden actions"),
    ("Negative", "negative or indirect phrase", "negative or indirect phrases"),
    ("Simpler", "word with a simpler alternative", "words with simpler alternatives"),
];

/// The weakeners (one card, with a line each).
pub const WEAKENERS: [&str; 8] = ["Adverb", "Passive", "Qualifier", "Intensifier", "WeakVerb", "Filler", "HiddenAction", "Negative"];

/// Is this one of ours (rule "readability:Kind")?
pub fn is_ours(kind: &str) -> bool {
    KINDS.iter().any(|k| k.0 == kind)
}

pub fn key_of(kind: &str) -> Option<&'static str> {
    KINDS.iter().find(|k| k.0 == kind).map(|k| k.0)
}

/// A kind's name for people (the card's title).
pub fn title(kind: &str) -> &'static str {
    match kind {
        "VeryHard" => "Very hard to read",
        "Hard" => "Hard to read",
        "Adverb" => "Adverb",
        "Passive" => "Passive voice",
        "Qualifier" => "Qualifier",
        "Intensifier" => "Intensifier",
        "WeakVerb" => "Weak verb use",
        "Filler" => "Filler",
        "HiddenAction" => "Hidden action",
        "Negative" => "Negative or indirect phrase",
        _ => "Simpler alternative",
    }
}

/// What the card says about it.
pub fn advice(kind: &str) -> &'static str {
    match kind {
        "VeryHard" => "This sentence is long and dense. Split it, or cut what the reader doesn’t need.",
        "Hard" => "This sentence is hard to follow. Shorten it or split it in two.",
        "Adverb" => "An adverb often props up a weak verb. Try a verb that says it alone: “ran quickly” becomes “sprinted.”",
        "Passive" => "Use the active voice: “The ball was thrown by Sam” becomes “Sam threw the ball.”",
        "Qualifier" => "Don’t hedge. “I think we should go” becomes “We should go.”",
        "Intensifier" => "An intensifier adds stress but little meaning. Pick a stronger word: “very tired” becomes “exhausted.”",
        "WeakVerb" => "One precise verb is stronger than a plain verb and an adverb.",
        "Filler" => "These words don’t add meaning. Remove them.",
        "HiddenAction" => "The action is hidden in a noun. Use the verb itself.",
        "Negative" => "Say what is, not what isn’t: a positive word is clearer.",
        _ => "There’s a plainer way to say this. Use the simpler word, or remove it.",
    }
}

/// The grade's text: "Grade 8" or "Post-graduate" (17 and over).
pub fn grade_text(g: i32) -> String {
    if g >= 17 { "Post-graduate".into() } else { format!("Grade {}", g.max(0)) }
}

/// "Good", "OK" or "Poor" (fewer than 14 words is always good).
pub fn verdict(g: i32, words: usize) -> &'static str {
    if words < 14 || g <= TARGET {
        "Good"
    } else if g < 14 {
        "OK"
    } else {
        "Poor"
    }
}

/// The Automated Readability Index, rounded (0 or more).
pub fn ari(letters: usize, words: usize, sentences: usize) -> i32 {
    if words == 0 || sentences == 0 {
        return 0;
    }
    let g = 4.71 * letters as f64 / words as f64 + 0.5 * words as f64 / sentences as f64 - 21.43;
    (g.round() as i32).max(0)
}

/// A word of the text: its bytes and its lower-case form.
#[derive(Clone, Debug)]
struct Word {
    a: usize,
    b: usize,
    low: String,
    letters: usize,
}

fn words_of(text: &str) -> Vec<Word> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    for (k, &(i, c)) in chars.iter().enumerate() {
        // (an apostrophe or hyphen inside a word keeps it one word)
        let inner = (c == '\'' || c == '’' || c == '-') && start.is_some() && chars.get(k + 1).is_some_and(|n| n.1.is_alphanumeric());
        if c.is_alphanumeric() || inner {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            out.push(word(text, s, i));
        }
    }
    if let Some(s) = start {
        out.push(word(text, s, text.len()));
    }
    out
}

fn word(text: &str, a: usize, b: usize) -> Word {
    let w = &text[a..b];
    Word { a, b, low: w.to_lowercase().replace('’', "'"), letters: w.chars().filter(|c| c.is_alphanumeric()).count() }
}

/// A paragraph's sentences as byte ranges (ending after . ! ? and any closing quotes).
fn sentences_of(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut k = 0;
    while k < chars.len() {
        let (_, c) = chars[k];
        if matches!(c, '.' | '!' | '?' | '…') {
            let mut j = k + 1;
            while j < chars.len() && matches!(chars[j].1, '.' | '!' | '?' | '”' | '’' | '"' | '\'' | ')') {
                j += 1;
            }
            // (a sentence ends at a space or the paragraph's end: "3.5" and "e.g." go on)
            if j >= chars.len() || chars[j].1.is_whitespace() {
                let end = if j < chars.len() { chars[j].0 } else { text.len() };
                if text[start..end].chars().any(|c| c.is_alphanumeric()) {
                    out.push((start, end));
                }
                start = end;
            }
            k = j;
            continue;
        }
        k += 1;
    }
    if text[start..].chars().any(|c| c.is_alphanumeric()) {
        out.push((start, text.len()));
    }
    out
}

/// A paragraph's counts.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub letters: usize,
    pub chars: usize,
    pub words: usize,
    pub sentences: usize,
    pub paragraphs: usize,
    /// Every adverb, shown or not (another kind may mark the same word).
    pub adverbs: usize,
}

impl std::ops::AddAssign for Counts {
    fn add_assign(&mut self, o: Counts) {
        self.letters += o.letters;
        self.chars += o.chars;
        self.words += o.words;
        self.sentences += o.sentences;
        self.paragraphs += o.paragraphs;
        self.adverbs += o.adverbs;
    }
}

/// A phrase list: words → (kind, fixes). Fixes are replacements; "" removes.
struct Lists {
    phrases: HashMap<String, Vec<(&'static str, Vec<String>)>>,
    longest: usize,
    not_adverbs: std::collections::HashSet<&'static str>,
    participles: std::collections::HashSet<&'static str>,
    not_passive: std::collections::HashSet<&'static str>,
}

const QUALIFIERS: &[&str] = &["i think", "i believe", "i feel", "i guess", "i suppose", "i would say", "i'd say", "in my opinion", "we think", "we believe", "we feel", "maybe", "perhaps", "possibly", "just"];
const INTENSIFIERS: &[&str] = &["very", "really", "extremely", "totally", "completely", "absolutely", "incredibly", "utterly", "entirely", "thoroughly", "exceedingly", "remarkably", "super"];
const FILLERS: &[&str] = &["basically", "essentially", "of course", "needless to say", "it is important to note that", "it is important to note", "it should be noted that", "it is worth noting that", "at the end of the day", "for all intents and purposes", "as it were", "all things considered"];

/// Hidden actions: the light verb's forms (base past -s -ing [participle]), the noun, then the
/// verb's forms in the same order.
const HIDDEN: &[&str] = &[
    "make made makes making made|a decision|decide decided decides deciding decided",
    "make made makes making made|a choice|choose chose chooses choosing chosen",
    "make made makes making made|a recommendation|recommend",
    "make made makes making made|a payment|pay paid pays paying paid",
    "make made makes making made|an assumption|assume",
    "make made makes making made|an attempt|attempt",
    "make made makes making made|an improvement|improve",
    "make made makes making made|improvements|improve",
    "make made makes making made|a statement|state",
    "make made makes making made|a suggestion|suggest",
    "make made makes making made|an adjustment|adjust",
    "make made makes making made|adjustments|adjust",
    "make made makes making made|a reference to|refer to referred to refers to referring to referred to",
    "make made makes making made|a request for|request",
    "make made makes making made|an application for|apply for applied for applies for applying for applied for",
    "make made makes making made|a change to|change",
    "make made makes making made|changes to|change",
    "make made makes making made|a comparison|compare",
    "make made makes making made|a contribution|contribute",
    "make made makes making made|a discovery|discover",
    "make made makes making made|an inquiry|ask asked asks asking asked",
    "give gave gives giving given|consideration to|consider",
    "give gave gives giving given|a presentation|present",
    "give gave gives giving given|approval|approve",
    "give gave gives giving given|an explanation|explain",
    "give gave gives giving given|an answer|answer",
    "give gave gives giving given|a description of|describe",
    "give gave gives giving given|encouragement to|encourage",
    "give gave gives giving given|assistance to|help helped helps helping helped",
    "give gave gives giving given|permission|permit permitted permits permitting permitted",
    "take took takes taking taken|action|act",
    "take took takes taking taken|into consideration|consider",
    "take took takes taking taken|a look at|look at looked at looks at looking at looked at",
    "take took takes taking taken|measures|act",
    "come came comes coming come|to a conclusion|conclude",
    "come came comes coming come|to an agreement|agree",
    "reach reached reaches reaching reached|an agreement|agree",
    "reach reached reaches reaching reached|a conclusion|conclude",
    "reach reached reaches reaching reached|a decision|decide decided decides deciding decided",
    "perform performed performs performing performed|an analysis|analyze",
    "perform performed performs performing performed|an analysis of|analyze",
    "perform performed performs performing performed|a review of|review",
    "conduct conducted conducts conducting conducted|an investigation|investigate",
    "conduct conducted conducts conducting conducted|an investigation into|investigate",
    "conduct conducted conducts conducting conducted|an analysis|analyze",
    "conduct conducted conducts conducting conducted|a review of|review",
    "conduct conducted conducts conducting conducted|an interview with|interview",
    "conduct conducted conducts conducting conducted|a survey of|survey",
    "hold held holds holding held|a meeting|meet met meets meeting met",
    "hold held holds holding held|a discussion|discuss",
    "have had has having had|a discussion|discuss",
    "have had has having had|a meeting|meet met meets meeting met",
    "have had has having had|a tendency to|tend to tended to tends to tending to tended to",
    "have had has having had|an effect on|affect",
    "have had has having had|a preference for|prefer preferred prefers preferring preferred",
    "provide provided provides providing provided|assistance|help helped helps helping helped",
    "provide provided provides providing provided|assistance to|help helped helps helping helped",
    "provide provided provides providing provided|a description of|describe",
    "provide provided provides providing provided|an explanation of|explain",
    "do did does doing done|an evaluation of|evaluate",
    "do did does doing done|an analysis of|analyze",
    "carry carried carries carrying carried|out an investigation|investigate",
    "carry carried carries carrying carried|out an analysis|analyze",
    "be was is being been|in agreement|agree agreed agrees agreeing agreed",
    "are were are being been|in agreement|agree agreed agree agreeing agreed",
];

/// Negative or indirect phrases → the positive word.
const NEGATIVE: &[(&str, &str)] = &[
    ("did not remember", "forgot"), ("does not remember", "forgets"), ("do not remember", "forget"), ("didn't remember", "forgot"),
    ("did not accept", "rejected"), ("does not accept", "rejects"), ("do not accept", "reject"), ("didn't accept", "rejected"),
    ("did not include", "omitted"), ("does not include", "omits"), ("do not include", "omit"), ("didn't include", "omitted"),
    ("did not succeed", "failed"), ("does not succeed", "fails"), ("do not succeed", "fail"), ("didn't succeed", "failed"),
    ("did not have", "lacked"), ("does not have", "lacks"), ("do not have", "lack"), ("didn't have", "lacked"), ("doesn't have", "lacks"), ("don't have", "lack"),
    ("did not pay attention to", "ignored"), ("does not pay attention to", "ignores"), ("do not pay attention to", "ignore"),
    ("did not pay any attention to", "ignored"),
    ("did not allow", "forbade"), ("does not allow", "forbids"), ("do not allow", "forbid"),
    ("did not consider", "overlooked"), ("does not consider", "overlooks"), ("do not consider", "overlook"),
    ("did not stay", "left"), ("did not keep", "lost"), ("did not notice", "missed"), ("does not notice", "misses"),
    ("did not agree", "disagreed"), ("does not agree", "disagrees"), ("do not agree", "disagree"),
    ("did not like", "disliked"), ("does not like", "dislikes"), ("do not like", "dislike"),
    ("did not trust", "distrusted"), ("does not trust", "distrusts"), ("do not trust", "distrust"),
    ("did not admit", "denied"), ("did not stop", "continued"), ("did not use", "ignored"),
    ("not possible", "impossible"), ("not honest", "dishonest"), ("not certain", "uncertain"), ("not sure", "unsure"),
    ("not able", "unable"), ("not clear", "unclear"), ("not happy", "unhappy"), ("not important", "unimportant"),
    ("not necessary", "unnecessary"), ("not likely", "unlikely"), ("not usual", "unusual"), ("not common", "uncommon"),
    ("not correct", "incorrect"), ("not complete", "incomplete"), ("not accurate", "inaccurate"), ("not legal", "illegal"),
    ("not the same", "different"), ("not present", "absent"), ("not old", "young"), ("not many", "few"), ("not much", "little"),
    ("not often", "rarely"), ("not unlike", "similar to"), ("not uncommon", "common"), ("not unusual", "usual"),
    ("not unimportant", "important"), ("not unhappy", "content"), ("not infrequently", "often"),
    ("no fewer than", "at least"), ("no less than", "at least"), ("no more than", "at most"),
    ("not the first", "a later"), ("not the last", "an earlier"),
];

/// Weak verbs: the verb's forms (base past -s -ing; a lone word is regular), its adverbs, then
/// the stronger verbs.
const WEAK: &[&str] = &[
    "run:ran:runs:running|quickly fast|sprint dash race",
    "walk|slowly|stroll amble trudge",
    "walk|quickly fast|stride:strode:strides:striding hurry",
    "say:said:says:saying|loudly|shout yell bellow",
    "say:said:says:saying|quietly softly|whisper murmur",
    "speak:spoke:speaks:speaking|softly quietly|whisper murmur",
    "speak:spoke:speaks:speaking|loudly|shout yell",
    "talk|quietly softly|whisper murmur",
    "talk|loudly|shout yell",
    "eat:ate:eats:eating|quickly|gobble wolf",
    "eat:ate:eats:eating|slowly|nibble savor",
    "drink:drank:drinks:drinking|quickly|gulp",
    "look|quickly|glance",
    "look|carefully closely|examine study inspect",
    "move|slowly|crawl inch creep:crept:creeps:creeping",
    "move|quickly|dart rush",
    "go:went:goes:going|quickly|hurry rush",
    "go:went:goes:going|slowly|crawl inch",
    "laugh|loudly|guffaw roar howl",
    "laugh|quietly softly|chuckle giggle",
    "cry|loudly|wail sob",
    "cry|quietly softly|weep:wept:weeps:weeping sniffle",
    "hold:held:holds:holding|tightly|grip clutch",
    "close|loudly hard|slam",
    "shut:shut:shuts:shutting|loudly hard|slam",
    "breathe|heavily hard|pant gasp",
    "shine:shone:shines:shining|brightly|blaze glare",
    "hit:hit:hits:hitting|hard|strike:struck:strikes:striking pound",
    "throw:threw:throws:throwing|hard|hurl fling:flung:flings:flinging",
    "push|hard|shove",
    "pull|hard|yank tug",
    "sleep:slept:sleeps:sleeping|deeply soundly|slumber",
    "smile|widely broadly|beam grin",
    "ask|politely|request",
    "write:wrote:writes:writing|quickly|scribble jot",
    "work|hard|toil labor",
    "fall:fell:falls:falling|suddenly|plunge plummet",
    "knock|loudly hard|pound bang",
    "listen|carefully closely|heed",
    "rain|heavily hard|pour",
];

/// Plain-language alternatives (from the US government's public-domain plain-language list).
const SIMPLER: &[(&str, &str)] = &[
    ("accompany", "go with"), ("accomplish", "do|carry out"), ("accorded", "given"), ("accordingly", "so"), ("accrue", "add|gain"),
    ("additional", "more|extra"), ("adjacent to", "next to"), ("advantageous", "helpful"), ("adversely impact", "hurt"),
    ("aforementioned", "this|the"), ("aggregate", "total"), ("alleviate", "ease|reduce"), ("allocate", "divide|give"),
    ("alternatively", "or"), ("ameliorate", "improve|help"), ("anticipate", "expect"), ("apparent", "clear|plain"),
    ("appreciable", "many"), ("approximately", "about"), ("ascertain", "find out|learn"), ("assist", "help"), ("assistance", "help"),
    ("attain", "reach|meet"), ("at the present time", "now"), ("at this point in time", "now"), ("by means of", "by|with"),
    ("capability", "ability"), ("close proximity", "near"), ("commence", "begin|start"), ("comply with", "follow"),
    ("component", "part"), ("comprise", "form|make up"), ("concerning", "about"), ("consequently", "so"),
    ("consolidate", "combine|merge"), ("constitutes", "is|makes up"), ("convene", "meet"), ("deem", "consider|think"),
    ("demonstrate", "show|prove"), ("depart", "leave"), ("designate", "name|choose"), ("desire", "want|wish"),
    ("discontinue", "stop|drop"), ("disseminate", "send|spread"), ("due to the fact that", "because|since"),
    ("during the period", "during"), ("each and every", "each"), ("elect", "choose"), ("eliminate", "cut|end"),
    ("employ", "use"), ("encounter", "meet"), ("endeavor", "try"), ("ensure", "make sure"), ("enumerate", "count|list"),
    ("equitable", "fair"), ("evident", "clear"), ("exhibit", "show"), ("expedite", "speed up|hurry"), ("expeditious", "fast|quick"),
    ("expend", "spend"), ("expiration", "end"), ("facilitate", "help|ease"), ("feasible", "workable|possible"),
    ("finalize", "finish|complete"), ("first and foremost", "first"), ("for a period of", "for"), ("forfeit", "lose|give up"),
    ("frequently", "often"), ("furnish", "give|send"), ("has a requirement for", "needs"), ("heretofore", "until now"),
    ("herewith", "here"), ("identical", "same"), ("immediately", "at once|now"), ("implement", "carry out|start"),
    ("in a timely manner", "on time|promptly"), ("in accordance with", "under|by"), ("in addition", "also|besides"),
    ("in an effort to", "to"), ("inasmuch as", "since"), ("inception", "start"), ("incumbent upon", "must"),
    ("indicate", "show|say"), ("indication", "sign"), ("initial", "first"), ("initiate", "start|begin"),
    ("in lieu of", "instead of"), ("in order that", "so"), ("in order to", "to"), ("in regard to", "about"),
    ("in relation to", "about"), ("in the amount of", "for"), ("in the event of", "if"), ("in the event that", "if"),
    ("in the near future", "soon"), ("in the process of", "while|in"), ("in view of", "since"), ("is applicable to", "applies to"),
    ("is authorized to", "may"), ("is responsible for", "handles"), ("it is essential", "must"), ("it appears", "it seems"),
    ("literally", "really|truly"), ("magnitude", "size"), ("maintain", "keep"), ("maximum", "most|largest"), ("methodology", "method"),
    ("minimize", "reduce|cut"), ("minimum", "least|smallest"), ("modify", "change"), ("monitor", "check|watch"),
    ("necessitate", "need|cause"), ("notify", "tell"), ("notwithstanding", "despite|still"), ("numerous", "many"),
    ("objective", "aim|goal"), ("obligate", "bind"), ("observe", "see"), ("on a regular basis", "regularly"),
    ("optimum", "best"), ("option", "choice"), ("parameters", "limits"), ("participate", "take part"), ("perform", "do"),
    ("permit", "let"), ("pertaining to", "about"), ("portion", "part"), ("possess", "have|own"), ("preclude", "prevent"),
    ("previous", "earlier"), ("previously", "before"), ("prior to", "before"), ("procure", "get|buy"), ("proficiency", "skill"),
    ("promulgate", "issue|publish"), ("provided that", "if"), ("purchase", "buy"), ("pursuant to", "under"),
    ("regarding", "about"), ("relative to", "about"), ("relocate", "move"), ("remainder", "rest"), ("remuneration", "pay"),
    ("render", "give|make"), ("represents", "is"), ("reside", "live"), ("retain", "keep"), ("selection", "choice"),
    ("similar to", "like"), ("solicit", "ask for"), ("state-of-the-art", "latest"), ("subsequent", "later|next"),
    ("subsequently", "later|then"), ("substantial", "large|much"), ("sufficient", "enough"), ("terminate", "end|stop"),
    ("therefore", "so"), ("therein", "there"), ("thereof", "its|their"), ("timely", "prompt"), ("transmit", "send"),
    ("until such time as", "until"), ("utilization", "use"), ("utilize", "use"), ("utilizes", "uses"), ("utilized", "used"),
    ("utilizing", "using"), ("validate", "confirm"), ("viable", "workable"), ("whereas", "because|since"),
    ("with reference to", "about"), ("with regard to", "about"), ("with respect to", "about"), ("with the exception of", "except for"),
    ("witnessed", "saw"), ("all of", "all"), ("a number of", "some|many"), ("a majority of", "most"), ("at all times", "always"),
    ("in close proximity to", "near"), ("in spite of the fact that", "although"), ("despite the fact that", "although"),
    ("owing to the fact that", "because"), ("for the purpose of", "to|for"), ("with the result that", "so"),
    ("is able to", "can"), ("are able to", "can"), ("has the ability to", "can"), ("have the ability to", "can"),
    ("in the course of", "during"), ("on the occasion of", "when"), ("at a later date", "later"), ("in excess of", "more than"),
    ("a large number of", "many"), ("a small number of", "a few"), ("the majority of", "most"), ("on two separate occasions", "twice"),
    ("beverage", "drink"), ("commencement", "start"), ("component parts", "parts"), ("endeavour", "try"), ("utilise", "use"),
    ("utilisation", "use"), ("minimise", "reduce"), ("finalise", "finish"), ("individual", "person"), ("individuals", "people"),
    ("obtain", "get"), ("require", "need"), ("requirement", "need"), ("sufficiently", "enough"), ("transpire", "happen"),
];

/// Words ending in -ly that are not adverbs (or not worth marking).
const NOT_ADVERBS: &[&str] = &[
    "only", "early", "family", "holy", "reply", "apply", "supply", "rely", "ally", "fly", "july", "italy", "lovely", "friendly",
    "unfriendly", "ugly", "belly", "daily", "weekly", "monthly", "yearly", "hourly", "nightly", "likely", "unlikely", "silly",
    "lonely", "jolly", "bully", "assembly", "butterfly", "monopoly", "anomaly", "melancholy", "costly", "deadly", "elderly",
    "orderly", "lively", "curly", "chilly", "smelly", "hilly", "oily", "wily", "sly", "ply", "imply", "comply", "multiply",
    "actually", "exactly", "finally", "usually", "hardly", "jelly", "bubbly", "cuddly", "wobbly", "prickly", "sickly",
    "manly", "womanly", "worldly", "heavenly", "ghastly", "ghostly", "beastly", "cowardly", "scholarly", "kindly", "timely",
    "homely", "comely", "surly", "burly", "gully", "rally", "tally", "sally", "dolly", "folly", "holly", "molly", "polly",
    "lily", "billy", "emily", "kelly", "sully", "dully", "gnarly", "pearly", "measly", "bodily", "godly", "ungodly",
    "unruly", "untimely", "leisurely", "neighborly", "neighbourly", "fatherly", "motherly", "brotherly", "sisterly",
    "quarterly", "northerly", "southerly", "easterly", "westerly", "stately", "portly", "courtly", "princely", "queenly",
    "saintly", "shapely", "unsightly", "sprightly", "steely", "woolly", "wooly", "grisly", "grizzly", "frilly", "gangly",
    "anomaly", "rely", "reply", "early",
];

/// Past participles that don't end in -ed.
const PARTICIPLES: &[&str] = &[
    "thrown", "eaten", "sung", "read", "sent", "broken", "driven", "done", "built", "seen", "told", "shut", "hit", "fed", "made",
    "given", "taken", "written", "known", "shown", "chosen", "found", "held", "kept", "left", "lost", "paid", "put", "said",
    "sold", "brought", "bought", "caught", "taught", "thought", "begun", "drawn", "drunk", "forgotten", "frozen", "hidden",
    "ridden", "risen", "shaken", "spoken", "stolen", "sworn", "torn", "worn", "woken", "beaten", "bitten", "blown", "born",
    "cut", "set", "let", "hurt", "spent", "lent", "bent", "dealt", "heard", "meant", "met", "led", "laid", "fled", "bound",
    "ground", "wound", "struck", "stuck", "hung", "flung", "won", "spun", "shot", "slain", "lit", "fought", "sought", "grown",
    "thrust", "cast", "split", "spread", "quit", "rid", "shed", "sewn", "sown", "shorn", "strewn", "swollen", "understood",
    "withdrawn", "overcome", "overtaken", "overthrown", "undertaken", "upheld", "mistaken", "misled", "forbidden", "forgiven",
];

/// -ed words that are adjectives after "to be" (not passive).
const NOT_PASSIVE: &[&str] = &[
    "tired", "married", "interested", "based", "located", "concerned", "worried", "bored", "scared", "pleased", "supposed",
    "used", "engaged", "dressed", "related", "involved", "qualified", "prepared", "experienced", "advanced", "detailed",
    "limited", "talented", "complicated", "sophisticated", "determined", "dedicated", "satisfied", "surprised", "amazed",
    "ashamed", "embarrassed", "frightened", "terrified", "confused", "disappointed", "relaxed", "stressed", "annoyed",
    "exhausted", "delighted", "thrilled", "devoted", "crowded", "beloved", "aged", "naked", "wicked", "ragged", "sacred",
    "rugged", "crooked", "learned", "need", "speed", "feed", "seed", "breed", "bleed", "proceed", "succeed", "exceed", "indeed",
    "shed", "bed", "red", "led", "fed", "wed", "sled", "fled", "bred",
];

fn lists() -> &'static Lists {
    static L: OnceLock<Lists> = OnceLock::new();
    L.get_or_init(|| {
        let mut phrases: HashMap<String, Vec<(&'static str, Vec<String>)>> = HashMap::new();
        let mut add = |p: &str, kind: &'static str, fixes: Vec<String>| {
            phrases.entry(p.to_lowercase()).or_default().push((kind, fixes));
        };
        for q in QUALIFIERS {
            add(q, "Qualifier", vec![String::new()]);
        }
        for q in INTENSIFIERS {
            add(q, "Intensifier", vec![]);
        }
        for q in FILLERS {
            add(q, "Filler", vec![String::new()]);
        }
        for line in HIDDEN {
            let mut parts = line.split('|');
            let (Some(lv), Some(noun), Some(verb)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let lv: Vec<&str> = lv.split(' ').collect();
            let vb = verb_forms(verb);
            for (i, f) in lv.iter().enumerate() {
                if let Some(v) = vb.get(i) {
                    add(&format!("{f} {noun}"), "HiddenAction", vec![v.clone()]);
                }
            }
        }
        for (p, f) in NEGATIVE {
            add(p, "Negative", vec![f.to_string()]);
        }
        for line in WEAK {
            let mut parts = line.split('|');
            let (Some(v), Some(advs), Some(better)) = (parts.next(), parts.next(), parts.next()) else { continue };
            let forms = forms_of(v);
            let better: Vec<[String; 4]> = better.split(' ').map(forms_of).collect();
            for adv in advs.split(' ') {
                for (i, f) in forms.iter().enumerate() {
                    add(&format!("{f} {adv}"), "WeakVerb", better.iter().map(|b| b[i].clone()).collect());
                }
            }
        }
        // (plainer words, then Remove: "use simpler alternatives or remove")
        for (p, f) in SIMPLER {
            let mut fixes: Vec<String> = f.split('|').filter(|x| !x.is_empty()).map(str::to_string).collect();
            fixes.push(String::new());
            add(p, "Simpler", fixes);
        }
        let longest = phrases.keys().map(|k| k.split(' ').count()).max().unwrap_or(1);
        Lists {
            phrases,
            longest,
            not_adverbs: NOT_ADVERBS.iter().copied().filter(|w| !w.is_empty()).collect(),
            participles: PARTICIPLES.iter().copied().collect(),
            not_passive: NOT_PASSIVE.iter().copied().collect(),
        }
    })
}

/// "decide decided decides deciding decided" or one word (its regular forms), as
/// [base, past, -s, -ing, participle].
fn verb_forms(spec: &str) -> Vec<String> {
    let w: Vec<&str> = spec.split(' ').collect();
    // ("refer to referred to refers to referring to referred to": two-word forms)
    if w.len() == 10 {
        return w.chunks(2).map(|c| c.join(" ")).collect();
    }
    if w.len() >= 5 {
        return w.iter().take(5).map(|s| s.to_string()).collect();
    }
    if w.len() == 2 {
        let f = regular(w[0]);
        return f.iter().map(|x| format!("{x} {}", w[1])).chain(std::iter::once(format!("{} {}", f[1], w[1]))).collect();
    }
    let f = regular(w[0]);
    vec![f[0].clone(), f[1].clone(), f[2].clone(), f[3].clone(), f[1].clone()]
}

/// "run:ran:runs:running" or a regular verb, as [base, past, -s, -ing].
fn forms_of(spec: &str) -> [String; 4] {
    let p: Vec<&str> = spec.split(':').collect();
    if p.len() == 4 {
        return [p[0].into(), p[1].into(), p[2].into(), p[3].into()];
    }
    regular(p[0])
}

fn regular(v: &str) -> [String; 4] {
    let cons = |c: char| !"aeiou".contains(c);
    let past;
    let ing;
    let s;
    if let Some(stem) = v.strip_suffix('e') {
        past = format!("{v}d");
        ing = format!("{stem}ing");
    } else if v.ends_with('y') && v.len() > 1 && cons(v.chars().rev().nth(1).unwrap_or('a')) {
        past = format!("{}ied", &v[..v.len() - 1]);
        ing = format!("{v}ing");
    } else {
        past = format!("{v}ed");
        ing = format!("{v}ing");
    }
    if v.ends_with('y') && v.len() > 1 && cons(v.chars().rev().nth(1).unwrap_or('a')) {
        s = format!("{}ies", &v[..v.len() - 1]);
    } else if v.ends_with("sh") || v.ends_with("ch") || v.ends_with('s') || v.ends_with('x') {
        s = format!("{v}es");
    } else {
        s = format!("{v}s");
    }
    [v.to_string(), past, s, ing]
}

const BE: &[&str] = &["am", "is", "are", "was", "were", "been", "being", "get", "gets", "got", "gotten", "getting", "isn't", "aren't", "wasn't", "weren't"];

/// Keeps the case of the flagged words' first letter on a replacement.
fn cased(flagged: &str, fix: &str) -> String {
    if flagged.chars().next().is_some_and(|c| c.is_uppercase()) {
        let mut c = fix.chars();
        match c.next() {
            Some(f) => f.to_uppercase().chain(c).collect(),
            None => String::new(),
        }
    } else {
        fix.to_string()
    }
}

fn issue(text: &str, a: usize, b: usize, kind: &'static str, fixes: &[String]) -> Issue {
    let flagged = &text[a..b];
    let fixes = fixes
        .iter()
        .map(|f| {
            if f.is_empty() {
                // (the space or comma after it goes too)
                let rest = &text[b..];
                let n = rest.len() - rest.trim_start_matches([',', ' ']).len();
                Fix::Cut(n)
            } else {
                Fix::Replace(cased(flagged, f))
            }
        })
        .collect();
    Issue { start: a, end: b, rule: format!("readability:{kind}"), kind, tone: Tone::Style, message: advice(kind).to_string(), fixes }
}

/// A paragraph's issues (byte offsets into it, sentences first) and counts.
pub fn check(text: &str) -> (Vec<Issue>, Counts) {
    let words = words_of(text);
    let sents = sentences_of(text);
    let mut out = Vec::new();
    let mut c = Counts { letters: words.iter().map(|w| w.letters).sum(), chars: text.chars().count(), words: words.len(), sentences: sents.len(), paragraphs: usize::from(!words.is_empty()), adverbs: 0 };
    // hard sentences
    for &(a, b) in &sents {
        let ws: Vec<&Word> = words.iter().filter(|w| w.a >= a && w.b <= b).collect();
        if ws.len() < 14 {
            continue;
        }
        let g = ari(ws.iter().map(|w| w.letters).sum(), ws.len(), 1);
        let kind = if g >= TARGET + 5 { "VeryHard" } else if g > TARGET { "Hard" } else { continue };
        let (sa, sb) = (ws[0].a, ws.last().map(|w| w.b).unwrap_or(b));
        out.push(issue(text, sa, sb, kind, &[]));
    }
    // phrases, longest first, words marked once
    let l = lists();
    let mut taken = vec![false; words.len()];
    let mut i = 0;
    while i < words.len() {
        let mut hit = false;
        for n in (1..=l.longest.min(words.len() - i)).rev() {
            if taken[i..i + n].iter().any(|t| *t) {
                continue;
            }
            // (a phrase doesn't run over a sentence's end)
            if sents.iter().any(|&(_, e)| words[i].a < e && words[i + n - 1].b > e) {
                continue;
            }
            let key: String = words[i..i + n].iter().map(|w| w.low.as_str()).collect::<Vec<_>>().join(" ");
            if let Some(found) = l.phrases.get(&key) {
                let (kind, fixes) = &found[0];
                // ("don't have to", "didn't have to": "have to" is "need to", not "lack")
                let last = words[i + n - 1].low.as_str();
                if *kind == "Negative" && matches!(last, "have" | "has" | "had") && words.get(i + n).is_some_and(|w| w.low == "to" || w.low == "got") {
                    continue;
                }
                out.push(issue(text, words[i].a, words[i + n - 1].b, kind, fixes));
                for t in &mut taken[i..i + n] {
                    *t = true;
                }
                i += n;
                hit = true;
                break;
            }
        }
        if !hit {
            i += 1;
        }
    }
    // passive voice: a form of "be" or "get" (after has/have/had for "been"), then a participle
    for k in 0..words.len().saturating_sub(1) {
        let w = &words[k].low;
        if !BE.contains(&w.as_str()) {
            continue;
        }
        let next = &words[k + 1];
        let p = next.low.as_str();
        if next.a - words[k].b > 2 || BE.contains(&p) {
            continue;
        }
        let participle = (p.ends_with("ed") && p.len() > 4 && !l.not_passive.contains(p)) || l.participles.contains(p);
        if !participle || taken[k + 1] {
            continue;
        }
        // (back to "has been", "is being")
        let mut a = k;
        if (w == "been" || w == "being") && k > 0 && ["has", "have", "had", "is", "are", "was", "were", "having"].contains(&words[k - 1].low.as_str()) {
            a = k - 1;
        }
        out.push(issue(text, words[a].a, next.b, "Passive", &[]));
        taken[k + 1] = true;
        taken[k] = true;
    }
    // adverbs: -ly words (counted even under another mark; marked when free)
    for (k, w) in words.iter().enumerate() {
        let s = w.low.as_str();
        if !(s.ends_with("ly") && s.len() > 4 && s.chars().all(|c| c.is_alphabetic()) && !l.not_adverbs.contains(s)) {
            continue;
        }
        c.adverbs += 1;
        if !taken[k] {
            out.push(issue(text, w.a, w.b, "Adverb", &[]));
        }
    }
    out.sort_by_key(|i| (i.start, !matches!(i.kind, "VeryHard" | "Hard")));
    (out, c)
}

/// The whole body's report (its paragraphs' text).
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub counts: Counts,
    /// Issues per kind (KINDS' order).
    pub by_kind: [usize; 11],
}

impl Report {
    pub fn grade(&self) -> i32 {
        ari(self.counts.letters, self.counts.words, self.counts.sentences)
    }
    pub fn n(&self, kind: &str) -> usize {
        if kind == "Adverb" {
            return self.counts.adverbs;
        }
        KINDS.iter().position(|k| k.0 == kind).map(|i| self.by_kind[i]).unwrap_or(0)
    }
    /// "Aim for N or fewer" for adverbs: a third of the paragraphs, rounded.
    pub fn adverb_goal(&self) -> usize {
        (self.counts.paragraphs as f64 / 3.0).round() as usize
    }
    /// Passive voice: a fifth of the sentences, rounded.
    pub fn passive_goal(&self) -> usize {
        (self.counts.sentences as f64 / 5.0).round() as usize
    }
    /// Reading time ("0h 1m 15s") at READ_WPM.
    pub fn reading_time(&self) -> String {
        let s = self.counts.words * 60 / READ_WPM;
        format!("{}h {}m {}s", s / 3600, s / 60 % 60, s % 60)
    }
    pub fn add(&mut self, issues: &[Issue], c: Counts) {
        self.counts += c;
        for i in issues {
            if let Some(k) = KINDS.iter().position(|k| k.0 == i.kind) {
                self.by_kind[k] += 1;
            }
        }
    }
}

/// The body's report, made from its text (paragraphs split at the paragraph marks).
pub fn report(text: &str) -> Report {
    let mut r = Report::default();
    for para in text.split(|c: char| pg_core::body::is_para_end(c)) {
        let (issues, c) = check(para);
        r.add(&issues, c);
    }
    r
}

/// "1 of 13 sentences is very hard to read." and the like.
pub fn sentence_line(kind: &str, n: usize, of: usize) -> String {
    let k = KINDS.iter().find(|k| k.0 == kind).unwrap_or(&KINDS[0]);
    format!("of {of} {}.", if n == 1 { k.1 } else { k.2 })
}

/// "adverbs. Aim for 1 or fewer." and the like (after the count).
pub fn kind_line(r: &Report, kind: &str) -> String {
    let n = r.n(kind);
    let k = KINDS.iter().find(|k| k.0 == kind).unwrap_or(&KINDS[2]);
    let name = if n == 1 { k.1 } else { k.2 };
    match kind {
        "Adverb" => {
            let g = r.adverb_goal();
            if n > g { format!("{name}. Aim for {g} or fewer.") } else { format!("{name}. Well done.") }
        }
        "Passive" => {
            let g = r.passive_goal();
            if n > g { format!("{name}. Cut to {g} or fewer.") } else { format!("{name}. Nice work.") }
        }
        _ => format!("{name}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(t: &str) -> Vec<(String, &'static str)> {
        check(t).0.iter().map(|i| (t[i.start..i.end].to_string(), i.kind)).collect()
    }

    #[test]
    fn grade_is_the_readability_index() {
        // 71 letters, 23 words, 1 sentence: 4.61 → 5
        assert_eq!(ari(71, 23, 1), 5);
        assert_eq!(ari(81, 22, 3), 0);
        assert_eq!(grade_text(17), "Post-graduate");
        assert_eq!(grade_text(16), "Grade 16");
        assert_eq!(verdict(9, 100), "Good");
        assert_eq!(verdict(13, 100), "OK");
        assert_eq!(verdict(14, 100), "Poor");
        assert_eq!(verdict(30, 13), "Good");
    }

    #[test]
    fn counts_letters_words_sentences() {
        let (_, c) = check("He ran quickly. The ball was thrown by him. I think you should utilize a pen.");
        assert_eq!((c.letters, c.chars, c.words, c.sentences), (59, 77, 16, 3));
    }

    #[test]
    fn hard_and_very_hard_sentences() {
        let s = |w: &str, n: usize| {
            let v: Vec<&str> = std::iter::repeat(w).take(n).collect();
            format!("{}.", v.join(" "))
        };
        // 5 letters a word: 14 words → 9.62 → hard; 13 words never; 23 → 13.62 → very hard
        assert_eq!(kinds(&s("apple", 15)).first().map(|k| k.1), Some("Hard"));
        assert!(kinds(&s("garden", 13)).iter().all(|k| k.1 != "Hard" && k.1 != "VeryHard"));
        assert_eq!(kinds(&s("apple", 23)).first().map(|k| k.1), Some("VeryHard"));
        assert_eq!(kinds(&s("cats", 24)).first().map(|k| k.1), None);
        assert_eq!(kinds(&s("cats", 25)).first().map(|k| k.1), Some("Hard"));
    }

    #[test]
    fn weakeners_and_simpler_words() {
        let k = kinds("He ran quickly. The ball was thrown by him. I think you should utilize a pen. We made a decision. It was very good. They did not remember. Basically, it rained.");
        let has = |w: &str, kind: &str| k.iter().any(|x| x.0 == w && x.1 == kind);
        assert!(has("ran quickly", "WeakVerb"));
        assert!(has("was thrown", "Passive"));
        assert!(has("I think", "Qualifier"));
        assert!(has("utilize", "Simpler"));
        assert!(has("made a decision", "HiddenAction"));
        assert!(has("very", "Intensifier"));
        assert!(has("did not remember", "Negative"));
        assert!(has("Basically", "Filler"));
        // "don't have to" is "need not", not "lack"
        assert!(kinds("You don’t have to but it helps.").iter().all(|x| x.1 != "Negative"));
        assert!(kinds("They don't have time.").iter().any(|x| x.1 == "Negative"));
        // a removed filler takes its comma and space with it
        let (is, _) = check("Basically, it rained.");
        assert_eq!(is[0].fixes[0].edit(is[0].start, is[0].end), (0, 11, String::new()));
        // fixes keep the capital
        let (is, _) = check("Utilize it.");
        assert_eq!(is[0].fixes[0], Fix::Replace("Use".into()));
        // plainer words first, Remove last
        let (is, _) = check("We met in the process of moving.");
        assert_eq!(is[0].fixes, vec![Fix::Replace("while".into()), Fix::Replace("in".into()), Fix::Cut(1)]);
    }

    #[test]
    fn adverbs_and_passive_rules() {
        let k = kinds("They badly went. The family left early. She was tired. The cake is eaten. It has been sung. He walked slowly.");
        assert!(k.contains(&("badly".into(), "Adverb")));
        assert!(!k.iter().any(|x| x.0 == "family" || x.0 == "early"));
        assert!(!k.iter().any(|x| x.0 == "was tired"));
        assert!(k.contains(&("is eaten".into(), "Passive")));
        assert!(k.contains(&("has been sung".into(), "Passive")));
        assert!(k.contains(&("walked slowly".into(), "WeakVerb")));
        // ("be" alone isn't counted: "will be opened", "may be shocked")
        assert!(!kinds("You may even be shocked.").iter().any(|x| x.1 == "Passive"));
        let (_, c) = check("He walked slowly. They badly went.");
        assert_eq!(c.adverbs, 2);
    }

    #[test]
    fn goals_and_lines() {
        let mut r = Report::default();
        r.counts.paragraphs = 5;
        r.counts.sentences = 11;
        r.counts.adverbs = 3;
        assert_eq!(r.adverb_goal(), 2);
        assert_eq!(kind_line(&r, "Adverb"), "adverbs. Aim for 2 or fewer.");
        assert_eq!(r.passive_goal(), 2);
        assert_eq!(kind_line(&r, "Passive"), "uses of passive voice. Nice work.");
        r.counts.words = 30;
        assert_eq!(r.reading_time(), "0h 0m 7s");
        assert_eq!(sentence_line("Hard", 1, 13), "of 13 sentences is hard to read.");
    }
}
