//! View > Customize Toolbar…, the same in every app of the suite (Keydeck's, measured on
//! Keynote 15.4 / Pages 15 for macOS 26, made the standard). Each app keeps its own items,
//! default set, icons and saved layout and lays its toolbar out itself; this holds the rest:
//!
//! - the sheet that drops down from the toolbar: "Drag your favorite items into the toolbar…"
//!   (items already in the toolbar dimmed, as on the Mac), "… or drag the default set into the
//!   toolbar." with the default set drawn as the toolbar shows it (title and » included),
//!   Show: Icon and Text / Icon Only / Text Only, Done;
//! - dragging: an item from the sheet into the toolbar, along the toolbar, or off it; Space,
//!   Flexible Space and Separator as any item. While something is over the toolbar a gap as wide
//!   as it opens where it would land and the items slide apart; the place an item was lifted from
//!   closes up; an item dragged off vanishes in a puff, one dropped elsewhere from the sheet (or
//!   one that can't be removed) flies back to where it came from;
//! - while customizing, spaces drawn as outlines (Space a box, Flexible Space a box with ←···→
//!   across it, the Separator a line) and grabbable like any item.
//!
//! An app calls, per frame: `begin` with its toolbar's rect, then lays out `view(list)` (the list
//! with the dragged item lifted out and the gaps put in: `gap_w` gives a gap's width), telling
//! `place` where each entry went and `grab` when one starts being dragged (`space` draws and grabs
//! a space); then `sheet` and `overlay`, saving the list `overlay` returns.

use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Sense, Stroke};

use crate::{capsule, theme, usertheme};

/// How an entry looks in the sheet (and under the pointer while dragged).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    /// One symbol: a circle.
    Circle,
    /// Several symbols in one capsule (Format | Animate | Document, Reply · Reply All · Forward).
    Group(u8),
    /// A wide control this many points across (a search or Move to… field, Zoom's pop-up): its
    /// capsule, filled in by the app's `glyph` (slot 0, the whole capsule's rect).
    Wide(f32),
    Space,
    Flex,
    Separator,
}

impl Look {
    pub fn is_space(self) -> bool {
        matches!(self, Look::Space | Look::Flex | Look::Separator)
    }
}

/// One palette entry.
#[derive(Clone, Debug)]
pub struct Entry {
    pub id: String,
    /// The name in the sheet (Mail's paletteLabel where it differs from the toolbar's title).
    pub label: String,
    pub tip: String,
    pub look: Look,
    /// Whether it can be dragged off the toolbar (Mail's tracking separators can't).
    pub removable: bool,
    /// Whether it appears in the sheet's grid (an entry only in the default set has false).
    pub in_palette: bool,
    /// Its name is already on it (a text button, Studio's): none under it in the sheet.
    pub named: bool,
}

impl Entry {
    pub fn new(id: impl Into<String>, label: impl Into<String>, tip: impl Into<String>, look: Look) -> Self {
        Entry { id: id.into(), label: label.into(), tip: tip.into(), look, removable: true, in_palette: true, named: false }
    }

    pub fn fixed(mut self) -> Self {
        self.removable = false;
        self
    }

    pub fn hidden(mut self) -> Self {
        self.in_palette = false;
        self
    }

    pub fn named(mut self) -> Self {
        self.named = true;
        self
    }

    /// Columns it takes in the sheet's grid (a capsule of three or more, or a wide field: two).
    fn span(&self) -> usize {
        match self.look {
            Look::Group(n) if n >= 3 => 2,
            Look::Wide(w) if w > 110.0 => 2,
            _ => 1,
        }
    }
}

/// What an app supplies: its entries in the sheet's order, its default set, and how to draw a
/// symbol (`glyph(painter, id, slot, rect, colour)`: slot k of a Group, 0 for a Circle; for a Wide
/// entry the whole capsule's rect, to fill with its contents).
pub struct Spec<'a> {
    pub items: Vec<Entry>,
    pub defaults: Vec<String>,
    /// The document's name, drawn in the default set strip after `title_after` entries.
    pub title: Option<String>,
    pub title_after: usize,
    pub accent: Color32,
    pub on_accent: Color32,
    pub glyph: &'a dyn Fn(&Painter, &str, usize, Rect, Color32),
    /// Buttons of the app's own at the sheet's foot, left of Done (Studio's Restore Defaults,
    /// Save As Default); `sheet` returns the one clicked.
    pub extra: Vec<&'static str>,
}

