//! The toolbar (Notes 4.13, screenshots/toolbar-default.png) and View > Customize Toolbar…
//! (toolbar-customize-sheet.png), on Letters' toolbar code: a list of items chosen by the user
//! (saved in the settings), items next to each other sharing a capsule, spaces separating them
//! and flexible spaces taking the room left over. Notes' toolbar is split at the columns: the
//! items before the folder's title sit over the sidebar, the title and View Options over the
//! list, and the rest (after the tracking separator) over the editor. Gallery view keeps only
//! the items that work without an open note.

use egui::{pos2, vec2, Align2, Color32, Rect, Sense, Stroke};

use kn_ui::tbcustom::{self, Entry, Look, Spec};

use crate::app::App;
use crate::icons::{draw, Glyph};
use crate::look;

pub const HEIGHT: f32 = 52.0;
/// Apple Notes' toolbar buttons (measured on ui-list-view-light): capsules 36.5 pt tall, items
/// 36.5 pt wide, 4.5 pt inside a group's ends; a button on its own is a circle as wide as it's
/// tall; 8 pt between capsules.
const CAP_H: f32 = kn_ui::capsule::HEIGHT;
const ITEM_W: f32 = 36.5;
const CAP_PAD: f32 = kn_ui::capsule::PAD;
const SOLO_W: f32 = kn_ui::capsule::SOLO_W;
const GAP: f32 = 8.0;

pub const TITLE: &str = "Title";
pub const TRACK: &str = "Separator";
pub const SPACE: &str = "Space";
pub const FLEX: &str = "FlexibleSpace";
pub const SEARCH: &str = "Search";
const GAP_ID: &str = "Gap";

/// One toolbar item: our identifier (saved in the settings), label, tooltip, glyph, the menu
/// command it runs (None: a popover or an action of its own).
pub struct Def {
    pub id: &'static str,
    pub label: &'static str,
    pub tip: &'static str,
    pub glyph: Glyph,
    pub command: Option<&'static str>,
}

const fn d(id: &'static str, label: &'static str, tip: &'static str, glyph: Glyph, command: Option<&'static str>) -> Def {
    Def { id, label, tip, glyph, command }
}

/// Every item, in the Customize sheet's order (Notes 4.13's palette).
pub const ITEMS: &[Def] = &[
    d("AddFolder", "Add Folder", "Create a new folder.", Glyph::FolderPlus, Some("New Folder")),
    d("Folders", "Folders", "Show or hide the sidebar.", Glyph::Sidebar, Some("Hide Sidebar")),
    d("Attachments", "Attachments", "Browse attachments.", Glyph::Attachments, Some("Show Attachments Browser")),
    d("NewNote", "New Note", "Create a note.", Glyph::Compose, Some("New Note")),
    d("Format", "Format", "Format text.", Glyph::Format, None),
    d("Checklist", "Checklist", "Make a checklist.", Glyph::Checklist, Some("Checklist")),
    d("Table", "Table", "Add a table.", Glyph::Table, Some("Table")),
    d("Link", "Link", "Add a link.", Glyph::Link, Some("Add Link…")),
    d("Media", "Media", "Add a photo, video or file.", Glyph::Paperclip, None),
    d("Markup", "Markup", "Mark up the note.", Glyph::Markup, Some("Markup")),
    d("Share", "Share this note", "Share this note.", Glyph::Share, None),
    d("Actions", "Actions", "More actions for this note.", Glyph::More, None),
    d(SEARCH, "Search", "Search all notes.", Glyph::Search, None),
    d(SPACE, "Space", "", Glyph::More, None),
    d(FLEX, "Flexible Space", "", Glyph::More, None),
    d("ViewOptions", "View Options", "Change how notes are shown.", Glyph::More, None),
];

/// The toolbar as Notes opens (toolbar-default.png): Add Folder, Folders | title, View Options ‖
/// New Note, ⟷, Format … Markup, ⟷, Share, Actions, Search (without Apple Intelligence's Writing
/// Tools).
pub const DEFAULT: &[&str] = &["AddFolder", "Folders", TITLE, "ViewOptions", TRACK, "NewNote", FLEX, "Format", "Checklist", "Table", "Media", "Markup", FLEX, "Share", "Actions", SEARCH];

pub fn def(id: &str) -> Option<&'static Def> {
    ITEMS.iter().find(|d| d.id == id)
}

pub fn is_space(id: &str) -> bool {
    id == SPACE || id == FLEX || id == GAP_ID || tbcustom::gap_w(id).is_some()
}

