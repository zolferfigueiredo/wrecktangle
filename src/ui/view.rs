//! The Settings pages as plain data. `layout` positions everything for one
//! page, measuring text through a `Shaper`; `paint` turns that layout and the
//! current hover, press and focus state into drawing operations. Sizes and
//! colors follow the Slint design this window was first built with.

use super::palette::{Palette, Rgba};
use super::{IconGeometry, IconGlyph, IconShape, Rect, Scroll, Snap, layout_icon};
use crate::lang;
use crate::theme::Theme;
use crate::update::{CheckInterval, ReleaseNote};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Shortcuts,
    General,
    About,
}

pub const PAGES: [Page; 3] = [Page::Shortcuts, Page::General, Page::About];

impl Page {
    fn title_key(self) -> &'static str {
        match self {
            Page::Shortcuts => "tab.shortcuts",
            Page::General => "tab.general",
            Page::About => "tab.about",
        }
    }
}

/// One shortcut row, in display form.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub label: String,
    pub keys: Vec<String>,
    pub note: String,
    pub warn: bool,
    pub recording: bool,
    pub hint: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SizeOption {
    pub label: String,
    pub checked: bool,
    pub locked: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Model {
    pub page: Page,
    pub rows: Vec<Row>,
    pub sizes: Vec<SizeOption>,
    pub language: usize,
    pub theme: Theme,
    pub wrecktangle_colors: bool,
    pub startup: bool,
    /// How often updates are looked for; None is never.
    pub auto_check: Option<CheckInterval>,
    pub auto_install: bool,
    pub check_betas: bool,
    pub usage_data: bool,
    pub block_windows_snap: bool,
    /// Leaves out "Install updates automatically", which only an installed
    /// Windows copy can do.
    pub hide_auto_install: bool,
    /// Leaves out the Windows shortcuts section (the Win+Arrow block).
    pub hide_block_snap: bool,
    /// Screens connected, active or not; Display mode needs two.
    pub displays: usize,
    pub update_detail: String,
    pub update_available: bool,
    /// The update installs itself; otherwise its button opens the download.
    pub update_installable: bool,
    pub update_busy: bool,
    pub about_version: String,
    /// Set in the update window, which shows this in place of the pages.
    pub update_screen: Option<UpdateScreen>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateStep {
    /// Asks before the update.
    Ask,
    Installing,
    /// Says what an update that is already installed brought.
    Done,
}

/// What the update window shows, laid out as in WeeJ and the macOS apps.
#[derive(Debug, Clone, PartialEq)]
pub struct UpdateScreen {
    pub step: UpdateStep,
    pub heading: String,
    pub text: String,
    /// What's new in each version, newest first.
    pub notes: Vec<ReleaseNote>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    Website,
    Author,
    Rectangle,
    Coffee,
}

impl Link {
    pub fn url(self) -> &'static str {
        match self {
            Link::Website => "https://wrecktangle.zolfer.com",
            Link::Author => "https://zolfer.com",
            Link::Rectangle => "https://github.com/rxhanson/Rectangle",
            Link::Coffee => "https://buymeacoffee.com/zolfer",
        }
    }
}

/// Everything that can be hovered, pressed, focused or activated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Tab(Page),
    Pill(usize),
    Clear(usize),
    RestoreDefaults,
    Language,
    Theme,
    Colors,
    Size(usize),
    Startup,
    AutoUpdate,
    AutoInstall,
    CheckBetas,
    UsageData,
    BlockSnap,
    CheckNow,
    Update,
    /// Later and OK in the update window.
    Close,
    Link(Link),
}