impl Spec<'_> {
    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.items.iter().find(|e| e.id == id)
    }

    fn look(&self, id: &str) -> Look {
        self.entry(id).map_or(Look::Circle, |e| e.look)
    }
}

/// What is being dragged.
#[derive(Clone, Debug, PartialEq)]
pub enum Payload {
    /// An item; `from` is its place in the toolbar (None: from the sheet, not in the toolbar).
    Item { id: String, from: Option<usize>, palette: bool },
    /// The sheet's default set strip.
    Defaults,
}

#[derive(Clone, Debug)]
struct Drag {
    payload: Payload,
    /// Where it was picked up (a flight back ends there).
    origin: Pos2,
}

/// A gap opening (or closing) before the entry at `slot` of the list without the dragged item.
#[derive(Clone, Copy, Debug)]
struct Gap {
    slot: usize,
    w: f32,
    target: f32,
}

#[derive(Clone, Debug)]
struct Fly {
    id: String,
    from: Pos2,
    to: Pos2,
    t0: f64,
}

/// The state an app keeps (one per toolbar).
#[derive(Clone, Debug)]
pub struct Custom {
    drag: Option<Drag>,
    bar: Rect,
    /// Each entry's place last frame (index in the list, rect), and this frame's so far.
    rects: Vec<(usize, Rect)>,
    next: Vec<(usize, Rect)>,
    gaps: Vec<Gap>,
    gap_w: Option<f32>,
    last_frame: u64,
    poof: Option<(Pos2, f64)>,
    fly: Option<Fly>,
    /// The sheet: when it began dropping down (or going back up), and how tall it was.
    open_t: Option<f64>,
    closing: Option<f64>,
    sheet_h: f32,
}

impl Default for Custom {
    fn default() -> Self {
        Custom { drag: None, bar: Rect::NOTHING, rects: Vec::new(), next: Vec::new(), gaps: Vec::new(), gap_w: None, last_frame: 0, poof: None, fly: None, open_t: None, closing: None, sheet_h: 0.0 }
    }
}

/// The gap's pseudo-entry in `view`.
const GAP: &str = "\u{1}gap:";

/// A space's least width while customizing (so it can be seen and grabbed).
pub const SPACE_W: f32 = 30.0;
pub const FLEX_MIN_W: f32 = 44.0;
/// How long a gap takes to open or close, the sheet to drop down, a flight back, a puff.
const GAP_S: f32 = 0.05;
const SHEET_S: f32 = 0.25;
const FLY_S: f32 = 0.25;
const POOF_S: f32 = 0.35;