/// Items that need an open note (gallery view hides them).
fn needs_note(id: &str) -> bool {
    matches!(id, "Format" | "Checklist" | "Table" | "Link" | "Media" | "Markup" | "Actions")
}

/// The toolbar's items from the settings (the default set when none are saved). The title and
/// the tracking separator are always there.
pub fn items(app: &App) -> Vec<String> {
    let s = app.settings.toolbar_items.trim();
    if s.is_empty() {
        return DEFAULT.iter().map(|s| s.to_string()).collect();
    }
    let mut out: Vec<String> = Vec::new();
    for id in s.split(',').map(str::trim).filter(|id| def(id).is_some() || *id == TITLE || *id == TRACK) {
        if is_space(id) || !out.iter().any(|o| o == id) {
            out.push(id.to_string());
        }
    }
    for fixed in [TRACK, TITLE] {
        if !out.iter().any(|o| o == fixed) {
            out.insert(0, fixed.to_string());
        }
    }
    out
}

pub fn set_items(app: &mut App, list: &[String]) {
    let is_default = list.len() == DEFAULT.len() && list.iter().zip(DEFAULT).all(|(a, b)| a == b);
    app.settings.toolbar_items = if is_default { String::new() } else { list.join(",") };
    app.settings.save();
}

pub struct TbState {
    pub customizing: bool,
    /// Customize Toolbar: dragging, the gaps, the sheet (the suite's, kn_ui::tbcustom).
    pub custom: tbcustom::Custom,
    /// the search field has the keyboard
    pub search_focus: bool,
}

impl Default for TbState {
    fn default() -> Self {
        TbState { customizing: false, custom: tbcustom::Custom::default(), search_focus: false }
    }
}

/// Where the columns are this frame (the toolbar strip over each).
pub struct Columns {
    pub side: Rect,
    pub list: Rect,
    pub editor: Rect,
    pub gallery: bool,
}

pub fn enabled(app: &App, id: &str) -> bool {
    let note = app.selected_note().is_some_and(|n| !n.deleted) && !(app.gallery && !app.gallery_open);
    match id {
        // (Mac captures: Aa is dimmed unless the editor has the caret; Checklist, Table, the
        // paperclip and Markup stay black whenever a note is open)
        "Format" => note && (app.focus == crate::app::Focus::Editor || app.editor_state.focused),
        "Share" => app.selected_note().is_some(),
        "Checklist" | "Table" | "Link" | "Media" | "Markup" | "Actions" => note,
        _ => match def(id).and_then(|d| d.command) {
            Some(c) => crate::menus::enabled(app, c),
            None => true,
        },
    }
}

fn has_popup(id: &str) -> bool {
    matches!(id, "Format" | "Media" | "Share" | "Actions" | "ViewOptions")
}

fn run(app: &mut App, ctx: &egui::Context, id: &str) {
    match id {
        "Folders" => app.show_sidebar = !app.show_sidebar,
        _ => {
            if let Some(c) = def(id).and_then(|d| d.command) {
                crate::menus::run(app, ctx, c);
            }
        }
    }
}

/// What one entry takes.
fn width(id: &str, search_w: f32, customizing: bool) -> f32 {
    if let Some(w) = tbcustom::gap_w(id) {
        return w;
    }
    match id {
        // (while customizing, spaces wide enough to see and grab)
        SPACE if customizing => tbcustom::SPACE_W,
        FLEX if customizing => tbcustom::FLEX_MIN_W,
        SPACE => 24.0,
        FLEX | TRACK | TITLE | GAP_ID => 0.0,
        SEARCH => search_w,
        _ => ITEM_W,
    }
}