impl Target {
    /// Tabs and links show the hand cursor, like the Slint version did.
    pub fn uses_hand_cursor(self) -> bool {
        matches!(self, Target::Tab(_) | Target::Link(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    SemiBold,
    Bold,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextStyle {
    pub size: f32,
    pub weight: Weight,
}

const fn style(size: f32, weight: Weight) -> TextStyle {
    TextStyle { size, weight }
}

/// The default text size of the Fluent widgets (buttons, switches, check
/// boxes, the combo box), from the Windows message font.
const BODY: TextStyle = style(12.0, Weight::Regular);
const SMALL: TextStyle = style(11.0, Weight::Regular);
const KEY: TextStyle = style(11.0, Weight::SemiBold);
const LABEL: TextStyle = style(13.0, Weight::Regular);
const SECTION: TextStyle = style(13.0, Weight::SemiBold);
const SETTING: TextStyle = style(14.0, Weight::Regular);
const TAB: TextStyle = style(14.0, Weight::Regular);
const TAB_SELECTED: TextStyle = style(14.0, Weight::Bold);
const APP_NAME: TextStyle = style(24.0, Weight::Bold);
const HEADING: TextStyle = style(16.0, Weight::SemiBold);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wrap {
    /// One line at its natural width.
    Line,
    /// One line, cut with an ellipsis past the given width.
    Ellipsis,
    /// Wrapped at the given width, left aligned.
    Words,
    /// Wrapped at the given width, each line centered in it.
    WordsCentered,
}

/// Measures text. `shape` returns the shaped text and its width and height
/// in DIPs; for `WordsCentered` the width is the full given width.
pub trait Shaper {
    type Text: Clone;
    fn shape(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: f32,
        wrap: Wrap,
    ) -> (Self::Text, f32, f32);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Foreground,
    Secondary,
    Tertiary,
    Accent,
    Warning,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Item<T> {
    Text {
        text: T,
        x: f32,
        y: f32,
        ink: Ink,
    },
    Card(Rect),
    Divider(Rect),
    Icon {
        x: f32,
        y: f32,
        geometry: Box<IconGeometry>,
    },
    Tab {
        page: Page,
        rect: Rect,
        label: T,
        label_rect: Rect,
        selected: bool,
    },
    Pill {
        index: usize,
        rect: Rect,
        recording: bool,
    },
    Chip(Rect),
    Clear {
        index: usize,
        rect: Rect,
    },
    Button {
        target: Target,
        rect: Rect,
        label: T,
        label_x: f32,
        label_y: f32,
        primary: bool,
        enabled: bool,
    },
    Switch {
        target: Target,
        rail: Rect,
        on: bool,
    },
    Check {
        index: usize,
        rect: Rect,
        mark: Rect,
        checked: bool,
        enabled: bool,
        label: T,
        label_x: f32,
        label_y: f32,
    },
    Combo {
        target: Target,
        rect: Rect,
        label: T,
        label_x: f32,
        label_y: f32,
    },
    Link {
        link: Link,
        rect: Rect,
        text: T,
    },
    Logo(Rect),
    /// A bar for work that takes an unknown time.
    Progress(Rect),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Hit {
    pub target: Target,
    pub rect: Rect,
    pub enabled: bool,
}

/// One laid out page. Header coordinates are window coordinates; content
/// coordinates start at the top of `viewport` and scroll.
#[derive(Debug, Clone)]
pub struct Layout<T> {
    pub header: Vec<Item<T>>,
    pub content: Vec<Item<T>>,
    pub viewport: Rect,
    pub content_height: f32,
    pub header_hits: Vec<Hit>,
    pub content_hits: Vec<Hit>,
    /// The window height that shows everything as it is meant to be.
    pub natural_height: f32,
}

impl<T> Layout<T> {
    /// The enabled target under a window point, given the snapped scroll
    /// offset the content was painted with.
    pub fn hit(&self, x: f32, y: f32, offset: f32) -> Option<Target> {
        if let Some(hit) = self.header_hits.iter().find(|h| h.rect.contains(x, y)) {
            return hit.enabled.then_some(hit.target);
        }
        if !self.viewport.contains(x, y) {
            return None;
        }
        let cy = y - self.viewport.y + offset;
        self.content_hits
            .iter()
            .find(|h| h.rect.contains(x, cy))
            .filter(|h| h.enabled)
            .map(|h| h.target)
    }

    /// Every target in visual order, with whether it can take focus.
    pub fn focus_order(&self) -> Vec<(Target, bool)> {
        self.header_hits
            .iter()
            .chain(&self.content_hits)
            .map(|h| (h.target, h.enabled))
            .collect()
    }

    pub fn has_target(&self, target: Target) -> bool {
        self.header_hits
            .iter()
            .chain(&self.content_hits)
            .any(|h| h.target == target && h.enabled)
    }

    /// A content target's rectangle in content coordinates; None for header
    /// targets and targets not on this page.
    pub fn content_rect(&self, target: Target) -> Option<Rect> {
        self.content_hits
            .iter()
            .find(|h| h.target == target)
            .map(|h| h.rect)
    }

    /// A target's rectangle in window coordinates for a scroll offset.
    pub fn window_rect(&self, target: Target, offset: f32) -> Option<Rect> {
        if let Some(hit) = self.header_hits.iter().find(|h| h.target == target) {
            return Some(hit.rect);
        }
        self.content_rect(target)
            .map(|r| r.offset(0.0, self.viewport.y - offset))
    }
}

const TAB_BAR_HEIGHT: f32 = 40.0;
const TAB_HEIGHT: f32 = 34.0;
const PAGE_PADDING: f32 = 24.0;

struct Builder<'a, S: Shaper> {
    shaper: &'a mut S,
    snap: Snap,
    items: Vec<Item<S::Text>>,
    hits: Vec<Hit>,
}

impl<S: Shaper> Builder<'_, S> {
    fn shape(
        &mut self,
        text: &str,
        style: TextStyle,
        max_width: f32,
        wrap: Wrap,
    ) -> Shaped<S::Text> {
        let (text, w, h) = self.shaper.shape(text, style, max_width.max(0.0), wrap);
        Shaped { text, w, h }
    }

    fn text(&mut self, shaped: &Shaped<S::Text>, x: f32, y: f32, ink: Ink) {
        self.items.push(Item::Text {
            text: shaped.text.clone(),
            x,
            y,
            ink,
        });
    }

    fn hit(&mut self, target: Target, rect: Rect, enabled: bool) {
        self.hits.push(Hit {
            target,
            rect,
            enabled,
        });
    }

    fn hairline(&self) -> f32 {
        self.snap.hairline()
    }

    /// A 13 px semibold group title; returns where the card below it starts.
    fn section_title(&mut self, key: &str, x: f32, y: f32, w: f32) -> f32 {
        let title = self.shape(&lang::t(key), SECTION, w, Wrap::Ellipsis);
        self.text(&title, x, y, Ink::Foreground);
        self.snap.round(y + title.h) + 6.0
    }

    /// Lays out a card's rows with `rows` (given the inner left, top and
    /// width, returning the bottom), then puts the card behind them.
    fn card(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        rows: impl FnOnce(&mut Self, f32, f32, f32) -> f32,
    ) -> f32 {
        let behind = self.items.len();
        let hair = self.hairline();
        let bottom = rows(self, x + hair, y + hair, w - 2.0 * hair);
        let card = Rect::new(x, y, w, bottom + hair - y);
        self.items.insert(behind, Item::Card(card));
        card.bottom()
    }

    fn divider(&mut self, x: f32, y: f32, w: f32) -> f32 {
        let hair = self.hairline();
        self.items.push(Item::Divider(Rect::new(x, y, w, hair)));
        y + hair
    }

    fn button(&mut self, key: &str) -> ButtonSize<S::Text> {
        let label = self.shape(&lang::t(key), BODY, f32::MAX, Wrap::Line);
        ButtonSize {
            w: (label.w + 24.0).max(32.0).ceil(),
            h: (label.h + 10.0).max(32.0),
            label,
        }
    }

    fn place_button(
        &mut self,
        size: &ButtonSize<S::Text>,
        target: Target,
        x: f32,
        y: f32,
        primary: bool,
        enabled: bool,
    ) {
        let rect = self.snap.rect(Rect::new(x, y, size.w, size.h));
        self.items.push(Item::Button {
            target,
            rect,
            label: size.label.text.clone(),
            label_x: rect.x + (rect.w - size.label.w) / 2.0,
            label_y: rect.y + (rect.h - size.label.h) / 2.0,
            primary,
            enabled,
        });
        self.hit(target, rect, enabled);
    }
}

struct Shaped<T> {
    text: T,
    w: f32,
    h: f32,
}

struct ButtonSize<T> {
    label: Shaped<T>,
    w: f32,
    h: f32,
}

/// Lays out the current page of `model` for a client area of `width` x
/// `height` DIPs.
pub fn layout<S: Shaper>(
    model: &Model,
    shaper: &mut S,
    width: f32,
    height: f32,
    snap: Snap,
) -> Layout<S::Text> {
    let mut b = Builder {
        shaper,
        snap,
        items: Vec::new(),
        hits: Vec::new(),
    };
    if let Some(screen) = &model.update_screen {
        return update_window(&mut b, model, screen, width, height);
    }
    tab_bar(&mut b, model, width);
    let header = std::mem::take(&mut b.items);
    let header_hits = std::mem::take(&mut b.hits);

    let top = TAB_BAR_HEIGHT + snap.hairline();
    let viewport = Rect::new(0.0, top, width, (height - top).max(0.0));
    let content_height = match model.page {
        Page::Shortcuts => shortcuts_page(&mut b, model, width),
        Page::General => general_page(&mut b, model, width),
        Page::About => about_page(&mut b, model, width, viewport.h),
    };
    Layout {
        header,
        content: b.items,
        viewport,
        content_height: snap.round(content_height),
        header_hits,
        content_hits: b.hits,
        natural_height: top + snap.round(content_height),
    }
}

fn tab_bar<S: Shaper>(b: &mut Builder<S>, model: &Model, width: f32) {
    let mut x = 12.0;
    let y = 6.0;
    for page in PAGES {
        let title = lang::t(page.title_key());
        let selected = model.page == page;
        let bold = b.shape(&title, TAB_SELECTED, f32::MAX, Wrap::Line);
        let regular = b.shape(&title, TAB, f32::MAX, Wrap::Line);
        let tab_w = bold.w.max(regular.w).ceil() + 28.0;
        let label = if selected { bold } else { regular };
        let rect = Rect::new(x, y, tab_w, TAB_HEIGHT);
        b.items.push(Item::Tab {
            page,
            rect,
            label_rect: Rect::new(
                x + (tab_w - label.w) / 2.0,
                y + (TAB_HEIGHT - label.h) / 2.0 - 1.0,
                label.w,
                label.h,
            ),
            label: label.text,
            selected,
        });
        b.hit(Target::Tab(page), rect, true);
        x += tab_w + 4.0;
    }
    b.divider(
        PAGE_PADDING,
        TAB_BAR_HEIGHT,
        (width - 2.0 * PAGE_PADDING).max(0.0),
    );
}

const fn area(fx: f32, fy: f32, fw: f32, fh: f32) -> IconGlyph {
    IconGlyph::Area { fx, fy, fw, fh }
}

/// Display mode's row, shown only with two screens or once it has a shortcut.
const DISPLAY_MODE_ROW: usize = 12;

/// The Shortcuts page groups, as (title key, [(row index, icon)]). The row
/// indices follow `Action::ALL`.
const GROUPS: [(&str, &[(usize, IconGlyph)]); 4] = [
    (
        "group.halves",
        &[
            (0, area(0.0, 0.0, 0.5, 1.0)),
            (1, area(0.5, 0.0, 0.5, 1.0)),
            (2, area(0.0, 0.0, 1.0, 0.5)),
            (3, area(0.0, 0.5, 1.0, 0.5)),
        ],
    ),
    (
        "group.corners",
        &[
            (4, area(0.0, 0.0, 0.5, 0.5)),
            (5, area(0.5, 0.0, 0.5, 0.5)),
            (6, area(0.0, 0.5, 0.5, 0.5)),
            (7, area(0.5, 0.5, 0.5, 0.5)),
        ],
    ),
    (
        "group.window",
        &[(8, area(0.0, 0.0, 1.0, 1.0)), (9, IconGlyph::Center)],
    ),
    (
        "group.displays",
        &[
            (10, IconGlyph::Next),
            (11, IconGlyph::Previous),
            (DISPLAY_MODE_ROW, IconGlyph::DisplayMode),
            (13, IconGlyph::RotateNext),
            (14, IconGlyph::Rotate(0)),
            (15, IconGlyph::Rotate(90)),
            (16, IconGlyph::Rotate(180)),
            (17, IconGlyph::Rotate(270)),
        ],
    ),
];

fn shortcuts_page<S: Shaper>(b: &mut Builder<S>, model: &Model, width: f32) -> f32 {
    let x = PAGE_PADDING;
    let w = (width - 2.0 * PAGE_PADDING).max(0.0);
    let mut y = 8.0;
    let intro = b.shape(&lang::t("shortcuts.intro"), BODY, w, Wrap::Words);
    b.text(&intro, x, y, Ink::Secondary);
    y = b.snap.round(y + intro.h);

    let empty = Row::default();
    let row = |index: usize| model.rows.get(index).unwrap_or(&empty);
    for (title, specs) in GROUPS {
        let visible: Vec<(usize, IconGlyph)> = specs
            .iter()
            .copied()
            .filter(|&(index, _)| {
                index != DISPLAY_MODE_ROW || model.displays >= 2 || !row(index).keys.is_empty()
            })
            .collect();
        y = b.section_title(title, x, y + 8.0, w);
        y = b.card(x, y, w, |b, x, mut y, w| {
            for (i, &(index, glyph)) in visible.iter().enumerate() {
                if i > 0 {
                    y = b.divider(x, y, w);
                }
                y += shortcut_row(b, index, glyph, row(index), x, y, w);
            }
            y
        });
    }

    y += 8.0;
    let restore = b.button("button.restore_defaults");
    b.place_button(&restore, Target::RestoreDefaults, x, y, false, true);
    y + restore.h + 8.0
}

/// One shortcut row; returns its height.
fn shortcut_row<S: Shaper>(
    b: &mut Builder<S>,
    index: usize,
    glyph: IconGlyph,
    row: &Row,
    x: f32,
    y: f32,
    w: f32,
) -> f32 {
    let snap = b.snap;
    let note = if row.recording { &row.hint } else { &row.note };
    let min_h = snap.even(if note.is_empty() { 36.0 } else { 40.0 });
    let geometry = layout_icon(glyph, snap.scale);
    let icon_w = geometry.w / snap.scale;
    let icon_h = geometry.h / snap.scale;

    let pill = measure_pill(b, row);
    let right = x + w - 8.0;
    let clear_x = right - 24.0;
    let pill_x = clear_x - 12.0 - pill.w;
    let icon_x = snap.round(x + snap.round(14.0));
    let text_x = icon_x + icon_w + 12.0;
    let text_w = (pill_x - 12.0 - text_x).max(0.0);

    let label = b.shape(&row.label, LABEL, text_w, Wrap::Ellipsis);
    let sub = (!note.is_empty()).then(|| b.shape(note, SMALL, text_w, Wrap::Ellipsis));
    let block_h = label.h + sub.as_ref().map_or(0.0, |s| s.h);
    let tallest = icon_h.max(block_h).max(pill.h).max(24.0);
    let h = min_h.max(snap.round(tallest + 6.0));

    b.items.push(Item::Icon {
        x: icon_x,
        y: snap.round(y + (h - icon_h) / 2.0),
        geometry: Box::new(geometry),
    });
    let label_y = y + (h - block_h) / 2.0;
    b.text(&label, text_x, label_y, Ink::Foreground);
    if let Some(sub) = &sub {
        let ink = if row.recording || row.warn {
            Ink::Warning
        } else {
            Ink::Accent
        };
        b.text(sub, text_x, label_y + label.h, ink);
    }

    let pill_rect = snap.rect(Rect::new(pill_x, y + (h - pill.h) / 2.0, pill.w, pill.h));
    b.items.push(Item::Pill {
        index,
        rect: pill_rect,
        recording: row.recording,
    });
    b.hit(Target::Pill(index), pill_rect, true);
    place_pill_content(b, pill, pill_rect);

    if !row.keys.is_empty() && !row.recording {
        let rect = snap.rect(Rect::new(clear_x, y + (h - 24.0) / 2.0, 24.0, 24.0));
        b.items.push(Item::Clear { index, rect });
        b.hit(Target::Clear(index), rect, true);
    }
    h
}

enum PillContent<T> {
    Prompt(Shaped<T>),
    Empty(Shaped<T>),
    Keys(Vec<(Shaped<T>, f32, f32)>),
}

struct PillSize<T> {
    content: PillContent<T>,
    w: f32,
    h: f32,
}

const PILL_PAD_X: f32 = 6.0;
const PILL_PAD_Y: f32 = 3.0;
const CHIP_GAP: f32 = 3.0;

fn measure_pill<S: Shaper>(b: &mut Builder<S>, row: &Row) -> PillSize<S::Text> {
    let (content, w, h) = if row.recording {
        let text = b.shape(&lang::t("recorder.prompt"), SMALL, f32::MAX, Wrap::Line);
        let (w, h) = (text.w, text.h);
        (PillContent::Prompt(text), w, h)
    } else if row.keys.is_empty() {
        let text = b.shape(
            &lang::t("recorder.click_to_set"),
            SMALL,
            f32::MAX,
            Wrap::Line,
        );
        let (w, h) = (text.w, text.h);
        (PillContent::Empty(text), w, h)
    } else {
        let chips: Vec<_> = row
            .keys
            .iter()
            .map(|key| {
                let text = b.shape(key, KEY, f32::MAX, Wrap::Line);
                let chip_w = (text.w + 12.0).max(22.0).ceil();
                let chip_h = text.h + 4.0;
                (text, chip_w, chip_h)
            })
            .collect();
        let w = chips.iter().map(|c| c.1).sum::<f32>() + CHIP_GAP * (chips.len() - 1) as f32;
        let h = chips.iter().map(|c| c.2).fold(0.0, f32::max);
        (PillContent::Keys(chips), w, h)
    };
    PillSize {
        content,
        w: (w + 2.0 * PILL_PAD_X).ceil(),
        h: h + 2.0 * PILL_PAD_Y,
    }
}

fn place_pill_content<S: Shaper>(b: &mut Builder<S>, pill: PillSize<S::Text>, rect: Rect) {
    let x = rect.x + PILL_PAD_X;
    let inner_h = rect.h - 2.0 * PILL_PAD_Y;
    let top = rect.y + PILL_PAD_Y;
    match pill.content {
        PillContent::Prompt(text) => b.text(&text, x, top + (inner_h - text.h) / 2.0, Ink::Accent),
        PillContent::Empty(text) => b.text(&text, x, top + (inner_h - text.h) / 2.0, Ink::Tertiary),
        PillContent::Keys(chips) => {
            let mut cx = x;
            for (text, w, h) in chips {
                let chip = b.snap.rect(Rect::new(cx, top + (inner_h - h) / 2.0, w, h));
                b.items.push(Item::Chip(chip));
                b.text(
                    &text,
                    chip.x + (chip.w - text.w) / 2.0,
                    chip.y + (chip.h - text.h) / 2.0,
                    Ink::Foreground,
                );
                cx += w + CHIP_GAP;
            }
        }
    }
}

/// What sits at the right end of a setting row.
enum Trailing<'a> {
    Nothing,
    /// A drop-down box showing its current choice.
    Combo(Target, &'a str),
    Switch(Target, bool),
}

const COMBO_W: f32 = 190.0;
const COMBO_H: f32 = 32.0;

fn general_page<S: Shaper>(b: &mut Builder<S>, model: &Model, width: f32) -> f32 {
    let x = PAGE_PADDING;
    let w = (width - 2.0 * PAGE_PADDING).max(0.0);
    // Checking for updates by hand, and the version, are on About.
    let mut y = b.section_title("group.app", x, 14.0, w);
    y = b.card(x, y, w, |b, x, mut y, w| {
        y += setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.language"),
            &lang::t("general.language_desc"),
            Trailing::Combo(
                Target::Language,
                lang::LANGUAGES
                    .get(model.language)
                    .map_or("", |language| language.name),
            ),
        );
        y = b.divider(x, y, w);
        y += setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.theme"),
            &lang::t("general.theme_desc"),
            Trailing::Combo(Target::Theme, &lang::t(model.theme.label_key())),
        );
        y = b.divider(x, y, w);
        y += setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.startup"),
            &lang::format("general.startup_desc", &[("system", lang::SYSTEM)]),
            Trailing::Switch(Target::Startup, model.startup),
        );
        y = b.divider(x, y, w);
        y += setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.colors"),
            &lang::t("general.colors_desc"),
            Trailing::Switch(Target::Colors, model.wrecktangle_colors),
        );
        y = b.divider(x, y, w);
        // The switch turns checking on and off; how often is the tray menu's.
        let how_often = match model.auto_check {
            Some(CheckInterval::Hourly) => "general.auto_update_hourly",
            Some(CheckInterval::Weekly) => "general.auto_update_weekly",
            _ => "general.auto_update_desc",
        };
        y += setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.auto_update"),
            &lang::t(how_often),
            Trailing::Switch(Target::AutoUpdate, model.auto_check.is_some()),
        );
        if !model.hide_auto_install {
            y = b.divider(x, y, w);
            y += setting_row(
                b,
                x,
                y,
                w,
                &lang::t("general.auto_install"),
                &lang::t("general.auto_install_desc"),
                Trailing::Switch(Target::AutoInstall, model.auto_install),
            );
        }
        y = b.divider(x, y, w);
        y += setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.check_betas"),
            &lang::t("general.check_betas_desc"),
            Trailing::Switch(Target::CheckBetas, model.check_betas),
        );
        y = b.divider(x, y, w);
        y + setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.usage_data"),
            &lang::format("general.usage_data_desc", &[("system", lang::SYSTEM)]),
            Trailing::Switch(Target::UsageData, model.usage_data),
        )
    });

    if !model.hide_block_snap {
        y = b.section_title("group.windows_shortcuts", x, y + 16.0, w);
        y = b.card(x, y, w, |b, x, y, w| {
            y + setting_row(
                b,
                x,
                y,
                w,
                &lang::t("general.block_snap"),
                &lang::t("general.block_snap_desc"),
                Trailing::Switch(Target::BlockSnap, model.block_windows_snap),
            )
        });
    }

    y = b.section_title("group.window_sizes", x, y + 16.0, w);
    y = b.card(x, y, w, |b, x, mut y, w| {
        y += setting_row(
            b,
            x,
            y,
            w,
            &lang::t("general.size_cycle"),
            &lang::t("general.size_cycle_desc"),
            Trailing::Nothing,
        );
        y + size_checks(b, model, x, y)
    });

    y + 20.0
}