/// A gap's width if `id` is one of `view`'s gaps.
pub fn gap_w(id: &str) -> Option<f32> {
    id.strip_prefix(GAP).and_then(|w| w.parse().ok())
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

impl Custom {
    /// Start of the toolbar's layout: its rect (drops land there).
    pub fn begin(&mut self, bar: Rect) {
        self.bar = bar;
        self.rects = std::mem::take(&mut self.next);
    }

    /// Several rows (Mail's toolbar over three columns): the union of their rects.
    pub fn add_bar(&mut self, bar: Rect) {
        self.bar = if self.bar.is_positive() { self.bar.union(bar) } else { bar };
    }

    /// Where entry `index` of the list went this frame.
    pub fn place(&mut self, index: usize, rect: Rect) {
        self.next.push((index, rect));
    }

    pub fn bar(&self) -> Rect {
        self.bar
    }

    /// Whether something is being dragged.
    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// The item being dragged, if any.
    pub fn dragged_id(&self) -> Option<&str> {
        match &self.drag {
            Some(Drag { payload: Payload::Item { id, .. }, .. }) => Some(id),
            _ => None,
        }
    }

    /// The width the dragged item takes in the toolbar (the gap opened for it); without one an
    /// estimate from its look.
    pub fn set_gap_w(&mut self, w: f32) {
        self.gap_w = Some(w);
    }

    /// `resp` (entry `index`, `id`) began being dragged: lift it.
    pub fn grab(&mut self, resp: &egui::Response, index: usize, id: &str) -> bool {
        if !resp.drag_started() {
            return false;
        }
        self.lift(index, id, resp.rect);
        true
    }

    /// Entry `index` (`id`, at `rect`) began being dragged: lift it.
    pub fn lift(&mut self, index: usize, id: &str, rect: Rect) {
        self.start(Payload::Item { id: id.to_string(), from: Some(index), palette: false }, rect.center(), rect.width());
    }

    fn start(&mut self, payload: Payload, origin: Pos2, w: f32) {
        self.gaps.clear();
        self.gap_w = None;
        // (the place it was lifted from starts as a gap of its width: it closes, or stays while
        // the pointer is still over it)
        if let Payload::Item { from: Some(f), palette: false, .. } = &payload {
            self.gaps.push(Gap { slot: *f, w, target: w });
        }
        self.drag = Some(Drag { payload, origin });
    }

    /// While customizing: a space drawn as its outline and grabbed like any item. `look` is
    /// Space, Flex or Separator.
    pub fn space(&mut self, ui: &mut egui::Ui, rect: Rect, index: usize, id: &str, look: Look) -> egui::Response {
        let resp = ui.interact(rect, ui.scope_id().with(("tb-space", index)), Sense::click_and_drag());
        paint_space(ui.painter(), rect, look, if resp.hovered() { 1.0 } else { 0.8 });
        self.place(index, rect);
        self.grab(&resp, index, id);
        resp
    }

    /// The list to lay out this frame: the dragged item lifted out and the gaps put in (as ids
    /// `gap_w` knows), each with its index in `list` (None for a gap).
    pub fn view(&self, list: &[String]) -> Vec<(String, Option<usize>)> {
        let from = match &self.drag {
            Some(Drag { payload: Payload::Item { from: Some(f), palette: false, .. }, .. }) => Some(*f),
            _ => None,
        };
        let rest: Vec<usize> = (0..list.len()).filter(|i| Some(*i) != from).collect();
        let mut out = Vec::with_capacity(list.len() + 2);
        for s in 0..=rest.len() {
            for g in self.gaps.iter().filter(|g| g.slot == s && g.w > 0.5) {
                out.push((format!("{GAP}{}", g.w), None));
            }
            if let Some(&i) = rest.get(s) {
                out.push((list[i].clone(), Some(i)));
            }
        }
        out
    }

    /// The list's ids only (`view` without the indices).
    pub fn view_ids(&self, list: &[String]) -> (Vec<String>, Vec<Option<usize>>) {
        self.view(list).into_iter().unzip()
    }

    /// Whether an animation is playing (the app keeps repainting).
    pub fn animating(&self) -> bool {
        self.drag.is_some() || !self.gaps.is_empty() || self.poof.is_some() || self.fly.is_some() || self.open_t.is_some() || self.closing.is_some()
    }

    fn estimate_w(spec: &Spec, id: &str) -> f32 {
        match spec.look(id) {
            Look::Circle => capsule::HEIGHT + 8.0,
            Look::Group(n) => n as f32 * 40.0 + 2.0 * capsule::PAD + 8.0,
            Look::Wide(w) => w + 8.0,
            Look::Space => SPACE_W,
            Look::Flex => FLEX_MIN_W,
            Look::Separator => 12.0,
        }
    }

    /// After the toolbar and the sheet: the dragged item under the pointer, the gaps opening and
    /// closing, and what happens when it is let go; the puff of a removed item and the flight
    /// back of one dropped elsewhere. Returns the toolbar's new list when it changed.
    pub fn overlay(&mut self, ctx: &egui::Context, spec: &Spec, list: &[String]) -> Option<Vec<String>> {
        let now = ctx.input(|i| i.time);
        let layer = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, egui::Id::unique("tbcustom-overlay")));
        if let Some((at, t0)) = self.poof {
            let t = (now - t0) as f32 / POOF_S;
            if t >= 1.0 {
                self.poof = None;
            } else {
                poof(&layer, at, t);
                ctx.request_repaint();
            }
        }
        if let Some(f) = &self.fly {
            let t = (now - f.t0) as f32 / FLY_S;
            if t >= 1.0 {
                self.fly = None;
            } else {
                let at = f.from + (f.to - f.from) * ease(t);
                if let Some(e) = spec.entry(&f.id) {
                    image(&layer, spec, e, at, 1.0 - 0.3 * t);
                }
                ctx.request_repaint();
            }
        }
        // the gaps move once a frame
        let frame = ctx.cumulative_frame_nr();
        let step = frame != self.last_frame;
        self.last_frame = frame;
        let Some(drag) = self.drag.clone() else {
            self.gaps.clear();
            return None;
        };
        let Some(p) = ctx.pointer_latest_pos() else { return None };
        let over = self.bar.expand2(vec2(0.0, 14.0)).contains(p);
        let from = match &drag.payload {
            Payload::Item { from: Some(f), palette: false, .. } => Some(*f),
            _ => None,
        };
        // the slot: before the first entry (of the list without the dragged one) whose middle is
        // right of the pointer
        let mut rects: Vec<(usize, Rect)> = self.rects.iter().copied().filter(|(i, _)| Some(*i) != from).collect();
        rects.sort_by_key(|(i, _)| *i);
        let rest_of = |i: usize| if from.is_some_and(|f| i > f) { i - 1 } else { i };
        let rest_len = list.len() - usize::from(from.is_some());
        let slot = rects.iter().find(|(_, r)| p.x < r.center().x).map(|(i, _)| rest_of(*i)).unwrap_or(rest_len);
        let target_slot = match &drag.payload {
            Payload::Item { .. } if over => Some(slot),
            _ => None,
        };
        let gw = match &drag.payload {
            Payload::Item { id, .. } => self.gap_w.unwrap_or_else(|| Self::estimate_w(spec, id)),
            Payload::Defaults => 0.0,
        };
        if step {
            let dt = ctx.input(|i| i.stable_dt).min(0.1);
            let k = 1.0 - (-dt / GAP_S).exp();
            if let Some(s) = target_slot {
                if !self.gaps.iter().any(|g| g.slot == s) {
                    self.gaps.push(Gap { slot: s, w: 0.0, target: gw });
                }
            }
            for g in &mut self.gaps {
                g.target = if Some(g.slot) == target_slot { gw } else { 0.0 };
                g.w += (g.target - g.w) * k;
                if (g.target - g.w).abs() < 0.5 {
                    g.w = g.target;
                }
            }
            self.gaps.retain(|g| g.target > 0.0 || g.w > 0.5);
        }
        // the dragged item under the pointer
        match &drag.payload {
            Payload::Item { id, .. } => {
                if let Some(e) = spec.entry(id) {
                    image(&layer, spec, e, p, 0.95);
                    theme::centered(&layer, p + vec2(0.0, 32.0), &e.label, FontId::proportional(11.0), theme::TEXT());
                }
            }
            Payload::Defaults => {
                let r = Rect::from_center_size(p, vec2(160.0, 34.0));
                layer.rect_filled(r, 17.0, usertheme::color("control-bg", theme::gray(0x40)).gamma_multiply(0.95));
                theme::centered(&layer, p, "Default Set", FontId::proportional(12.0), theme::TEXT());
                if over {
                    layer.rect_stroke(self.bar, 10.0, Stroke::new(2.0, spec.accent), egui::StrokeKind::Inside);
                }
            }
        }
        ctx.request_repaint();
        if !ctx.input(|i| i.pointer.any_released()) {
            return None;
        }
        self.drag = None;
        self.gaps.clear();
        let mut out: Vec<String> = list.to_vec();
        match drag.payload {
            Payload::Defaults if over => out = spec.defaults.clone(),
            Payload::Defaults => {}
            Payload::Item { id, from, palette } => {
                let space = spec.entry(&id).is_some_and(|e| e.look.is_space());
                // (from the sheet, an item already in the toolbar moves rather than appearing twice)
                let existing = if palette && !space { list.iter().position(|x| *x == id) } else { None };
                if over {
                    let lift = from.or(existing);
                    let mut at = slot;
                    if let Some(f) = lift {
                        out.remove(f);
                        if existing.is_some() && from.is_none() && at > f {
                            at -= 1;
                        }
                    }
                    out.insert(at.min(out.len()), id);
                } else if let (Some(f), false) = (from, palette) {
                    if spec.entry(&id).is_none_or(|e| e.removable) {
                        // dragged off the toolbar: gone, in a puff of smoke
                        out.remove(f);
                        self.poof = Some((p, now));
                    } else {
                        self.fly = Some(Fly { id, from: p, to: drag.origin, t0: now });
                    }
                } else {
                    // dropped elsewhere: back to the sheet
                    self.fly = Some(Fly { id, from: p, to: drag.origin, t0: now });
                }
            }
        }
        (out != list).then_some(out)
    }

    /// Opens the sheet with its drop (call when the app's flag turns on).
    pub fn open_sheet(&mut self) {
        self.closing = None;
        self.open_t = None;
    }

    /// The sheet that drops down from the toolbar. `open` is the app's flag: Done or Escape
    /// start it going back up, and it is set false once it is gone. `mode` is Show's 1 Icon and
    /// Text, 2 Icon Only, 3 Text Only (the app saves it when it changes; None: no Show). The app calls this
    /// every frame. Returns the `extra` button clicked, if any.
    pub fn sheet(&mut self, ctx: &egui::Context, spec: &Spec, list: &[String], open: &mut bool, mut mode: Option<&mut u8>) -> Option<&'static str> {
        if !*open {
            self.open_t = None;
            self.closing = None;
            return None;
        }
        let now = ctx.input(|i| i.time);
        let t0 = *self.open_t.get_or_insert(now);
        let mut t = ease((now - t0) as f32 / SHEET_S);
        if let Some(c0) = self.closing {
            let tc = (now - c0) as f32 / SHEET_S;
            if tc >= 1.0 {
                *open = false;
                self.open_t = None;
                self.closing = None;
                self.drag = None;
                return None;
            }
            t = t.min(1.0 - ease(tc));
        }
        if t < 1.0 {
            ctx.request_repaint();
        }
        let closing = self.closing.is_some();
        if !closing && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.closing = Some(now);
        }
        let screen = ctx.content_rect();
        let bar = if self.bar.is_positive() { self.bar } else { Rect::from_min_size(pos2(screen.min.x + 10.0, screen.min.y + 40.0), vec2(screen.width() - 20.0, 52.0)) };
        let w = (bar.width() - 40.0).clamp(600.0, 1000.0).min(screen.width() - 40.0);
        let top = pos2(bar.center().x, bar.max.y + 6.0);
        // (it slides down from under the toolbar: shown below the toolbar's edge only)
        let h = self.sheet_h.max(200.0);
        let shift = (1.0 - t) * (h + 8.0);
        let mut drag: Option<(Payload, Pos2)> = None;
        let mut done = false;
        let mut extra: Option<&'static str> = None;
        let in_bar = |id: &str| list.iter().any(|x| x == id);
        let area = egui::Area::new(egui::Id::unique("tbcustom-sheet")).order(egui::Order::Foreground).fixed_pos(top - vec2(w / 2.0, shift)).constrain(false).interactable(!closing && t > 0.6);
        let r = area.show(ctx, |ui| {
            ui.set_clip_rect(Rect::from_min_max(pos2(screen.min.x, top.y - 2.0), screen.max));
            egui::Frame::new()
                .fill(usertheme::color("panel-bg", theme::gray(0x2a)))
                .corner_radius(14)
                .stroke(Stroke::new(1.0, usertheme::color("control-border", theme::gray(0x44))))
                .shadow(crate::lite::shadow(egui::Shadow { offset: [0, 8], blur: 28, spread: 0, color: Color32::from_black_alpha(120) }))
                .inner_margin(20)
                .show(ui, |ui| {
                    let inner = w - 40.0;
                    ui.set_width(inner);
                    ui.label(egui::RichText::new("Drag your favorite items into the toolbar…").size(13.5).color(theme::TEXT()));
                    ui.add_space(10.0);
                    let cols = (inner / 104.0).floor().max(4.0) as usize;
                    let cell_w = inner / cols as f32;
                    // the grid scrolls when the window is too short for all of it
                    let grid_h = (screen.max.y - top.y - 320.0).max(160.0);
                    egui::ScrollArea::vertical().max_height(grid_h).auto_shrink([false, true]).show(ui, |ui| {
                        ui.horizontal_wrapped(|ui| {
                            ui.spacing_mut().item_spacing = vec2(0.0, 6.0);
                            for e in spec.items.iter().filter(|e| e.in_palette) {
                                let (r, resp) = ui.allocate_exact_size(vec2(cell_w * e.span() as f32, 82.0), Sense::drag());
                                // (as on the Mac: what's already in the toolbar dimmed, still draggable)
                                let dim = if !e.look.is_space() && in_bar(&e.id) { 0.4 } else { 1.0 };
                                let p = ui.painter();
                                image(p, spec, e, pos2(r.center().x, r.min.y + 24.0), dim);
                                let label = if e.named { String::new() } else { e.label.clone() };
                                let mut job = egui::text::LayoutJob::simple(label, FontId::proportional(12.0), theme::TEXT().gamma_multiply(dim), r.width() - 8.0);
                                job.halign = egui::Align::Center;
                                job.wrap.max_rows = 2;
                                let g = ui.fonts_mut(|f| f.layout_job(job));
                                p.galley(pos2(r.center().x, r.min.y + 49.0), g, theme::TEXT());
                                if resp.drag_started() {
                                    drag = Some((Payload::Item { id: e.id.clone(), from: None, palette: true }, pos2(r.center().x, r.min.y + 24.0)));
                                }
                                if !e.tip.is_empty() {
                                    resp.on_hover_text(&e.tip);
                                }
                            }
                        });
                    });
                    ui.add_space(14.0);
                    ui.label(egui::RichText::new("… or drag the default set into the toolbar.").size(13.5).color(theme::TEXT()));
                    ui.add_space(8.0);
                    let (r, resp) = ui.allocate_exact_size(vec2(inner, 74.0), Sense::drag());
                    default_strip(ui.painter(), spec, r);
                    if resp.drag_started() {
                        drag = Some((Payload::Defaults, r.center()));
                    }
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        // (apps whose toolbar has one look, as Notes', have no Show)
                        if let Some(mode) = mode.as_deref_mut() {
                            ui.label("Show");
                            let names = ["Icon and Text", "Icon Only", "Text Only"];
                            let mut m = (*mode).clamp(1, 3);
                            theme::combo("tbcustom-show").width(150.0).selected_text(names[m as usize - 1]).show_ui(ui, |ui| {
                                for (k, name) in names.iter().enumerate() {
                                    ui.selectable_value(&mut m, k as u8 + 1, *name);
                                }
                            });
                            *mode = m;
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(egui::Button::new(egui::RichText::new("Done").color(spec.on_accent)).fill(spec.accent).min_size(vec2(80.0, 26.0))).clicked() {
                                done = true;
                            }
                            for b in spec.extra.iter().rev() {
                                if ui.add(egui::Button::new(*b).min_size(vec2(0.0, 26.0))).clicked() {
                                    extra = Some(*b);
                                }
                            }
                        });
                    });
                });
        });
        self.sheet_h = r.response.rect.height();
        if done && !closing {
            self.closing = Some(now);
        }
        if let Some((payload, origin)) = drag {
            self.start(payload, origin, 0.0);
        }
        extra
    }
}