/// The toolbar strip over the columns.
pub fn show(app: &mut App, ui: &mut egui::Ui, cols: &Columns) {
    let ctx = ui.ctx().clone();
    // (while an item is dragged: lifted out, and a gap opening where it would land)
    let (list, index) = app.tb.custom.view_ids(&items(app));
    let title_at = list.iter().position(|x| x == TITLE).unwrap_or(0);
    let track_at = list.iter().position(|x| x == TRACK).unwrap_or(list.len());
    let customizing = app.tb.customizing;
    // how far the sidebar is open (it slides): 0 closed .. 1 open
    let open = (cols.side.width() / app.sidebar_w.max(1.0)).clamp(0.0, 1.0);
    // (indices into `list`)
    let before: Vec<usize> = (0..title_at.min(track_at)).collect();
    let mid: Vec<usize> = (title_at + 1..track_at).collect();
    let after: Vec<usize> = (track_at + 1..list.len()).collect();
    let bar = Rect::from_min_max(cols.side.min, cols.editor.max);
    app.tb.custom.begin(bar);
    if let Some(id) = app.tb.custom.dragged_id().map(str::to_string) {
        let w = match id.as_str() {
            SPACE => tbcustom::SPACE_W,
            FLEX => tbcustom::FLEX_MIN_W,
            SEARCH => 200.0,
            _ => SOLO_W + 2.0 * CAP_PAD + GAP,
        };
        app.tb.custom.set_gap_w(w);
    }
    // over the list and editor the toolbar sits on the page's own colour (Apple's: no band; the
    // sidebar keeps its grey under its part); over the note list it's the list's own material,
    // which the list paints (the rows scroll up under it, blurred)
    let from = if cols.gallery || cols.list.width() < 1.0 { cols.list.min.x } else { cols.editor.min.x };
    let band = Rect::from_min_max(pos2(from, bar.min.y), bar.max);
    ui.painter().rect_filled(band, app.corners_for(band), look::content_bg());
    // (at rest nothing is under it: the band stays the page's white, as on the Mac)
    if app.editor_top_inset > 0.0 && !cols.gallery && app.editor_scroll_y > 0.0 {
        editor_material(ui, Rect::from_min_max(pos2(cols.editor.min.x, bar.min.y), bar.max));
    }
    let mut rects: Vec<(usize, Rect)> = Vec::new();
    let mut clicked: Option<String> = None;
    let mut drag_start: Option<usize> = None;
    // The sidebar's buttons move with it, every frame, never jumping (Apple's): the sidebar
    // toggle glides from inside the sidebar's right edge to the band's far left as it closes;
    // Add Folder (and anything else placed before the title) rides with the sidebar's edge and
    // slides out under it, clipped there.
    let toggle = before.iter().copied().find(|&i| list[i] == "Folders");
    let riders: Vec<usize> = before.iter().copied().filter(|&i| Some(i) != toggle).collect();
    let solo = SOLO_W + 2.0 * CAP_PAD;
    let toggle_w = if toggle.is_some() { solo } else { 0.0 };
    if !riders.is_empty() {
        let mut r: Vec<usize> = vec![usize::MAX];
        for (k, &i) in riders.iter().enumerate() {
            if k > 0 {
                r.push(usize::MAX - 1);
            }
            r.push(i);
        }
        let need = riders.len() as f32 * solo + riders.len().saturating_sub(1) as f32 * GAP;
        let right = cols.side.max.x - 8.0 - if toggle.is_some() { toggle_w + GAP } else { 0.0 };
        let mut clipped = ui.new_child(egui::UiBuilder::new().max_rect(bar).id_salt("tb-riders"));
        clipped.set_clip_rect(cols.side.intersect(ui.clip_rect()));
        lay_row(app, &mut clipped, &list, &r, Rect::from_min_max(pos2(right - need, bar.min.y), pos2(right, bar.max.y)), &mut rects, &mut clicked, &mut drag_start);
    }
    // the toggle: open, right-aligned in the sidebar; closed, 8 pt from the band's left
    // (between the two resting places, straight and one way: the open one is where it sits with
    // the sidebar all the way open)
    let toggle_open_x = cols.side.min.x + app.sidebar_w - 8.0 - toggle_w;
    let toggle_closed_x = cols.side.min.x + 8.0;
    let toggle_x = toggle_closed_x + (toggle_open_x - toggle_closed_x) * open;
    if let Some(i) = toggle {
        lay_row(app, ui, &list, &[i], Rect::from_min_max(pos2(toggle_x, bar.min.y), pos2(toggle_x + toggle_w, bar.max.y)), &mut rects, &mut clicked, &mut drag_start);
    }
    // the title glides with it: 19 pt into the list when the sidebar is open, after the toggle
    // when it's closed
    let title_open = cols.side.min.x + app.sidebar_w + if cols.gallery { 11.0 } else { 19.0 };
    let title_closed = toggle_closed_x + toggle_w + 6.0;
    let title_x = title_closed + (title_open - title_closed) * open;
    if std::env::var_os("NT_TB_TRACE").is_some() {
        let pos = |id: &str| rects.iter().find(|(i, _)| list.get(*i).is_some_and(|l| l == id)).map(|(_, r)| *r);
        let af = pos("AddFolder");
        let shown = af.map(|r| (r.intersect(cols.side).width().max(0.0) / r.width()).clamp(0.0, 1.0)).unwrap_or(0.0);
        eprintln!("tb open={open:.3} addfolder_x={:.1} addfolder_shown={shown:.2} toggle_x={toggle_x:.1} title_x={title_x:.1}", af.map(|r| r.min.x).unwrap_or(f32::NAN));
    }
    let title_right;
    if cols.gallery {
        // one strip over the list's and editor's place: the title, then the items that work
        // without a note, right-aligned
        let mut row: Vec<usize> = vec![usize::MAX];
        row.extend(mid.iter().copied());
        // (spaces between what's left become plain gaps, one between any two capsules)
        for &i in after.iter().filter(|&&i| !needs_note(&list[i])) {
            if is_space(&list[i]) {
                if row.last().is_some_and(|&l| l != usize::MAX - 1 && l != usize::MAX) {
                    row.push(usize::MAX - 1);
                }
            } else {
                row.push(i);
            }
        }
        title_right = cols.editor.max.x - 200.0;
        lay_row(app, ui, &list, &row, Rect::from_min_max(pos2(title_x + 180.0, bar.min.y), pos2(cols.editor.max.x - 8.0, bar.max.y)), &mut rects, &mut clicked, &mut drag_start);
    } else {
        let mut r: Vec<usize> = vec![usize::MAX];
        r.extend(mid.iter().copied());
        // (the title runs up to the "…" button's real width, a gap short of it)
        let mid_w = if mid.is_empty() { 0.0 } else if mid.len() == 1 { SOLO_W + 2.0 * CAP_PAD } else { mid.len() as f32 * ITEM_W + 2.0 * CAP_PAD };
        title_right = cols.list.max.x - 8.0 - mid_w - GAP;
        lay_row(app, ui, &list, &r, Rect::from_min_max(pos2(title_x + 60.0, bar.min.y), pos2(cols.list.max.x - 8.0, bar.max.y)), &mut rects, &mut clicked, &mut drag_start);
        lay_row(app, ui, &list, &after, Rect::from_min_max(pos2(cols.editor.min.x + 8.0, bar.min.y), pos2(cols.editor.max.x - 8.0, bar.max.y)), &mut rects, &mut clicked, &mut drag_start);
        if customizing {
            // the tracking separator: a double line at the columns' edge
            let x = cols.editor.min.x;
            for dx in [-1.5, 1.5] {
                ui.painter().vline(x + dx, bar.min.y + 8.0..=bar.max.y - 8.0, Stroke::new(1.0, kn_ui::usertheme::color("separator", kn_ui::theme::gray(0x70))));
            }
        }
    }
    // the title: the folder's name (bold 13) over its count (11, grey)
    let title = app.place_title();
    let count = if !app.search.trim().is_empty() { app.ordered().len() } else { app.count(&app.place) };
    let count_text = match count {
        0 => "No notes".to_string(),
        1 => "1 note".to_string(),
        n => format!("{n} notes"),
    };
    let tr = Rect::from_min_max(pos2(title_x, bar.min.y), pos2(title_right.max(title_x + 40.0), bar.max.y));
    let p = ui.painter().with_clip_rect(tr);
    let dim = if customizing { 0.5 } else { 1.0 };
    // the whole name, shortened with "…" only when it doesn't fit
    let title = crate::list::elide(&p, &title, look::bold(13.0), tr.width());
    let count_text = crate::list::elide(&p, &count_text, look::regular(11.0), tr.width());
    p.text(pos2(tr.min.x, bar.min.y + 19.0), Align2::LEFT_CENTER, title, look::bold(13.0), look::header_text().gamma_multiply(dim));
    if app.show_counts {
        p.text(pos2(tr.min.x, bar.min.y + 34.0), Align2::LEFT_CENTER, count_text, look::regular(11.0), look::text_dim().gamma_multiply(dim));
    }
    // (each entry's place, by its index in the saved set)
    for (i, r) in &rects {
        if let Some(Some(k)) = index.get(*i) {
            app.tb.custom.place(*k, *r);
        }
    }
    if let Some(i) = drag_start {
        if let (Some(Some(k)), Some((_, r))) = (index.get(i), rects.iter().find(|(j, _)| *j == i)) {
            app.tb.custom.lift(*k, &list[i], *r);
        }
    }
    if let Some(id) = clicked {
        run(app, &ctx, &id);
    }
}