/// A title, an optional description and a trailing control; returns the
/// row height.
fn setting_row<S: Shaper>(
    b: &mut Builder<S>,
    x: f32,
    y: f32,
    w: f32,
    title: &str,
    description: &str,
    trailing: Trailing,
) -> f32 {
    let (trailing_w, trailing_h) = match trailing {
        Trailing::Nothing => (0.0, 0.0),
        Trailing::Combo(..) => (COMBO_W, COMBO_H),
        Trailing::Switch(..) => (40.0, 20.0),
    };

    let text_w = w - 32.0 - 16.0 - trailing_w;
    let title = b.shape(title, SETTING, text_w, Wrap::Words);
    let description =
        (!description.is_empty()).then(|| b.shape(description, BODY, text_w, Wrap::Words));
    let text_h = title.h + description.as_ref().map_or(0.0, |d| 2.0 + d.h);
    let h = b.snap.round((text_h.max(trailing_h) + 18.0).max(58.0));

    let text_y = y + (h - text_h) / 2.0;
    b.text(&title, x + 16.0, text_y, Ink::Foreground);
    if let Some(description) = &description {
        b.text(
            description,
            x + 16.0,
            text_y + title.h + 2.0,
            Ink::Secondary,
        );
    }

    let tx = x + w - 16.0 - trailing_w;
    let ty = y + (h - trailing_h) / 2.0;
    match trailing {
        Trailing::Nothing => {}
        Trailing::Combo(target, choice) => {
            let rect = b.snap.rect(Rect::new(tx, ty, COMBO_W, COMBO_H));
            let label = b.shape(choice, BODY, COMBO_W - 22.0 - 8.0 - 12.0, Wrap::Ellipsis);
            b.items.push(Item::Combo {
                target,
                rect,
                label: label.text,
                label_x: rect.x + 11.0,
                label_y: rect.y + (rect.h - label.h) / 2.0,
            });
            b.hit(target, rect, true);
        }
        Trailing::Switch(target, on) => {
            let rail = b.snap.rect(Rect::new(tx, ty, trailing_w, trailing_h));
            b.items.push(Item::Switch { target, rail, on });
            b.hit(target, rail, true);
        }
    }
    h
}

fn update_button_key(model: &Model) -> &'static str {
    if model.update_installable {
        "button.update_now"
    } else {
        "button.download"
    }
}

/// The size cycle check boxes under their setting row; returns the height.
fn size_checks<S: Shaper>(b: &mut Builder<S>, model: &Model, x: f32, y: f32) -> f32 {
    let measured: Vec<_> = model
        .sizes
        .iter()
        .map(|option| b.shape(&option.label, BODY, f32::MAX, Wrap::Line))
        .collect();
    let h = measured.iter().map(|l| l.h).fold(18.0, f32::max);
    let mut cx = x + 16.0;
    for (index, (option, label)) in model.sizes.iter().zip(measured).enumerate() {
        let w = (18.0 + 12.0 + label.w).ceil();
        let rect = b.snap.rect(Rect::new(cx, y, w, h));
        let mark = b.snap.rect(Rect::new(cx, y + (h - 18.0) / 2.0, 18.0, 18.0));
        b.items.push(Item::Check {
            index,
            rect,
            mark,
            checked: option.checked,
            enabled: !option.locked,
            label_x: mark.right() + 12.0,
            label_y: y + (h - label.h) / 2.0,
            label: label.text,
        });
        b.hit(Target::Size(index), rect, !option.locked);
        cx += w + 20.0;
    }
    h + 12.0
}

enum Block<T> {
    Logo,
    /// The gap to the next block, in place of `ABOUT_SPACING`.
    Gap(f32),
    Centered(Shaped<T>),
    Buttons(Vec<(ButtonSize<T>, Target, bool, bool)>),
    Links(Option<Shaped<T>>, Shaped<T>, Link),
    Line,
}

// As the macOS apps' About, and WeeJ's.
const LOGO_SIZE: f32 = 96.0;
const ABOUT_SPACING: f32 = 6.0;