/// A space while customizing: Space a box, Flexible Space a box with ←···→ across it, the
/// Separator a line (Keynote's sheet: thin grey outlines).
pub fn paint_space(p: &Painter, rect: Rect, look: Look, alpha: f32) {
    let line = usertheme::color("control-border", theme::gray(0x80)).gamma_multiply(alpha);
    let st = Stroke::new(1.0, line);
    let c = rect.center();
    let h = rect.height().min(30.0);
    match look {
        Look::Separator => {
            p.vline(c.x, (c.y - h / 2.0)..=(c.y + h / 2.0), st);
        }
        Look::Flex => {
            let b = Rect::from_center_size(c, vec2((rect.width() - 4.0).max(h), h));
            p.rect_stroke(b, 2.0, st, egui::StrokeKind::Inside);
            arrows(p, b.shrink2(vec2(5.0, 0.0)), line);
        }
        _ => {
            p.rect_stroke(Rect::from_center_size(c, vec2((rect.width() - 4.0).clamp(8.0, h), h)), 2.0, st, egui::StrokeKind::Inside);
        }
    }
}

/// ←···→ across `r` (Flexible Space).
fn arrows(p: &Painter, r: Rect, col: Color32) {
    let y = r.center().y;
    let st = Stroke::new(1.0, col);
    let (a, b) = (r.min.x, r.max.x);
    p.extend(egui::Shape::dotted_line(&[pos2(a + 4.0, y), pos2(b - 4.0, y)], col, 3.0, 0.6));
    p.line(vec![pos2(a + 4.0, y - 3.5), pos2(a, y), pos2(a + 4.0, y + 3.5)], st);
    p.line(vec![pos2(b - 4.0, y - 3.5), pos2(b, y), pos2(b - 4.0, y + 3.5)], st);
}