/// The toolbar strip's empty parts: right-click for Customize Toolbar… (ctx-toolbar.txt). Called
/// before the columns so their own clicks win.
pub fn strip_menu(app: &mut App, ui: &mut egui::Ui, bar: Rect) {
    let strip = ui.interact(bar, ui.id().with("toolbar-strip"), Sense::click());
    crate::menus::context_menu(&strip, egui::Id::new("tb-context-strip"), |ui| toolbar_menu(app, ui));
}

/// Lay out `idx` (into `list`; usize::MAX = a flexible space, which pushes what follows to the
/// right) in `area`; returns the right edge used.
#[allow(clippy::too_many_arguments)]
fn lay_row(app: &mut App, ui: &mut egui::Ui, list: &[String], idx: &[usize], area: Rect, rects: &mut Vec<(usize, Rect)>, clicked: &mut Option<String>, drag_start: &mut Option<usize>) -> f32 {
    if idx.is_empty() {
        return area.min.x;
    }
    let cy = area.min.y + HEIGHT / 2.0;
    let customizing = app.tb.customizing;
    // (usize::MAX: a flexible space; usize::MAX - 1: a gap that only separates capsules)
    let id_of = |i: usize| if i == usize::MAX { FLEX } else if i == usize::MAX - 1 { GAP_ID } else { list[i].as_str() };
    let solo = |k: usize| -> bool {
        let id = id_of(idx[k]);
        let prev = k.checked_sub(1).map(|j| id_of(idx[j]));
        let next = idx.get(k + 1).map(|&j| id_of(j));
        prev.is_none_or(|p| is_space(p) || p == SEARCH) && next.is_none_or(|n| is_space(n) || n == SEARCH) && id != SEARCH
    };
    // capsules: runs of buttons between spaces (the search field is a capsule of its own)
    let mut caps = 0;
    let mut searches = 0;
    let mut in_cap = false;
    for &i in idx {
        let id = id_of(i);
        if is_space(id) || id == SEARCH {
            in_cap = false;
            caps += (id == SEARCH) as usize;
            searches += (id == SEARCH) as usize;
        } else if !in_cap {
            caps += 1;
            in_cap = true;
        }
    }
    let base = |search_w: f32| -> f32 {
        let items: f32 = idx.iter().enumerate().map(|(k, &i)| if solo(k) { SOLO_W } else { width(id_of(i), search_w, customizing) }).sum();
        // (the search field has no padding of its own)
        items + (caps - searches) as f32 * 2.0 * CAP_PAD + caps.saturating_sub(1) as f32 * GAP
    };
    // the search field takes what's left, up to 325 pt (Mac: 325 pt in a 1065 pt window)
    let search_w = (area.width() - base(0.0) - 80.0).clamp(120.0, 326.0);
    let mut widths: Vec<f32> = idx.iter().enumerate().map(|(k, &i)| if solo(k) { SOLO_W } else { width(id_of(i), search_w, customizing) }).collect();
    let flexes = idx.iter().filter(|&&i| id_of(i) == FLEX).count();
    let spare = (area.width() - base(search_w)).max(0.0);
    for (k, &i) in idx.iter().enumerate() {
        if id_of(i) == FLEX && flexes > 0 {
            widths[k] += spare / flexes as f32;
        }
    }
    let mut x = area.min.x;
    let mut cap_start: Option<f32> = None;
    let mut caps_r: Vec<Rect> = Vec::new();
    let painter_idx = ui.painter().add(egui::Shape::Noop);
    let close = |x: &mut f32, cap_start: &mut Option<f32>, caps_r: &mut Vec<Rect>| {
        if let Some(x0) = cap_start.take() {
            *x += CAP_PAD;
            caps_r.push(Rect::from_min_max(pos2(x0, cy - CAP_H / 2.0), pos2(*x, cy + CAP_H / 2.0)));
            *x += GAP;
        }
    };
    let ctrl = ui.input(|i| i.modifiers.command);
    for (k, &i) in idx.iter().enumerate() {
        let id = id_of(i).to_string();
        if is_space(&id) {
            close(&mut x, &mut cap_start, &mut caps_r);
            let r = Rect::from_min_size(pos2(x - GAP, area.min.y), vec2(widths[k] + GAP, HEIGHT));
            // (a gap opened while dragging has nothing to draw)
            if i < usize::MAX - 1 && tbcustom::gap_w(&id).is_none() {
                rects.push((i, r));
                if customizing {
                    // spaces as outlines while customizing, dragged like any item
                    let look = if id == FLEX { Look::Flex } else { Look::Space };
                    let resp = ui.interact(r, ui.scope_id().with(("tb-space", i)), Sense::drag());
                    tbcustom::paint_space(ui.painter(), Rect::from_center_size(r.center(), vec2(r.width() - 4.0, 30.0)), look, if resp.hovered() { 1.0 } else { 0.8 });
                    if resp.drag_started() {
                        *drag_start = Some(i);
                    }
                }
            }
            x += widths[k];
            continue;
        }
        if id == SEARCH {
            close(&mut x, &mut cap_start, &mut caps_r);
            let r = Rect::from_min_size(pos2(x, cy - CAP_H / 2.0), vec2(widths[k], CAP_H));
            rects.push((i, r));
            if search_field(app, ui, r, i) {
                *drag_start = Some(i);
            }
            x += widths[k] + GAP;
            continue;
        }
        if cap_start.is_none() {
            cap_start = Some(x);
            x += CAP_PAD;
        }
        let w = widths[k];
        let r = Rect::from_min_size(pos2(x, cy - CAP_H / 2.0), vec2(w, CAP_H));
        rects.push((i, r));
        x += w;
        let next_space = idx.get(k + 1).is_none_or(|&j| is_space(id_of(j)) || id_of(j) == SEARCH);
        let Some(dd) = def(&id) else {
            if next_space {
                close(&mut x, &mut cap_start, &mut caps_r);
            }
            continue;
        };
        let on = enabled(app, &id) && !customizing;
        let sense = if customizing || ctrl { Sense::click_and_drag() } else if on { Sense::click() } else { Sense::hover() };
        let resp = ui.interact(r, ui.id().with(("tb", id.as_str())), sense);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, dd.label));
        let open = has_popup(&id) && egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&resp));
        // (Letters' cell: the hovered or pressed button a rounded grey under its glyph)
        let bg = if (resp.hovered() && on) || open { kn_ui::usertheme::color("control-hover-bg", kn_ui::theme::gray(0x48)) } else { Color32::TRANSPARENT };
        let icon_r = Rect::from_center_size(r.center(), vec2(w.max(CAP_H - 4.0), CAP_H - 4.0));
        if bg != Color32::TRANSPARENT {
            if w == SOLO_W {
                // a button on its own (Mac): the hover fills its whole circle, edge to edge, just
                // inside the rim
                kn_ui::capsule::solo_highlight(ui.painter(), r.center(), bg);
            } else {
                // in a group: a rounded cell inset under its glyph
                ui.painter().rect_filled(icon_r.shrink(2.0), icon_r.height() / 2.0, bg);
            }
        }
        let col = kn_ui::usertheme::color("icon-color", if on || customizing { kn_ui::theme::gray(0xee) } else { kn_ui::theme::gray(0x70) });
        let sz = 22.0_f32.min(icon_r.height() - 8.0);
        draw(ui.painter(), Rect::from_center_size(r.center(), vec2(sz, sz)), dd.glyph, col);
        if resp.drag_started() {
            *drag_start = Some(i);
        } else if !customizing {
            if has_popup(&id) {
                popup(app, &id, &resp);
            } else if resp.clicked() {
                *clicked = Some(id.clone());
            }
            crate::menus::context_menu(&resp, resp.id.with("tb-context"), |ui| toolbar_menu(app, ui));
            resp.on_hover_text(dd.tip);
        }
        if next_space {
            close(&mut x, &mut cap_start, &mut caps_r);
        }
    }
    close(&mut x, &mut cap_start, &mut caps_r);
    paint_capsules(ui, painter_idx, &caps_r);
    x - GAP
}