fn about_page<S: Shaper>(b: &mut Builder<S>, model: &Model, width: f32, viewport_h: f32) -> f32 {
    let w = (width - 2.0 * PAGE_PADDING).max(0.0);
    let label = |b: &mut Builder<S>, text: &str| b.shape(text, LABEL, f32::MAX, Wrap::Line);
    let mut blocks = vec![
        Block::Logo,
        Block::Gap(12.0),
        Block::Centered(b.shape("Wrecktangle", APP_NAME, f32::MAX, Wrap::Line)),
        Block::Gap(10.0),
        Block::Links(
            Some(b.shape(&lang::t("about.made_by"), SMALL, f32::MAX, Wrap::Line)),
            b.shape("Zolfer Figueiredo", SMALL, f32::MAX, Wrap::Line),
            Link::Author,
        ),
        Block::Gap(10.0),
        Block::Centered(b.shape(&model.about_version, BODY, f32::MAX, Wrap::Line)),
        Block::Gap(14.0),
    ];
    let mut buttons = vec![(
        b.button("about.check"),
        Target::CheckNow,
        false,
        !model.update_busy,
    )];
    if model.update_available {
        buttons.push((
            b.button(update_button_key(model)),
            Target::Update,
            true,
            true,
        ));
    }
    blocks.push(Block::Buttons(buttons));
    if !model.update_detail.is_empty() {
        blocks.push(Block::Centered(b.shape(
            &model.update_detail,
            BODY,
            w,
            Wrap::WordsCentered,
        )));
    }
    blocks.extend([
        Block::Gap(14.0),
        Block::Line,
        Block::Gap(14.0),
        Block::Links(None, label(b, &lang::t("about.website")), Link::Website),
        Block::Centered(label(b, &lang::t("about.liked"))),
        Block::Gap(14.0),
        Block::Buttons(vec![(
            b.button("about.coffee"),
            Target::Link(Link::Coffee),
            false,
            true,
        )]),
        Block::Gap(14.0),
        Block::Line,
        Block::Gap(14.0),
        Block::Links(
            Some(label(b, &lang::t("about.inspired_by"))),
            label(b, "Rectangle"),
            Link::Rectangle,
        ),
    ]);

    // Each block with the gap above it: ABOUT_SPACING, or the Gap just before it.
    let mut placed = Vec::new();
    let mut gap = 0.0;
    for block in blocks {
        match block {
            Block::Gap(h) => gap = h,
            block => {
                placed.push((gap, block));
                gap = ABOUT_SPACING;
            }
        }
    }

    let hair = b.hairline();
    let block_h = |block: &Block<S::Text>| match block {
        Block::Logo => LOGO_SIZE,
        Block::Gap(_) => 0.0,
        Block::Centered(text) => text.h,
        Block::Buttons(buttons) => buttons.iter().map(|b| b.0.h).fold(0.0, f32::max),
        Block::Links(lead, text, _) => lead.as_ref().map_or(text.h, |l| l.h.max(text.h)),
        Block::Line => hair,
    };
    let total = 2.0 * PAGE_PADDING
        + placed
            .iter()
            .map(|(gap, block)| gap + block_h(block))
            .sum::<f32>();
    let content_h = total.max(viewport_h);
    let mut y = b.snap.round((content_h - total) / 2.0 + PAGE_PADDING);

    for (gap, block) in placed {
        y = b.snap.round(y + gap);
        let h = block_h(&block);
        match block {
            Block::Logo => {
                b.items.push(Item::Logo(b.snap.rect(Rect::new(
                    (width - LOGO_SIZE) / 2.0,
                    y,
                    LOGO_SIZE,
                    LOGO_SIZE,
                ))));
            }
            Block::Gap(_) => {}
            Block::Centered(text) => {
                let x = if text.w >= w {
                    PAGE_PADDING
                } else {
                    (width - text.w) / 2.0
                };
                b.text(&text, x, y, Ink::Foreground);
            }
            Block::Buttons(buttons) => {
                let total_w =
                    buttons.iter().map(|b| b.0.w).sum::<f32>() + 8.0 * (buttons.len() - 1) as f32;
                let mut x = (width - total_w) / 2.0;
                for (size, target, primary, enabled) in buttons {
                    b.place_button(&size, target, x, y, primary, enabled);
                    x += size.w + 8.0;
                }
            }
            Block::Links(lead, text, link) => {
                let lead_w = lead.as_ref().map_or(0.0, |l| l.w + 4.0);
                let mut x = (width - lead_w - text.w) / 2.0;
                if let Some(lead) = &lead {
                    b.text(lead, x, y, Ink::Foreground);
                    x += lead_w;
                }
                let rect = Rect::new(x, y, text.w, text.h);
                b.items.push(Item::Link {
                    link,
                    rect,
                    text: text.text,
                });
                b.hit(Target::Link(link), rect, true);
            }
            Block::Line => {
                b.divider(PAGE_PADDING, y, w);
            }
        }
        y += h;
    }
    content_h
}

// WeeJ's update window (its app.css), which follows the macOS apps'.
const UPDATE_PADDING_X: f32 = 32.0;
const UPDATE_PADDING_Y: f32 = 28.0;
const UPDATE_LOGO: f32 = 64.0;
const UPDATE_LOGO_GAP: f32 = 16.0;
const UPDATE_GAP: f32 = 8.0;
const UPDATE_BUTTONS_GAP: f32 = 12.0;
const PROGRESS_HEIGHT: f32 = 4.0;
/// As tall as the notes, up to this, then they scroll.
const NOTES_MAX_HEIGHT: f32 = 240.0;
/// What is left of them in a window too short for the rest.
const NOTES_MIN_HEIGHT: f32 = 48.0;
const NOTES_PADDING_X: f32 = 14.0;
const NOTES_PADDING_Y: f32 = 10.0;
const NOTES_VERSION_GAP: f32 = 12.0;
const BULLET_INDENT: f32 = 14.0;

/// The logo at the left; beside it the heading, a line of text, the notes
/// in a card of their own that scrolls, and the buttons.
fn update_window<S: Shaper>(
    b: &mut Builder<S>,
    model: &Model,
    screen: &UpdateScreen,
    width: f32,
    height: f32,
) -> Layout<S::Text> {
    let snap = b.snap;
    let hair = b.hairline();
    let x = UPDATE_PADDING_X + UPDATE_LOGO + UPDATE_LOGO_GAP;
    let w = (width - x - UPDATE_PADDING_X).max(0.0);
    let heading = b.shape(&screen.heading, HEADING, w, Wrap::Words);
    let text = b.shape(&screen.text, LABEL, w, Wrap::Words);

    let inset = hair + NOTES_PADDING_X;
    let content_height = release_notes(b, &screen.notes, x + inset, w - 2.0 * inset);
    let content = std::mem::take(&mut b.items);
    let card_h = if screen.notes.is_empty() {
        0.0
    } else {
        (content_height + 2.0 * hair).min(NOTES_MAX_HEIGHT)
    };

    let primary = match screen.step {
        UpdateStep::Ask => Some((b.button(update_button_key(model)), Target::Update)),
        UpdateStep::Installing => None,
        UpdateStep::Done => Some((b.button("button.ok"), Target::Close)),
    };
    let later = (screen.step == UpdateStep::Ask).then(|| b.button("button.later"));
    let below = match &primary {
        Some((size, _)) => UPDATE_BUTTONS_GAP + size.h,
        None => UPDATE_GAP + PROGRESS_HEIGHT,
    };
    let above = heading.h + UPDATE_GAP + text.h;
    let card_gap = if card_h > 0.0 { UPDATE_GAP } else { 0.0 };
    let main_h = above + card_gap + card_h + below;
    let natural_height = snap
        .round(2.0 * UPDATE_PADDING_Y + main_h.max(UPDATE_LOGO))
        .ceil();

    // In a window of another height the notes give way first.
    let spare = height - natural_height;
    let card_h = if spare < 0.0 && card_h > 0.0 {
        (card_h + spare).max(NOTES_MIN_HEIGHT.min(card_h))
    } else {
        card_h
    };
    let top = snap.round(UPDATE_PADDING_Y + (spare / 2.0).max(0.0));

    b.items.push(Item::Logo(snap.rect(Rect::new(
        UPDATE_PADDING_X,
        top,
        UPDATE_LOGO,
        UPDATE_LOGO,
    ))));
    b.text(&heading, x, top, Ink::Foreground);
    let mut y = snap.round(top + heading.h + UPDATE_GAP);
    b.text(&text, x, y, Ink::Secondary);
    y += text.h;

    if primary.is_none() {
        y = snap.round(y + UPDATE_GAP);
        let bar = Rect::new(x, y, w, PROGRESS_HEIGHT);
        b.items.push(Item::Progress(snap.rect(bar)));
        y += PROGRESS_HEIGHT;
    }
    let mut viewport = Rect::new(x, y, w, 0.0);
    if card_h > 0.0 {
        y = snap.round(y + UPDATE_GAP);
        let card = snap.rect(Rect::new(x, y, w, card_h));
        b.items.push(Item::Card(card));
        viewport = card.inset(hair);
        y = card.bottom();
    }
    if let Some((size, target)) = primary {
        y = snap.round(y + UPDATE_BUTTONS_GAP);
        let later_w = later.as_ref().map_or(0.0, |size| size.w + 8.0);
        let left = x + w - size.w - later_w;
        b.place_button(&size, target, left, y, true, true);
        if let Some(later) = &later {
            b.place_button(later, Target::Close, x + w - later.w, y, false, true);
        }
    }
    Layout {
        header: std::mem::take(&mut b.items),
        content,
        viewport,
        content_height: snap.round(content_height),
        header_hits: std::mem::take(&mut b.hits),
        content_hits: Vec::new(),
        natural_height,
    }
}

/// Each version with its date and its lines; returns the height with the
/// padding around them.
fn release_notes<S: Shaper>(b: &mut Builder<S>, notes: &[ReleaseNote], x: f32, w: f32) -> f32 {
    let mut y = NOTES_PADDING_Y;
    for (index, note) in notes.iter().enumerate() {
        if index > 0 {
            y = b.snap.round(y + NOTES_VERSION_GAP);
        }
        let version = lang::format("about.version", &[("version", &note.version)]);
        let version = b.shape(&version, SECTION, w, Wrap::Ellipsis);
        b.text(&version, x, y, Ink::Foreground);
        let date = lang::long_date(&note.date);
        if !date.is_empty() {
            let date = b.shape(&date, SMALL, f32::MAX, Wrap::Line);
            // On the version's baseline: both have about a fifth of their
            // height below it.
            let dy = (version.h - date.h) * 0.8;
            b.text(&date, x + version.w + 8.0, y + dy, Ink::Secondary);
        }
        y += version.h + 4.0;
        for line in &note.lines {
            y = b.snap.round(y);
            let bullet = b.shape("\u{2022}", LABEL, f32::MAX, Wrap::Line);
            let line = b.shape(line, LABEL, w - BULLET_INDENT, Wrap::Words);
            b.text(&bullet, x, y, Ink::Foreground);
            b.text(&line, x + BULLET_INDENT, y, Ink::Foreground);
            y += line.h + 2.0;
        }
        y -= 2.0;
    }
    y + NOTES_PADDING_Y
}

/// Hover, press and focus state, which only changes how things are painted.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Interaction {
    /// How far a progress bar's round has come, 0 to 1.
    pub progress: f32,
    pub hover: Option<Target>,
    pub pressed: Option<Target>,
    pub focus: Option<Target>,
    /// Focus rings show only after keyboard use, while the window is active.
    pub focus_visible: bool,
    pub bar_hover: bool,
    pub bar_drag: bool,
}