/// An entry as the sheet shows it, centred on `c`: a circle with its symbol, a group's capsule,
/// a wide field's capsule, or a space's outline. Returns its width.
pub fn image(p: &Painter, spec: &Spec, e: &Entry, c: Pos2, alpha: f32) -> f32 {
    let fill = usertheme::color("control-bg", theme::gray(0x40)).gamma_multiply(alpha);
    let ink = usertheme::color("icon-color", theme::gray(0xee)).gamma_multiply(alpha);
    let d = capsule::HEIGHT + 3.5;
    match e.look {
        Look::Space => {
            paint_space(p, Rect::from_center_size(c, vec2(34.0, 30.0)), Look::Space, alpha);
            30.0
        }
        Look::Flex => {
            paint_space(p, Rect::from_center_size(c, vec2(34.0, 30.0)), Look::Flex, alpha);
            30.0
        }
        Look::Separator => {
            paint_space(p, Rect::from_center_size(c, vec2(12.0, 30.0)), Look::Separator, alpha);
            12.0
        }
        Look::Circle => {
            p.circle_filled(c, d / 2.0, fill);
            (spec.glyph)(p, &e.id, 0, Rect::from_center_size(c, vec2(22.0, 22.0)), ink);
            d
        }
        Look::Group(n) => {
            let cell = 32.0;
            let r = Rect::from_center_size(c, vec2(n as f32 * cell + 2.0 * capsule::PAD, d));
            p.rect_filled(r, d / 2.0, fill);
            for k in 0..n as usize {
                let x = r.min.x + capsule::PAD + cell * (k as f32 + 0.5);
                (spec.glyph)(p, &e.id, k, Rect::from_center_size(pos2(x, c.y), vec2(20.0, 20.0)), ink);
            }
            r.width()
        }
        Look::Wide(w) => {
            let r = Rect::from_center_size(c, vec2(w, d));
            p.rect_filled(r, d / 2.0, fill);
            (spec.glyph)(p, &e.id, 0, r, ink);
            w
        }
    }
}