/// The capsules behind the buttons: Letters' chrome::paint_capsules (liquid glass when on, the
/// classic strip, Numbers' dark capsules, the light glass).
fn paint_capsules(ui: &egui::Ui, idx: egui::layers::ShapeIdx, caps: &[Rect]) {
    // (under Liquid Glass a press grows its capsule and lights it: kn_ui::press)
    kn_ui::press::paint_capsules(ui, idx, caps, &|c| kn_ui::capsule::dark_rimmed(c, look::capsule_fill()));
}

/// (kn_ui::capsule, shared with the suite's apps: glass, classic, Notes' dark rimmed and light
/// solid capsules)
fn capsule_shapes(ui: &egui::Ui, caps: &[Rect]) -> Vec<egui::Shape> {
    kn_ui::capsule::shapes(ui.ctx(), caps, &|c| kn_ui::capsule::dark_rimmed(c, look::capsule_fill()))
}

/// The search field: magnifier with ⌄ (search options), "Search" grey, the text typed. Returns
/// true when it began being dragged (customizing).
fn search_field(app: &mut App, ui: &mut egui::Ui, r: Rect, i: usize) -> bool {
    let customizing = app.tb.customizing;
    let p = ui.painter().clone();
    // (the same capsule as the buttons')
    p.extend(capsule_shapes(ui, &[r]));
    let dim = kn_ui::theme::TEXT_DIM();
    draw(&p, Rect::from_center_size(pos2(r.min.x + 21.0, r.center().y), vec2(20.0, 20.0)), Glyph::Search, dim);
    draw(&p, Rect::from_center_size(pos2(r.min.x + 34.0, r.center().y + 1.0), vec2(10.0, 10.0)), Glyph::ChevronDown, dim);
    let field = Rect::from_min_max(pos2(r.min.x + 44.0, r.min.y + 4.0), pos2(r.max.x - 26.0, r.max.y - 4.0));
    if customizing {
        p.text(pos2(field.min.x, r.center().y), Align2::LEFT_CENTER, "Search", look::semibold(14.0), dim);
        return ui.interact(r, ui.id().with(("tb-search", i)), Sense::drag()).drag_started();
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(field).layout(egui::Layout::left_to_right(egui::Align::Center)));
    let te = egui::TextEdit::singleline(&mut app.search)
        .id(egui::Id::new("note-search"))
        .frame(egui::Frame::NONE)
        .hint_text(egui::RichText::new("Search").color(dim).font(look::semibold(14.0)))
        .font(look::regular(15.0))
        .text_color(look::text())
        .desired_width(field.width())
        .vertical_align(egui::Align::Center);
    let resp = child.add(te);
    app.tb.search_focus = resp.has_focus();
    if resp.changed() {
        app.note = None;
        app.select_first();
    }
    if resp.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
        app.search.clear();
        resp.surrender_focus();
        app.select_first();
    }
    if !app.search.is_empty() {
        // the clear button
        let c = pos2(r.max.x - 15.0, r.center().y);
        let x = ui.interact(Rect::from_center_size(c, vec2(16.0, 16.0)), ui.id().with("search-clear"), Sense::click());
        p.circle_filled(c, 7.5, dim);
        let k = Stroke::new(1.4, look::content_bg());
        p.line_segment([c + vec2(-3.0, -3.0), c + vec2(3.0, 3.0)], k);
        p.line_segment([c + vec2(-3.0, 3.0), c + vec2(3.0, -3.0)], k);
        if x.clicked() {
            app.search.clear();
            app.select_first();
        }
    }
    // Edit > Find > Note List Search… puts the keyboard here
    if ui.ctx().data_mut(|d| d.remove_temp::<bool>(egui::Id::new("focus-search")).unwrap_or(false)) {
        resp.request_focus();
    }
    false
}