impl Interaction {
    fn hovered(&self, target: Target) -> bool {
        self.hover == Some(target)
    }

    fn pressed(&self, target: Target) -> bool {
        self.pressed == Some(target) && self.hover == Some(target)
    }

    fn focused(&self, target: Target) -> bool {
        self.focus_visible && self.focus == Some(target)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Op<T> {
    Clear(Rgba),
    Fill {
        rect: Rect,
        radius: f32,
        color: Rgba,
    },
    /// A border drawn inside `rect`.
    Stroke {
        rect: Rect,
        radius: f32,
        width: f32,
        color: Rgba,
    },
    Text {
        text: T,
        x: f32,
        y: f32,
        color: Rgba,
    },
    /// Open polylines stroked with round caps and joins as one shape.
    Lines {
        figures: Vec<Vec<(f32, f32)>>,
        width: f32,
        color: Rgba,
    },
    Logo(Rect),
    Clip(Rect),
    Unclip,
    /// Moves everything after it down by this much (content scrolling).
    Shift(f32),
}

struct Painter<'a, T> {
    ops: Vec<Op<T>>,
    ui: &'a Interaction,
    p: &'a Palette,
    snap: Snap,
}

impl<T: Clone> Painter<'_, T> {
    fn fill(&mut self, rect: Rect, radius: f32, color: Rgba) {
        if color.a > 0 {
            self.ops.push(Op::Fill {
                rect,
                radius,
                color,
            });
        }
    }

    fn stroke(&mut self, rect: Rect, radius: f32, width: f32, color: Rgba) {
        if color.a > 0 && width > 0.0 {
            self.ops.push(Op::Stroke {
                rect,
                radius,
                width,
                color,
            });
        }
    }

    fn text(&mut self, text: &T, x: f32, y: f32, color: Rgba) {
        self.ops.push(Op::Text {
            text: text.clone(),
            x,
            y,
            color,
        });
    }

    /// The Fluent focus border: a 2 px outer ring and a 1 px inner one.
    fn focus_border(&mut self, rect: Rect, radius: f32) {
        self.stroke(rect, radius, 2.0, self.p.focus_outer);
        self.stroke(
            rect.inset(2.0),
            (radius - 2.0).max(0.0),
            1.0,
            self.p.focus_inner,
        );
    }

    fn ink(&self, ink: Ink) -> Rgba {
        match ink {
            Ink::Foreground => self.p.foreground,
            Ink::Secondary => self.p.text_secondary,
            Ink::Tertiary => self.p.text_tertiary,
            Ink::Accent => self.p.accent_text,
            Ink::Warning => self.p.warning,
        }
    }

    fn item(&mut self, item: &Item<T>) {
        let p = self.p;
        let fg = p.foreground;
        match item {
            Item::Text { text, x, y, ink } => self.text(text, *x, *y, self.ink(*ink)),
            Item::Card(rect) => {
                self.fill(*rect, 6.0, p.control);
                self.stroke(*rect, 6.0, self.snap.hairline(), p.card_border);
            }
            Item::Divider(rect) => self.fill(*rect, 0.0, p.divider),
            Item::Progress(rect) => {
                let radius = rect.h / 2.0;
                self.fill(*rect, radius, p.divider);
                // A part of the bar that passes through it, slower at the ends.
                let t = self.ui.progress;
                let eased = t * t * (3.0 - 2.0 * t);
                let part = rect.w * 0.4;
                let left = rect.x + part * (4.5 * eased - 1.0);
                let right = (left + part).min(rect.right());
                let left = left.max(rect.x);
                if right > left {
                    self.fill(
                        Rect::new(left, rect.y, right - left, rect.h),
                        radius,
                        p.accent,
                    );
                }
            }
            Item::Icon { x, y, geometry } => self.icon(*x, *y, geometry),
            Item::Tab {
                page,
                rect,
                label,
                label_rect,
                selected,
            } => {
                let target = Target::Tab(*page);
                let color = if *selected || self.ui.hovered(target) {
                    fg
                } else {
                    p.text_secondary
                };
                self.text(label, label_rect.x, label_rect.y, color);
                if *selected {
                    let bar = Rect::new(label_rect.x, rect.bottom() - 3.0, label_rect.w, 3.0);
                    self.fill(bar, 1.5, p.accent);
                }
                if self.ui.focused(target) {
                    self.stroke(*rect, 4.0, 2.0, p.accent_text);
                }
            }
            Item::Pill {
                index,
                rect,
                recording,
            } => {
                let target = Target::Pill(*index);
                let (bg, border, width) = if *recording {
                    (p.accent.with_alpha(0.12), p.accent_text, 2.0)
                } else if self.ui.hovered(target) {
                    (fg.with_alpha(0.09), fg.with_alpha(0.14), 1.0)
                } else {
                    (fg.with_alpha(0.04), fg.with_alpha(0.14), 1.0)
                };
                self.fill(*rect, 5.0, bg);
                self.stroke(*rect, 5.0, width, border);
                if !*recording && self.ui.focused(target) {
                    self.stroke(*rect, 5.0, 2.0, p.accent_text);
                }
            }
            Item::Chip(rect) => {
                self.fill(*rect, 3.0, fg.with_alpha(0.07));
                self.stroke(*rect, 3.0, 1.0, fg.with_alpha(0.14));
            }
            Item::Clear { index, rect } => {
                let target = Target::Clear(*index);
                if self.ui.hovered(target) {
                    self.fill(*rect, 4.0, fg.with_alpha(0.1));
                }
                let x = rect.x + (rect.w - 8.0) / 2.0;
                let y = rect.y + (rect.h - 8.0) / 2.0;
                self.ops.push(Op::Lines {
                    figures: vec![
                        vec![(x + 1.0, y + 1.0), (x + 7.0, y + 7.0)],
                        vec![(x + 7.0, y + 1.0), (x + 1.0, y + 7.0)],
                    ],
                    width: 1.3,
                    color: p.text_secondary,
                });
                if self.ui.focused(target) {
                    self.stroke(*rect, 4.0, 2.0, p.accent_text);
                }
            }
            Item::Button {
                target,
                rect,
                label,
                label_x,
                label_y,
                primary,
                enabled,
            } => self.button(
                *target, *rect, label, *label_x, *label_y, *primary, *enabled,
            ),
            Item::Switch { target, rail, on } => self.switch(*target, *rail, *on),
            Item::Check {
                index,
                rect,
                mark,
                checked,
                enabled,
                label,
                label_x,
                label_y,
            } => self.check(
                *index, *rect, *mark, *checked, *enabled, label, *label_x, *label_y,
            ),
            Item::Combo {
                target,
                rect,
                label,
                label_x,
                label_y,
            } => {
                let pressed = self.ui.pressed(*target);
                let (bg, text, chevron) = if pressed {
                    (
                        p.control_alt_hover,
                        p.fluent_text_secondary,
                        p.fluent_text_tertiary,
                    )
                } else if self.ui.hovered(*target) {
                    (p.control_hover, fg, p.fluent_text_secondary)
                } else {
                    (p.control, fg, p.fluent_text_secondary)
                };
                self.fill(*rect, 3.0, bg);
                self.stroke(*rect, 3.0, 1.0, p.control_border);
                self.text(label, *label_x, *label_y, text);
                let cx = rect.right() - 11.0 - 12.0;
                let cy = rect.y + (rect.h - 6.0) / 2.0;
                self.ops.push(Op::Lines {
                    figures: vec![vec![(cx + 0.5, cy), (cx + 6.0, cy + 5.5), (cx + 11.5, cy)]],
                    width: 1.0,
                    color: chevron,
                });
                if self.ui.focused(*target) {
                    self.focus_border(*rect, 3.0);
                }
            }
            Item::Link { link, rect, text } => {
                let target = Target::Link(*link);
                self.text(text, rect.x, rect.y, p.accent_text);
                if self.ui.hovered(target) || self.ui.focused(target) {
                    self.fill(
                        Rect::new(rect.x, rect.bottom() - 2.0, rect.w, 1.0),
                        0.0,
                        p.accent_text,
                    );
                }
            }
            Item::Logo(rect) => self.ops.push(Op::Logo(*rect)),
        }
    }

    fn icon(&mut self, x: f32, y: f32, g: &IconGeometry) {
        let s = self.snap.scale;
        let fg = self.p.foreground;
        let frame = Rect::new(x, y, g.w / s, g.h / s);
        self.fill(frame, g.radius / s, fg.with_alpha(0.04));
        self.stroke(frame, g.radius / s, g.stroke / s, fg.with_alpha(0.5));
        let glyph = |r: Rect| Rect::new(x + r.x / s, y + r.y / s, r.w / s, r.h / s);
        match g.shape {
            IconShape::Fill(r) => self.fill(glyph(r), g.glyph_radius / s, self.p.accent),
            IconShape::Pair(parts) => {
                for r in parts {
                    // A thin part, like a screen's stand, has less to round.
                    let radius = g.glyph_radius.min(r.w.min(r.h) / 2.0);
                    self.fill(glyph(r), radius / s, self.p.accent);
                }
            }
            IconShape::Chevron(points) => self.icon_lines(x, y, g, &[&points]),
            IconShape::Turn { arc, head } => self.icon_lines(x, y, g, &[&arc, &head]),
        }
    }