/// The default set as the toolbar shows it (labels under the symbols, the title after
/// `title_after` entries, spaces as room, » at the end), on a rounded strip.
fn default_strip(p: &Painter, spec: &Spec, r: Rect) {
    let p = p.with_clip_rect(r);
    p.rect_filled(r, 10.0, usertheme::color("control-bg", theme::gray(0x33)));
    let cy = r.min.y + 28.0;
    let font = FontId::proportional(11.0);
    let label_w = |s: &str| p.layout_no_wrap(s.to_string(), font.clone(), Color32::WHITE).size().x;
    let title_font = FontId::new(14.0, egui::FontFamily::Name("bold".into()));
    let title_w = spec.title.as_ref().map_or(0.0, |t| p.layout_no_wrap(t.clone(), title_font.clone(), Color32::WHITE).size().x + 24.0);
    // each entry's width (labels can make a symbol's cell wider), the flexible spaces' share
    let entries: Vec<&Entry> = spec.defaults.iter().filter_map(|id| spec.entry(id)).collect();
    let width = |e: &Entry| -> f32 {
        match e.look {
            Look::Space => 12.0,
            Look::Flex => 0.0,
            Look::Separator => 10.0,
            Look::Circle => (capsule::HEIGHT + 4.0).max(label_w(&e.label) + 10.0),
            Look::Group(n) => (n as f32 * 32.0 + 2.0 * capsule::PAD + 4.0).max(label_w(&e.label) + 10.0),
            Look::Wide(w) => w + 6.0,
        }
    };
    let more_w = capsule::HEIGHT + 8.0;
    let fixed: f32 = entries.iter().map(|e| width(e)).sum::<f32>() + title_w + more_w + 24.0;
    let flexes = entries.iter().filter(|e| e.look == Look::Flex).count();
    let spare = (r.width() - fixed).max(0.0);
    let flex_w = if flexes > 0 { spare / flexes as f32 } else { 0.0 };
    // (a strip too long for the sheet: everything a little closer, the » keeping its place)
    let squeeze = ((r.width() - more_w - 24.0) / (fixed - more_w - 24.0).max(1.0)).min(1.0);
    let title_w = title_w * squeeze;
    // (with no flexible space the room left goes before the »)
    let mut x = r.min.x + 12.0;
    for (k, e) in entries.iter().enumerate() {
        if k == spec.title_after {
            if let Some(t) = &spec.title {
                p.text(pos2(x + 12.0, cy), Align2::LEFT_CENTER, t, title_font.clone(), theme::TEXT());
                x += title_w;
            }
        }
        let w = if e.look == Look::Flex { flex_w } else { width(e) * squeeze };
        match e.look {
            Look::Space | Look::Flex => {}
            Look::Separator => {
                p.vline(x + w / 2.0, (cy - 14.0)..=(cy + 14.0), Stroke::new(1.0, theme::SEPARATOR()));
            }
            Look::Wide(ww) => {
                // (squeezed: a narrower pill)
                let e = Entry { look: Look::Wide(ww * squeeze), ..(*e).clone() };
                image(&p, spec, &e, pos2(x + w / 2.0, cy), 1.0);
            }
            _ => {
                image(&p, spec, e, pos2(x + w / 2.0, cy), 1.0);
                if !matches!(e.look, Look::Wide(_)) {
                    theme::centered(&p, pos2(x + w / 2.0, cy + 30.0), &e.label, font.clone(), theme::TEXT_DIM());
                }
            }
        }
        x += w;
    }
    if entries.len() <= spec.title_after {
        if let Some(t) = &spec.title {
            p.text(pos2(x + 12.0, cy), Align2::LEFT_CENTER, t, title_font, theme::TEXT());
        }
    }
    // » (the toolbar's overflow button, at its end)
    let c = pos2(r.max.x - 12.0 - capsule::HEIGHT / 2.0, cy);
    p.circle_filled(c, (capsule::HEIGHT + 3.5) / 2.0, usertheme::color("control-bg", theme::gray(0x40)));
    chevrons(&p, c, usertheme::color("icon-color", theme::gray(0xee)));
}