/// Items with a popover or menu of their own.
fn popup(app: &mut App, id: &str, resp: &egui::Response) {
    let close = if id == "Format" { egui::PopupCloseBehavior::CloseOnClickOutside } else { egui::PopupCloseBehavior::CloseOnClick };
    egui::Popup::menu(resp).close_behavior(close).show(|ui| popover_body(app, id, ui));
}

/// What an item's popover or menu holds.
pub fn popover_body(app: &mut App, id: &str, ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    match id {
        // (the editor draws the Aa popover's contents: editor::popover)
        "Format" => crate::editor::format_popover(app, ui),
        "Media" => {
            // (Notes' paperclip: the photo library or a file; its iPhone items need a phone)
            for label in ["Photos…", "Choose File…"] {
                if ui.button(label).clicked() {
                    crate::menus::run(app, &ctx, "Attach File…");
                    ui.close();
                }
            }
        }
        "Share" => {
            for (label, cmd) in [("Export as PDF…", "Export To > PDF"), ("Export as Markdown…", "Export To > Markdown"), ("Export…", "Export…")] {
                if ui.add_enabled(crate::menus::enabled(app, cmd), egui::Button::new(label)).clicked() {
                    crate::menus::run(app, &ctx, cmd);
                    ui.close();
                }
            }
            ui.separator();
            ui.add_enabled(false, egui::Button::new("Collaborate (not available on Linux)"));
        }
        "Actions" => {
            let items = crate::menus::more_menu(app);
            if let Some(a) = crate::menus::show_items(ui, &items) {
                crate::menus::menu_action(app, &ctx, &a);
            }
        }
        "ViewOptions" => {
            let items = crate::menus::view_options_menu(app);
            if let Some(a) = crate::menus::show_items(ui, &items) {
                crate::menus::menu_action(app, &ctx, &a);
            }
        }
        _ => {}
    }
}