    fn icon_lines(&mut self, x: f32, y: f32, g: &IconGeometry, figures: &[&[(f32, f32)]]) {
        let s = self.snap.scale;
        self.ops.push(Op::Lines {
            figures: figures
                .iter()
                .map(|points| {
                    points
                        .iter()
                        .map(|&(px, py)| (x + px / s, y + py / s))
                        .collect()
                })
                .collect(),
            width: g.stroke / s,
            color: self.p.accent_stroke,
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn button(
        &mut self,
        target: Target,
        rect: Rect,
        label: &T,
        lx: f32,
        ly: f32,
        primary: bool,
        enabled: bool,
    ) {
        let p = self.p;
        let (bg, border, text) = if !enabled {
            if primary {
                (p.accent_disabled, Rgba::TRANSPARENT, p.accent_text_disabled)
            } else {
                (p.control_disabled, p.control_border, p.text_disabled)
            }
        } else if self.ui.pressed(target) {
            if primary {
                (
                    p.accent.with_alpha(0.8),
                    Rgba::TRANSPARENT,
                    p.accent_text_pressed,
                )
            } else {
                (p.control_pressed, p.control_border, p.fluent_text_secondary)
            }
        } else if primary {
            let bg = if self.ui.hovered(target) {
                p.accent.with_alpha(0.9)
            } else {
                p.accent
            };
            (bg, Rgba::TRANSPARENT, p.accent_foreground)
        } else {
            let bg = if self.ui.hovered(target) {
                p.control_hover
            } else {
                p.control
            };
            (bg, p.control_border, p.foreground)
        };
        self.fill(rect, 4.0, bg);
        self.stroke(rect, 4.0, 1.0, border);
        self.text(label, lx, ly, text);
        if enabled && self.ui.focused(target) {
            self.focus_border(rect, 4.0);
        }
    }

    fn switch(&mut self, target: Target, rail: Rect, on: bool) {
        let p = self.p;
        let pressed = self.ui.pressed(target);
        let hovered = self.ui.hovered(target);
        let (thumb_w, thumb_h) = if pressed {
            (17.0, 14.0)
        } else if hovered {
            (14.0, 14.0)
        } else {
            (12.0, 12.0)
        };
        let thumb_x = if on {
            rail.right() - thumb_w - 4.0
        } else {
            rail.x + 4.0
        };
        let thumb = Rect::new(thumb_x, rail.y + (rail.h - thumb_h) / 2.0, thumb_w, thumb_h);
        if on {
            let rail_bg = if pressed {
                p.accent.with_alpha(0.8)
            } else if hovered {
                p.accent.with_alpha(0.9)
            } else {
                p.accent
            };
            self.fill(rail, 10.0, rail_bg);
            self.fill(thumb, thumb_h / 2.0, p.accent_foreground);
            self.stroke(thumb, thumb_h / 2.0, 1.0, p.circle_border);
        } else {
            let rail_bg = if pressed {
                p.control_alt_pressed
            } else if hovered {
                p.control_alt_hover
            } else {
                p.control_alt
            };
            self.fill(rail, 10.0, rail_bg);
            self.stroke(rail, 10.0, 1.0, p.strong_stroke);
            self.fill(thumb, thumb_h / 2.0, p.fluent_text_secondary);
        }
        if self.ui.focused(target) {
            self.focus_border(rail, 10.0);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check(
        &mut self,
        index: usize,
        rect: Rect,
        mark: Rect,
        checked: bool,
        enabled: bool,
        label: &T,
        lx: f32,
        ly: f32,
    ) {
        let p = self.p;
        let target = Target::Size(index);
        let (bg, border, tick, text) = if !enabled {
            let bg = if checked {
                p.accent_disabled
            } else {
                Rgba::TRANSPARENT
            };
            (
                bg,
                p.strong_stroke_disabled,
                p.accent_text_disabled,
                p.text_disabled,
            )
        } else if self.ui.pressed(target) {
            let bg = if checked {
                p.accent.with_alpha(0.8)
            } else {
                p.control_alt_pressed
            };
            (
                bg,
                p.strong_stroke_disabled,
                p.accent_text_pressed,
                p.foreground,
            )
        } else {
            let bg = match (checked, self.ui.hovered(target)) {
                (true, true) => p.accent.with_alpha(0.9),
                (true, false) => p.accent,
                (false, true) => p.control_alt_hover,
                (false, false) => p.control_alt,
            };
            (bg, p.strong_stroke, p.accent_foreground, p.foreground)
        };
        self.fill(mark, 2.0, bg);
        if checked {
            let k = 12.0 / 11.0;
            let ox = mark.x + (mark.w - 12.0) / 2.0;
            let oy = mark.y + (mark.h - 8.0 * k) / 2.0;
            let at = |x: f32, y: f32| (ox + x * k, oy + y * k);
            self.ops.push(Op::Lines {
                figures: vec![vec![at(0.5, 4.0), at(3.5, 7.0), at(9.5, 1.0)]],
                width: k,
                color: tick,
            });
        } else {
            self.stroke(mark, 2.0, 1.0, border);
        }
        self.text(label, lx, ly, text);
        if enabled && self.ui.focused(target) {
            self.focus_border(rect, 4.0);
        }
    }
}

/// The drawing operations for one frame.
pub fn paint<T: Clone>(
    layout: &Layout<T>,
    ui: &Interaction,
    scroll: &Scroll,
    palette: &Palette,
    snap: Snap,
) -> Vec<Op<T>> {
    let mut painter = Painter {
        ops: vec![Op::Clear(palette.background)],
        ui,
        p: palette,
        snap,
    };
    for item in &layout.header {
        painter.item(item);
    }
    painter.ops.push(Op::Clip(layout.viewport));
    painter
        .ops
        .push(Op::Shift(layout.viewport.y - snap.round(scroll.offset)));
    for item in &layout.content {
        painter.item(item);
    }
    painter.ops.push(Op::Shift(0.0));
    if let Some(bar) = scroll.bar(layout.viewport) {
        let wide = ui.bar_hover || ui.bar_drag;
        if wide {
            painter.fill(bar, 7.0, palette.scrollbar_track);
        }
        if let Some(thumb) = scroll.thumb(layout.viewport, wide) {
            painter.fill(thumb, thumb.w / 2.0, palette.scrollbar_thumb);
        }
    }
    painter.ops.push(Op::Unclip);
    painter.ops
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::Action;
    use crate::theme::Mode;
    use crate::ui::palette::palette;

    /// Monospaced stand-in for DirectWrite: half an em per character and a
    /// 1.33 em line.
    struct FakeShaper;

    impl Shaper for FakeShaper {
        type Text = String;

        fn shape(
            &mut self,
            text: &str,
            style: TextStyle,
            max_width: f32,
            wrap: Wrap,
        ) -> (String, f32, f32) {
            let natural = text.chars().count() as f32 * style.size * 0.5;
            let line = (style.size * 1.33).round();
            match wrap {
                Wrap::Line => (text.to_string(), natural, line),
                Wrap::Ellipsis => (text.to_string(), natural.min(max_width), line),
                Wrap::Words | Wrap::WordsCentered => {
                    let lines = (natural / max_width.max(1.0)).ceil().max(1.0);
                    let w = if wrap == Wrap::WordsCentered {
                        max_width
                    } else {
                        natural.min(max_width)
                    };
                    (text.to_string(), w, lines * line)
                }
            }
        }
    }

    fn model() -> Model {
        Model {
            rows: (0..Action::ALL.len())
                .map(|i| Row {
                    label: format!("Action {i}"),
                    keys: vec!["Ctrl".into(), "Alt".into(), "\u{2190}".into()],
                    ..Row::default()
                })
                .collect(),
            sizes: ["1/2", "2/3", "3/4", "1/4", "1/3"]
                .iter()
                .enumerate()
                .map(|(i, label)| SizeOption {
                    label: label.to_string(),
                    checked: i == 0,
                    locked: i == 0,
                })
                .collect(),
            about_version: "Version 1.0.0".into(),
            displays: 2,
            ..Model::default()
        }
    }

    fn dividers(layout: &Layout<String>) -> usize {
        layout
            .content
            .iter()
            .filter(|item| matches!(item, Item::Divider(_)))
            .count()
    }

    #[test]
    fn display_mode_row_hides_on_one_screen_without_a_shortcut() {
        let index = display_mode_index();
        let mut m = model();
        m.rows[index].keys.clear();
        let shown = lay(&m);
        assert!(shown.has_target(Target::Pill(index)));

        m.displays = 1;
        let hidden = lay(&m);
        assert!(!hidden.has_target(Target::Pill(index)));
        assert!(hidden.has_target(Target::Pill(index - 1)));
        // Its divider goes with it; Next and Previous keep theirs.
        assert_eq!(dividers(&shown), dividers(&hidden) + 1);
        assert!(hidden.content_height < shown.content_height);
    }

    #[test]
    fn display_mode_row_shows_on_one_screen_when_it_has_a_shortcut() {
        let index = display_mode_index();
        let mut m = model();
        m.displays = 1;
        assert!(!m.rows[index].keys.is_empty());
        assert!(lay(&m).has_target(Target::Pill(index)));
    }

    #[test]
    fn block_snap_switch_has_its_own_section_after_app() {
        let mut m = model();
        m.page = Page::General;
        let layout = lay(&m);
        let order = layout.focus_order();
        let at = |t: Target| order.iter().position(|o| o.0 == t).expect("target");
        assert_eq!(at(Target::BlockSnap), at(Target::UsageData) + 1);
        assert_eq!(at(Target::Size(0)), at(Target::BlockSnap) + 1);

        let title = lang::t("group.windows_shortcuts");
        let title_y = layout
            .content
            .iter()
            .find_map(|item| match item {
                Item::Text { text, y, .. } if *text == title => Some(*y),
                _ => None,
            })
            .expect("section title");
        let rect = |t: Target| layout.content_rect(t).expect("rect");
        assert!(rect(Target::UsageData).bottom() < title_y);
        assert!(title_y < rect(Target::BlockSnap).y);
    }

    #[test]
    fn linux_leaves_out_the_windows_only_switches() {
        let mut m = model();
        m.page = Page::General;
        m.hide_auto_install = true;
        m.hide_block_snap = true;
        let layout = lay(&m);
        assert!(!layout.has_target(Target::AutoInstall));
        assert!(!layout.has_target(Target::BlockSnap));
        let order = layout.focus_order();
        let at = |t: Target| order.iter().position(|o| o.0 == t).expect("target");
        assert_eq!(at(Target::CheckBetas), at(Target::AutoUpdate) + 1);
        assert_eq!(at(Target::Size(0)), at(Target::UsageData) + 1);
        let title = lang::t("group.windows_shortcuts");
        assert!(!layout.content.iter().any(|item| matches!(
            item,
            Item::Text { text, .. } if *text == title
        )));
    }

    #[test]
    fn block_snap_switch_follows_the_model() {
        let mut m = model();
        m.page = Page::General;
        let switch_on = |m: &Model| {
            lay(m).content.iter().any(|item| {
                matches!(
                    item,
                    Item::Switch {
                        target: Target::BlockSnap,
                        on: true,
                        ..
                    }
                )
            })
        };
        assert!(!switch_on(&m));
        m.block_windows_snap = true;
        assert!(switch_on(&m));
    }

    fn lay(model: &Model) -> Layout<String> {
        layout(model, &mut FakeShaper, 640.0, 682.0, Snap::new(1.0))
    }

    fn row_heights(layout: &Layout<String>) -> Vec<f32> {
        layout
            .content
            .iter()
            .filter_map(|item| match item {
                Item::Divider(r) => Some(r.y),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tabs_come_first_in_focus_order() {
        let order = lay(&model()).focus_order();
        assert_eq!(order[0].0, Target::Tab(Page::Shortcuts));
        assert_eq!(order[1].0, Target::Tab(Page::General));
        assert_eq!(order[2].0, Target::Tab(Page::About));
        assert_eq!(order[3].0, Target::Pill(0));
        assert_eq!(order[4].0, Target::Clear(0));
        assert_eq!(order.last().map(|o| o.0), Some(Target::RestoreDefaults));
    }

    #[test]
    fn tab_bar_line_spans_the_content_width() {
        let layout = lay(&model());
        let lines: Vec<&Rect> = layout
            .header
            .iter()
            .filter_map(|item| match item {
                Item::Divider(r) => Some(r),
                _ => None,
            })
            .collect();
        assert_eq!(lines.len(), 1);
        assert_eq!(
            (lines[0].x, lines[0].y, lines[0].w),
            (PAGE_PADDING, TAB_BAR_HEIGHT, 640.0 - 2.0 * PAGE_PADDING)
        );
    }

    #[test]
    fn shortcut_rows_are_36_or_40_with_a_note() {
        let mut m = model();
        let plain = row_heights(&lay(&m));
        // Halves: dividers sit after rows 0, 1 and 2.
        assert_eq!(plain[1] - plain[0], 36.0 + 1.0);
        m.rows[1].note = "Overrides something".into();
        let noted = row_heights(&lay(&m));
        assert_eq!(noted[1] - noted[0], 40.0 + 1.0);
    }

    #[test]
    fn every_action_has_one_row_on_the_shortcuts_page() {
        let mut pills: Vec<usize> = lay(&model())
            .content
            .iter()
            .filter_map(|item| match item {
                Item::Pill { index, .. } => Some(*index),
                _ => None,
            })
            .collect();
        pills.sort_unstable();
        assert_eq!(pills, (0..Action::ALL.len()).collect::<Vec<_>>());
    }

    fn display_mode_index() -> usize {
        Action::ALL
            .iter()
            .position(|a| *a == Action::DisplayMode)
            .expect("display mode action")
    }

    #[test]
    fn the_displays_group_ends_with_display_mode_and_the_rotations() {
        let (_, displays) = GROUPS
            .iter()
            .find(|(title, _)| *title == "group.displays")
            .expect("displays group");
        assert_eq!(displays[2], (display_mode_index(), IconGlyph::DisplayMode));
        let turns: Vec<(Option<u32>, IconGlyph)> = displays[3..]
            .iter()
            .map(|&(index, glyph)| (Action::ALL[index].rotation_after(180), glyph))
            .collect();
        assert_eq!(
            turns,
            [
                (Some(270), IconGlyph::RotateNext),
                (Some(0), IconGlyph::Rotate(0)),
                (Some(90), IconGlyph::Rotate(90)),
                (Some(180), IconGlyph::Rotate(180)),
                (Some(270), IconGlyph::Rotate(270)),
            ]
        );
    }

    #[test]
    fn rotations_show_on_a_single_screen_too() {
        let mut m = model();
        m.displays = 1;
        for row in &mut m.rows {
            row.keys.clear();
        }
        let layout = lay(&m);
        for (index, action) in Action::ALL.iter().enumerate() {
            let shown = *action != Action::DisplayMode;
            assert_eq!(layout.has_target(Target::Pill(index)), shown, "{action:?}");
        }
    }

    #[test]
    fn the_update_row_says_how_often_it_checks() {
        let mut m = model();
        m.page = Page::General;
        for (interval, key, on) in [
            (
                Some(CheckInterval::Hourly),
                "general.auto_update_hourly",
                true,
            ),
            (Some(CheckInterval::Daily), "general.auto_update_desc", true),
            (
                Some(CheckInterval::Weekly),
                "general.auto_update_weekly",
                true,
            ),
            (None, "general.auto_update_desc", false),
        ] {
            m.auto_check = interval;
            let layout = lay(&m);
            let wanted = lang::t(key);
            let described = layout
                .content
                .iter()
                .any(|item| matches!(item, Item::Text { text, .. } if *text == wanted));
            assert!(described, "{interval:?}");
            let switched = layout.content.iter().any(|item| {
                matches!(item, Item::Switch { target: Target::AutoUpdate, on: o, .. } if *o == on)
            });
            assert!(switched, "{interval:?}");
        }
    }

    #[test]
    fn display_mode_row_can_be_recorded_and_cleared() {
        let index = display_mode_index();
        let mut m = model();
        m.rows[index].keys.clear();
        let layout = lay(&m);
        assert!(layout.has_target(Target::Pill(index)));
        assert!(!layout.has_target(Target::Clear(index)));
        let empty = lang::t("recorder.click_to_set");
        assert!(layout.content.iter().any(|item| matches!(
            item,
            Item::Text { text, .. } if *text == empty
        )));

        m.rows[index].keys = vec!["Ctrl".into(), "Alt".into(), "P".into()];
        assert!(lay(&m).has_target(Target::Clear(index)));
    }

    #[test]
    fn display_mode_icon_paints_two_accent_screens() {
        let layout = lay(&model());
        let palette = palette(Mode::Light, false, None);
        let ops = paint(
            &layout,
            &Interaction::default(),
            &Scroll::default(),
            &palette,
            Snap::new(1.0),
        );
        let geometry = layout_icon(IconGlyph::DisplayMode, 1.0);
        let IconShape::Pair(screens) = geometry.shape else {
            panic!("expected two screens");
        };
        let (x, y) = layout
            .content
            .iter()
            .find_map(|item| match item {
                Item::Icon { x, y, geometry } if matches!(geometry.shape, IconShape::Pair(_)) => {
                    Some((*x, *y))
                }
                _ => None,
            })
            .expect("display mode icon");
        for screen in screens {
            let expected = screen.offset(x, y);
            assert!(
                ops.iter().any(|op| matches!(
                    op,
                    Op::Fill { rect, color, .. } if *rect == expected && *color == palette.accent
                )),
                "{expected:?}"
            );
        }
    }

    #[test]
    fn recording_row_shows_the_prompt_and_no_clear_button() {
        let mut m = model();
        m.rows[2].recording = true;
        let layout = lay(&m);
        assert!(!layout.has_target(Target::Clear(2)));
        assert!(layout.has_target(Target::Clear(3)));
        assert!(layout.content.iter().any(|item| matches!(
            item,
            Item::Pill {
                index: 2,
                recording: true,
                ..
            }
        )));
        let prompt = lang::t("recorder.prompt");
        assert!(layout.content.iter().any(|item| matches!(
            item,
            Item::Text { text, ink: Ink::Accent, .. } if *text == prompt
        )));
    }

    fn overlap(a: &Rect, b: &Rect) -> bool {
        a.x < b.right() && b.x < a.right() && a.y < b.bottom() && b.y < a.bottom()
    }

    #[test]
    fn content_targets_do_not_overlap() {
        for page in PAGES {
            let mut m = model();
            m.page = page;
            m.update_available = true;
            let layout = lay(&m);
            for (i, a) in layout.content_hits.iter().enumerate() {
                for b in &layout.content_hits[i + 1..] {
                    assert!(!overlap(&a.rect, &b.rect), "{page:?}: {a:?} and {b:?}");
                }
            }
        }
    }

    #[test]
    fn update_button_shows_only_when_an_update_is_available() {
        let mut m = model();
        m.page = Page::About;
        assert!(!lay(&m).has_target(Target::Update));
        m.update_available = true;
        assert!(lay(&m).has_target(Target::Update));
        // General only has the switches; checking and updating are on About.
        m.page = Page::General;
        assert!(!lay(&m).has_target(Target::Update));
        assert!(!lay(&m).has_target(Target::CheckNow));
    }

    #[test]
    fn update_button_says_update_now_when_the_update_installs_itself() {
        let has_label = |m: &Model, key: &str| {
            let label = lang::t(key);
            lay(m).content.iter().any(|item| match item {
                Item::Button { label: text, .. } => *text == label,
                _ => false,
            })
        };
        let mut m = model();
        m.page = Page::About;
        m.update_available = true;
        assert!(has_label(&m, "button.download"));
        m.update_installable = true;
        assert!(has_label(&m, "button.update_now"));
        assert!(!has_label(&m, "button.download"));
    }

    #[test]
    fn update_switches_follow_the_colors_switch_in_app() {
        let mut m = model();
        m.page = Page::General;
        let order = lay(&m).focus_order();
        let at = |t: Target| order.iter().position(|o| o.0 == t).expect("target");
        assert_eq!(at(Target::AutoUpdate), at(Target::Colors) + 1);
        assert_eq!(at(Target::AutoInstall), at(Target::AutoUpdate) + 1);
        assert_eq!(at(Target::CheckBetas), at(Target::AutoInstall) + 1);
        assert_eq!(at(Target::UsageData), at(Target::CheckBetas) + 1);
    }

    #[test]
    fn theme_box_then_startup_and_colors_switches_sit_under_the_language_box() {
        let mut m = model();
        m.page = Page::General;
        let order = lay(&m).focus_order();
        let at = |t: Target| order.iter().position(|o| o.0 == t).expect("target");
        assert_eq!(at(Target::Theme), at(Target::Language) + 1);
        assert_eq!(at(Target::Startup), at(Target::Theme) + 1);
        assert_eq!(at(Target::Colors), at(Target::Startup) + 1);
    }

    #[test]
    fn each_combo_shows_its_own_choice_and_states() {
        let mut m = model();
        m.page = Page::General;
        m.theme = Theme::Dark;
        let layout = lay(&m);
        let combos: Vec<(Target, &String)> = layout
            .content
            .iter()
            .filter_map(|item| match item {
                Item::Combo { target, label, .. } => Some((*target, label)),
                _ => None,
            })
            .collect();
        assert_eq!(
            combos,
            [
                (Target::Language, &lang::LANGUAGES[0].name.to_string()),
                (Target::Theme, &lang::t("theme.dark")),
            ]
        );
    }

    #[test]
    fn locked_size_and_busy_check_are_not_focusable() {
        let mut m = model();
        m.page = Page::General;
        m.update_busy = true;
        let order = lay(&m).focus_order();
        assert!(order.contains(&(Target::Size(0), false)));
        assert!(order.contains(&(Target::Size(1), true)));
        m.page = Page::About;
        assert!(lay(&m).focus_order().contains(&(Target::CheckNow, false)));
    }

    fn note(version: &str, date: &str, lines: &[&str]) -> ReleaseNote {
        ReleaseNote {
            version: version.to_string(),
            date: date.to_string(),
            lines: lines.iter().map(|line| line.to_string()).collect(),
        }
    }

    fn update_model(step: UpdateStep, notes: Vec<ReleaseNote>) -> Model {
        let mut m = model();
        m.update_installable = true;
        m.update_screen = Some(UpdateScreen {
            step,
            heading: "Wrecktangle 9.2.0 is available".to_string(),
            text: "You have 9.0.0. Update now?".to_string(),
            notes,
        });
        m
    }

    fn lay_update(m: &Model) -> Layout<String> {
        let snap = Snap::new(1.0);
        let natural = layout(m, &mut FakeShaper, 480.0, 0.0, snap).natural_height;
        layout(m, &mut FakeShaper, 480.0, natural, snap)
    }

    fn text_at(items: &[Item<String>], wanted: &str) -> (f32, f32) {
        items
            .iter()
            .find_map(|item| match item {
                Item::Text { text, x, y, .. } if text == wanted => Some((*x, *y)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{wanted} is not shown"))
    }

    #[test]
    fn an_update_asks_above_its_notes_and_its_buttons_below() {
        let m = update_model(
            UpdateStep::Ask,
            vec![
                note("9.2.0", "2027-01-10", &["Two"]),
                note("9.1.0", "", &["One", "One more"]),
            ],
        );
        let layout = lay_update(&m);
        let version = |v: &str| {
            text_at(
                &layout.content,
                &lang::format("about.version", &[("version", v)]),
            )
        };
        let at = |text: &str| text_at(&layout.content, text);
        let ys = [
            version("9.2.0").1,
            at("Two").1,
            version("9.1.0").1,
            at("One").1,
            at("One more").1,
        ];
        assert!(ys.is_sorted_by(|a, b| a < b), "{ys:?}");
        assert!(at(&lang::long_date("2027-01-10")).0 > version("9.2.0").0);
        assert_eq!(at("One").0, at("Two").0);
        assert!(at("One").0 > version("9.1.0").0);

        let heading = text_at(&layout.header, "Wrecktangle 9.2.0 is available");
        let text = text_at(&layout.header, "You have 9.0.0. Update now?");
        assert!(heading.0 == text.0 && heading.1 < text.1 && text.1 < layout.viewport.y);
        let rect = |target| layout.window_rect(target, 0.0).expect("shown");
        let (update, later) = (rect(Target::Update), rect(Target::Close));
        assert!(update.y > layout.viewport.bottom() && update.right() < later.x);
        assert_eq!(later.right(), 480.0 - UPDATE_PADDING_X);
        assert!(later.bottom() + UPDATE_PADDING_Y <= layout.natural_height + 1.0);
        // They all fit, so nothing scrolls.
        assert!(layout.content_height <= layout.viewport.h + 1.0);
    }

    #[test]
    fn notes_that_fit_never_scroll_at_any_scale() {
        for lines in 1..=6 {
            let lines = vec!["A line that says what is new in this version"; lines];
            let m = update_model(
                UpdateStep::Ask,
                vec![
                    note("9.2.0", "2027-01-10", &lines),
                    note("9.1.0", "", &["One"]),
                ],
            );
            for scale in [1.0, 1.25, 1.5, 1.75, 2.0, 2.25, 3.0] {
                let snap = Snap::new(scale);
                let natural = layout(&m, &mut FakeShaper, 480.0, 0.0, snap).natural_height;
                // A window has whole pixels.
                let height = (natural * scale - 0.01).ceil() / scale;
                let layout = layout(&m, &mut FakeShaper, 480.0, height, snap);
                let scroll = Scroll {
                    offset: 0.0,
                    content: layout.content_height,
                    viewport: layout.viewport.h,
                };
                let at_most = layout.viewport.h >= NOTES_MAX_HEIGHT - 3.0;
                assert!(
                    at_most || !scroll.scrollable(),
                    "{} lines at {scale}: {} in {}",
                    lines.len(),
                    layout.content_height,
                    layout.viewport.h
                );
            }
        }
    }

    #[test]
    fn long_notes_scroll_in_a_window_that_stays_small() {
        let lines = vec!["A line that says what is new in this version"; 40];
        let m = update_model(UpdateStep::Ask, vec![note("9.2.0", "", &lines)]);
        let layout = lay_update(&m);
        assert!(layout.content_height > layout.viewport.h);
        assert!(layout.viewport.h <= NOTES_MAX_HEIGHT);
        assert!(layout.natural_height < 440.0, "{}", layout.natural_height);

        // Shorter still, the buttons stay in the window.
        let short = super::layout(&m, &mut FakeShaper, 480.0, 260.0, Snap::new(1.0));
        let update = short.window_rect(Target::Update, 0.0).expect("shown");
        assert!(update.bottom() <= 260.0, "{update:?}");
    }

    #[test]
    fn installing_shows_a_bar_and_no_buttons_and_done_only_ok() {
        let notes = || vec![note("9.2.0", "", &["Two"])];
        let installing = lay_update(&update_model(UpdateStep::Installing, notes()));
        let bar = |layout: &Layout<String>| {
            layout
                .header
                .iter()
                .any(|item| matches!(item, Item::Progress(_)))
        };
        assert!(bar(&installing) && installing.header_hits.is_empty());

        let done = lay_update(&update_model(UpdateStep::Done, notes()));
        assert!(!bar(&done) && done.has_target(Target::Close));
        assert!(!done.has_target(Target::Update));
    }

    #[test]
    fn without_notes_there_is_no_empty_card() {
        let layout = lay_update(&update_model(UpdateStep::Ask, Vec::new()));
        let card = layout
            .header
            .iter()
            .any(|item| matches!(item, Item::Card(_)));
        assert!(!card && layout.has_target(Target::Update));
    }

    #[test]
    fn the_progress_bar_stays_inside_its_track() {
        let layout = lay_update(&update_model(UpdateStep::Installing, Vec::new()));
        let p = palette(Mode::Light, false, None);
        for step in 0..=20 {
            let ui = Interaction {
                progress: step as f32 / 20.0,
                ..Interaction::default()
            };
            let ops = paint(&layout, &ui, &Scroll::default(), &p, Snap::new(1.0));
            let bars: Vec<Rect> = ops
                .iter()
                .filter_map(|op| match op {
                    Op::Fill { rect, .. } if rect.h == PROGRESS_HEIGHT => Some(*rect),
                    _ => None,
                })
                .collect();
            for part in &bars[1..] {
                assert!(part.x >= bars[0].x && part.right() <= bars[0].right() + 0.01);
            }
        }
    }

    #[test]
    fn about_page_centers_and_links_its_credits() {
        let mut m = model();
        m.page = Page::About;
        m.update_available = true;
        let layout = lay(&m);
        assert_eq!(layout.content_height, layout.viewport.h);
        assert_eq!(
            layout.focus_order(),
            [
                Target::Tab(Page::Shortcuts),
                Target::Tab(Page::General),
                Target::Tab(Page::About),
                Target::Link(Link::Author),
                Target::CheckNow,
                Target::Update,
                Target::Link(Link::Website),
                Target::Link(Link::Coffee),
                Target::Link(Link::Rectangle),
            ]
            .map(|t| (t, true))
        );
        assert!(layout.content.iter().any(|item| matches!(
            item,
            Item::Button {
                target: Target::Link(Link::Coffee),
                primary: false,
                ..
            }
        )));
        let lines: Vec<&Rect> = layout
            .content
            .iter()
            .filter_map(|item| match item {
                Item::Divider(r) => Some(r),
                _ => None,
            })
            .collect();
        assert_eq!(lines.len(), 2);
        for line in lines {
            assert_eq!((line.x, line.w), (PAGE_PADDING, 640.0 - 2.0 * PAGE_PADDING));
        }
        assert!(layout.content.iter().all(|item| !matches!(
            item,
            Item::Text { ink, .. } if *ink != Ink::Foreground
        )));
        assert!(!layout.content.iter().any(|item| matches!(
            item,
            Item::Text { text, .. } | Item::Link { text, .. } if text.contains("Slint")
        )));
    }

    #[test]
    fn hit_maps_window_points_through_the_scroll_offset() {
        let mut m = model();
        m.page = Page::General;
        let layout = lay(&m);
        let combo = layout.content_rect(Target::Language).expect("combo");
        let (x, y) = (combo.x + 5.0, combo.y + 5.0);
        assert_eq!(
            layout.hit(x, layout.viewport.y + y, 0.0),
            Some(Target::Language)
        );
        assert_eq!(
            layout.hit(x, layout.viewport.y + y - 30.0, 30.0),
            Some(Target::Language)
        );
        assert_eq!(
            layout.hit(20.0, 20.0, 0.0),
            Some(Target::Tab(Page::Shortcuts))
        );
        assert_eq!(layout.hit(-5.0, -5.0, 0.0), None);
        let locked = layout.content_rect(Target::Size(0)).expect("size");
        assert_eq!(
            layout.hit(locked.x + 1.0, layout.viewport.y + locked.y + 1.0, 0.0),
            None
        );
    }

    fn has_focus_ring(ops: &[Op<String>], palette: &Palette) -> bool {
        ops.iter().any(|op| match op {
            Op::Stroke { color, width, .. } => {
                *width == 2.0 && (*color == palette.focus_outer || *color == palette.accent_text)
            }
            _ => false,
        })
    }

    #[test]
    fn focus_rings_need_keyboard_cues() {
        let m = model();
        let layout = lay(&m);
        let palette = palette(Mode::Dark, false, None);
        let scroll = Scroll::default();
        let mut ui = Interaction {
            focus: Some(Target::Pill(0)),
            ..Interaction::default()
        };
        assert!(!has_focus_ring(
            &paint(&layout, &ui, &scroll, &palette, Snap::new(1.0)),
            &palette
        ));
        ui.focus_visible = true;
        assert!(has_focus_ring(
            &paint(&layout, &ui, &scroll, &palette, Snap::new(1.0)),
            &palette
        ));
    }

    #[test]
    fn paint_balances_clip_and_shift() {
        let mut m = model();
        m.page = Page::General;
        let layout = layout(&m, &mut FakeShaper, 480.0, 320.0, Snap::new(1.5));
        let scroll = Scroll {
            offset: 10.0,
            content: layout.content_height,
            viewport: layout.viewport.h,
        };
        let ops = paint(
            &layout,
            &Interaction::default(),
            &scroll,
            &palette(Mode::Light, false, None),
            Snap::new(1.5),
        );
        assert!(matches!(ops[0], Op::Clear(_)));
        let clips = ops.iter().filter(|op| matches!(op, Op::Clip(_))).count();
        let unclips = ops.iter().filter(|op| matches!(op, Op::Unclip)).count();
        assert_eq!(clips, 1);
        assert_eq!(unclips, 1);
        assert!(matches!(ops.last(), Some(Op::Unclip)));
        assert!(layout.content_height > layout.viewport.h);
    }
}