/// » drawn as two chevrons.
fn chevrons(p: &Painter, c: Pos2, col: Color32) {
    let st = Stroke::new(1.8, col);
    for dx in [-3.5, 3.5] {
        p.line(vec![pos2(c.x + dx - 3.0, c.y - 6.0), pos2(c.x + dx + 3.0, c.y), pos2(c.x + dx - 3.0, c.y + 6.0)], st);
    }
}

/// The puff of smoke of an item dragged off the toolbar (`t` 0..1).
fn poof(p: &Painter, at: Pos2, t: f32) {
    for k in 0..7 {
        let a = k as f32 * std::f32::consts::TAU / 7.0 + 0.4;
        let r = 6.0 + 22.0 * ease(t);
        p.circle_filled(at + vec2(a.cos(), a.sin()) * r, 8.0 * (1.0 - t * 0.6), Color32::from_white_alpha(((1.0 - t) * 170.0) as u8));
    }
    p.circle_filled(at, 10.0 * (1.0 - t), Color32::from_white_alpha(((1.0 - t) * 120.0) as u8));
}

/// The toolbar's right-click menu: Icon and Text / Icon Only / Text Only, Customize Toolbar….
/// Returns true when Customize Toolbar… was chosen; `mode` changes when a mode is.
pub fn context_menu(ui: &mut egui::Ui, mode: &mut u8) -> bool {
    for (m, name) in [(1u8, "Icon and Text"), (2, "Icon Only"), (3, "Text Only")] {
        if ui.radio(*mode == m, name).clicked() {
            *mode = m;
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Customize Toolbar…").clicked() {
        ui.close();
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    fn l(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn view_lifts_the_dragged_item_and_puts_gaps_in() {
        let mut c = Custom::default();
        let list = l(&["a", "S", "b", "c"]);
        c.drag = Some(Drag { payload: Payload::Item { id: "S".into(), from: Some(1), palette: false }, origin: Pos2::ZERO });
        c.gaps = vec![Gap { slot: 1, w: 20.0, target: 0.0 }, Gap { slot: 3, w: 30.0, target: 30.0 }];
        let ids: Vec<String> = c.view(&list).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids[0], "a");
        assert_eq!(gap_w(&ids[1]), Some(20.0));
        assert_eq!(ids[2], "b");
        assert_eq!(ids[3], "c");
        assert_eq!(gap_w(&ids[4]), Some(30.0));
        assert_eq!(c.view(&list).iter().filter(|(_, i)| i.is_some()).count(), 3);
    }

    #[test]
    fn gap_ids_are_not_items() {
        assert_eq!(gap_w("Space"), None);
        assert_eq!(gap_w(&format!("{GAP}12.5")), Some(12.5));
    }
}