/// Notes' palette for the suite's Customize Toolbar (kn_ui::tbcustom), and the tracking
/// separator the default set shows (it stays).
fn entries() -> Vec<Entry> {
    let mut out: Vec<Entry> = ITEMS
        .iter()
        .map(|d| {
            let look = match d.id {
                SPACE => Look::Space,
                FLEX => Look::Flex,
                SEARCH => Look::Wide(108.0),
                _ => Look::Circle,
            };
            Entry::new(d.id, d.label, d.tip, look)
        })
        .collect();
    out.push(Entry::new(TRACK, "Separator", "", Look::Separator).fixed().hidden());
    out
}

/// Runs `f` with Notes' Spec (the folder's name in the default set).
fn with_spec<R>(app: &App, f: impl FnOnce(&Spec) -> R) -> R {
    let glyph = |p: &egui::Painter, id: &str, _slot: usize, r: Rect, col: Color32| {
        if id == SEARCH {
            draw(p, Rect::from_center_size(pos2(r.min.x + 16.0, r.center().y), vec2(15.0, 15.0)), Glyph::Search, col);
            p.text(pos2(r.min.x + 30.0, r.center().y), Align2::LEFT_CENTER, "Search", look::regular(13.0), col);
        } else if let Some(d) = def(id) {
            draw(p, r, d.glyph, col);
        }
    };
    let spec = Spec {
        items: entries(),
        defaults: DEFAULT.iter().map(|s| s.to_string()).collect(),
        title: Some(app.place_title()),
        title_after: 2,
        accent: look::accent(),
        on_accent: look::on_accent(),
        glyph: &glyph,
        extra: Vec::new(),
    };
    f(&spec)
}

/// While something is dragged: its image under the pointer, the toolbar opening a gap where it
/// would land, and what happens when it is let go (never the title or separator); the puff of a
/// removed item (kn_ui::tbcustom).
pub fn drag_overlay(app: &mut App, ctx: &egui::Context) {
    let list = items(app);
    let mut custom = std::mem::take(&mut app.tb.custom);
    let new = with_spec(app, |spec| custom.overlay(ctx, spec, &list));
    app.tb.custom = custom;
    if let Some(new) = new {
        set_items(app, &new);
    }
}

/// View > Customize Toolbar…: the suite's sheet from the toolbar (toolbar-customize-sheet.png):
/// the palette, the default set as one strip, Done (Notes has no Icon/Text choice).
pub fn sheet(app: &mut App, ctx: &egui::Context) {
    let list = items(app);
    let mut open = app.tb.customizing;
    let mut custom = std::mem::take(&mut app.tb.custom);
    with_spec(app, |spec| custom.sheet(ctx, spec, &list, &mut open, None));
    app.tb.custom = custom;
    app.tb.customizing = open;
}

/// The toolbar's right-click menu (ctx-toolbar.txt): Customize Toolbar….
fn toolbar_menu(app: &mut App, ui: &mut egui::Ui) {
    if ui.button("Customize Toolbar…").clicked() {
        app.tb.customizing = true;
        ui.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_unique_and_default_known() {
        let mut ids: Vec<&str> = ITEMS.iter().map(|d| d.id).collect();
        let n = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), n);
        assert!(DEFAULT.iter().all(|id| def(id).is_some() || *id == TITLE || *id == TRACK));
    }
}

/// The band over the note (Mac, no3-scroll-edges): translucent and heavily blurred, so what
/// scrolls under it shows only as a soft tint of its colours (about 6 % at most), never as
/// readable glyphs. Drawn as the list's material is: each line's box under it (editor::under) as a
/// wide Gaussian blob of its colour, dithered, on the opaque page colour.
fn editor_material(ui: &egui::Ui, band: Rect) {
    const SIGMA: f32 = 12.0;
    let band = band.intersect(kn_ui::winframe::inner_rect(ui.ctx()));
    // (lines just below the band bleed up into it, as through a blur)
    let near = Rect::from_min_max(band.min, pos2(band.max.x, band.max.y + 2.0 * SIGMA));
    let boxes = crate::editor::under(near);
    if boxes.is_empty() {
        return;
    }
    let p = ui.painter().with_clip_rect(band);
    for (r, col) in boxes {
        let tint = col.gamma_multiply(0.08);
        p.add(egui::Shape::mesh(crate::list::gaussian_rect(r, SIGMA, tint, band)));
    }
    crate::list::dither(ui.ctx(), &p, band);
}
