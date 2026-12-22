//! Platform independent pieces of the Settings window: geometry, pixel
//! snapping, scrolling and focus order. `view` builds the pages from these
//! and `palette` holds the colors; `settings` only measures text and draws.

pub mod model;
pub mod palette;
pub mod session;
pub mod view;

/// A rectangle in device independent pixels (DIPs, 1/96 inch).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn inset(&self, by: f32) -> Rect {
        Rect::new(
            self.x + by,
            self.y + by,
            self.w - 2.0 * by,
            self.h - 2.0 * by,
        )
    }

    pub fn offset(&self, dx: f32, dy: f32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w, self.h)
    }
}

/// Rounds DIP values to the physical pixel grid at a given scale (DPI / 96),
/// so edges stay sharp and gaps stay even, as Slint's `phx` unit did.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snap {
    pub scale: f32,
}

impl Snap {
    pub fn new(scale: f32) -> Snap {
        Snap {
            scale: if scale > 0.0 { scale } else { 1.0 },
        }
    }

    /// One physical pixel, in DIPs.
    pub fn hairline(&self) -> f32 {
        1.0 / self.scale
    }

    /// The nearest physical pixel boundary.
    pub fn round(&self, dip: f32) -> f32 {
        (dip * self.scale).round() / self.scale
    }

    /// A length rounded to an even number of physical pixels, so content
    /// centered in it lands on whole pixels.
    pub fn even(&self, dip: f32) -> f32 {
        2.0 * (dip * self.scale / 2.0).round() / self.scale
    }

    pub fn rect(&self, r: Rect) -> Rect {
        let x = self.round(r.x);
        let y = self.round(r.y);
        Rect::new(x, y, self.round(r.x + r.w) - x, self.round(r.y + r.h) - y)
    }
}

/// What a layout icon shows inside its frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconGlyph {
    /// The fraction of the work area the action fills.
    Area {
        fx: f32,
        fy: f32,
        fw: f32,
        fh: f32,
    },
    Center,
    Next,
    Previous,
    /// Two screens side by side.
    DisplayMode,
    /// An arrow going around clockwise.
    RotateNext,
    /// A screen on its stand, turned clockwise by this many degrees.
    Rotate(u32),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconShape {
    Fill(Rect),
    Chevron([(f32, f32); 3]),
    Pair([Rect; 2]),
    /// An open circle and the arrowhead at its end.
    Turn {
        arc: [(f32, f32); TURN_POINTS],
        head: [(f32, f32); 3],
    },
}

/// Enough points for the small circle to look round at every scale.
const TURN_POINTS: usize = 25;

/// A layout icon in whole physical pixels: a 28x20 DIP frame with the glyph
/// inset from it by the same gap on every side at any scale.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct IconGeometry {
    pub w: f32,
    pub h: f32,
    pub stroke: f32,
    pub radius: f32,
    pub glyph_radius: f32,
    pub shape: IconShape,
}

pub fn layout_icon(glyph: IconGlyph, scale: f32) -> IconGeometry {
    let even = |v: f32| 2.0 * (v / 2.0).round();
    let w = even(28.0 * scale);
    let h = even(20.0 * scale);
    let stroke = (1.25 * scale).round().max(1.0);
    let inset = stroke + (1.5 * scale).round().max(1.0);
    let cw = w - 2.0 * inset;
    let ch = h - 2.0 * inset;
    let shape = match glyph {
        IconGlyph::Area { fx, fy, fw, fh } => IconShape::Fill(Rect::new(
            inset + cw * fx,
            inset + ch * fy,
            cw * fw,
            ch * fh,
        )),
        IconGlyph::Center => {
            let cw2 = even(cw / 2.0);
            let ch2 = even(ch / 2.0);
            IconShape::Fill(Rect::new(
                inset + (cw - cw2) / 2.0,
                inset + (ch - ch2) / 2.0,
                cw2,
                ch2,
            ))
        }
        IconGlyph::Next | IconGlyph::Previous => {
            let chevron_w = 2.0 * (ch * 0.18).round();
            let chevron_h = 2.0 * chevron_w;
            let x = inset + (cw - chevron_w) / 2.0;
            let y = inset + (ch - chevron_h) / 2.0;
            let (tip, tail) = if glyph == IconGlyph::Next {
                (x + chevron_w, x)
            } else {
                (x, x + chevron_w)
            };
            IconShape::Chevron([(tail, y), (tip, y + chevron_h / 2.0), (tail, y + chevron_h)])
        }
        IconGlyph::DisplayMode => {
            let screen_w = even(cw * 0.36);
            let screen_h = even(ch * 0.43);
            let gap = even(cw * 0.1).max(2.0);
            let x = inset + (cw - 2.0 * screen_w - gap) / 2.0;
            let y = inset + (ch - screen_h) / 2.0;
            IconShape::Pair([
                Rect::new(x, y, screen_w, screen_h),
                Rect::new(x + screen_w + gap, y, screen_w, screen_h),
            ])
        }
        IconGlyph::RotateNext => {
            let (cx, cy) = (w / 2.0, h / 2.0);
            let radius = ch * 0.4;
            // Angles grow clockwise, since y points down. The arc ends at the
            // upper right, heading down and right.
            let (start, end) = (10f32.to_radians(), 315f32.to_radians());
            let at = |angle: f32, r: f32| (cx + r * angle.cos(), cy + r * angle.sin());
            let arc = std::array::from_fn(|i| {
                let part = i as f32 / (TURN_POINTS - 1) as f32;
                at(start + (end - start) * part, radius)
            });
            let tip = at(end, radius);
            let arm = radius * 0.7;
            // An upright, level arrowhead: straight up and straight left.
            let head = [(tip.0, tip.1 - arm), tip, (tip.0 - arm, tip.1)];
            IconShape::Turn { arc, head }
        }
        IconGlyph::Rotate(degrees) => {
            let long = even(ch * 0.86);
            let short = even(ch * 0.57);
            let stand = even(ch * 0.43);
            let gap = even(ch * 0.14).max(2.0);
            // The screen and its stand as one box, standing up or on a side.
            let deep = short + 2.0 * gap;
            let upright = degrees.is_multiple_of(180);
            let (bw, bh) = if upright { (long, deep) } else { (deep, long) };
            let (x, y) = ((w - bw) / 2.0, (h - bh) / 2.0);
            let along = (long - stand) / 2.0;
            // Turned clockwise, the stand goes from the bottom to the left,
            // the top and the right.
            IconShape::Pair(match degrees {
                90 => [
                    Rect::new(x + 2.0 * gap, y, short, long),
                    Rect::new(x, y + along, gap, stand),
                ],
                180 => [
                    Rect::new(x, y + 2.0 * gap, long, short),
                    Rect::new(x + along, y, stand, gap),
                ],
                270 => [
                    Rect::new(x, y, short, long),
                    Rect::new(x + short + gap, y + along, gap, stand),
                ],
                _ => [
                    Rect::new(x, y, long, short),
                    Rect::new(x + along, y + short + gap, stand, gap),
                ],
            })
        }
    };
    IconGeometry {
        w,
        h,
        stroke,
        radius: (4.0 * scale).round(),
        glyph_radius: (1.5 * scale).round().max(1.0),
        shape,
    }
}

const SCROLLBAR_WIDTH: f32 = 14.0;
const SCROLLBAR_END_GAP: f32 = 16.0;
const THUMB_MIN: f32 = 16.0;

/// A vertical scroll position. `offset` runs from 0 to `max()`.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Scroll {
    pub offset: f32,
    pub content: f32,
    pub viewport: f32,
}

impl Scroll {
    pub fn max(&self) -> f32 {
        let hidden = self.content - self.viewport;
        // Less than any pixel is a rounding error, not something to scroll to.
        if hidden > 0.01 { hidden } else { 0.0 }
    }

    pub fn scrollable(&self) -> bool {
        self.max() > 0.0
    }

    pub fn clamp(&mut self) {
        self.offset = self.offset.clamp(0.0, self.max());
    }

    /// Scrolls the least distance that shows `top..bottom` (content
    /// coordinates) with `margin` around it.
    pub fn reveal(&mut self, top: f32, bottom: f32, margin: f32) {
        if top - margin < self.offset {
            self.offset = top - margin;
        } else if bottom + margin > self.offset + self.viewport {
            self.offset = bottom + margin - self.viewport;
        }
        self.clamp();
    }

    /// The strip along the right edge of `viewport` that reacts to the mouse.
    pub fn bar(&self, viewport: Rect) -> Option<Rect> {
        self.scrollable().then(|| {
            Rect::new(
                viewport.right() - SCROLLBAR_WIDTH,
                viewport.y,
                SCROLLBAR_WIDTH,
                viewport.h,
            )
        })
    }

    fn track(&self, bar: &Rect) -> f32 {
        (bar.h - 2.0 * SCROLLBAR_END_GAP).max(0.0)
    }

    fn thumb_len(&self, bar: &Rect) -> f32 {
        let proportional = self.track(bar) * self.viewport / self.content.max(1.0);
        proportional.max(THUMB_MIN.min(bar.h))
    }

    /// The thumb, 2 DIPs wide at rest and 6 while the bar is hovered.
    pub fn thumb(&self, viewport: Rect, wide: bool) -> Option<Rect> {
        let bar = self.bar(viewport)?;
        let len = self.thumb_len(&bar);
        let room = (self.track(&bar) - len).max(0.0);
        let width = if wide { 6.0 } else { 2.0 };
        let y = bar.y + SCROLLBAR_END_GAP + room * (self.offset / self.max());
        Some(Rect::new(bar.right() - 4.0 - width, y, width, len))
    }

    /// The offset after dragging the thumb by `dy` from where it was when
    /// the drag started at `start_offset`.
    pub fn drag(&self, viewport: Rect, start_offset: f32, dy: f32) -> f32 {
        let Some(bar) = self.bar(viewport) else {
            return 0.0;
        };
        let room = self.track(&bar) - self.thumb_len(&bar);
        if room <= 0.0 {
            return start_offset;
        }
        (start_offset + dy * self.max() / room).clamp(0.0, self.max())
    }
}

/// The next (or previous) enabled entry after `current`, wrapping around.
/// With nothing focused, Tab starts at the first entry and Shift+Tab at the
/// last.
pub fn focus_step<T: Copy + PartialEq>(
    order: &[(T, bool)],
    current: Option<T>,
    backwards: bool,
) -> Option<T> {
    let enabled: Vec<T> = order
        .iter()
        .filter(|(_, on)| *on)
        .map(|(t, _)| *t)
        .collect();
    if enabled.is_empty() {
        return None;
    }
    let len = enabled.len();
    let position = current.and_then(|c| enabled.iter().position(|t| *t == c));
    let next = match (position, backwards) {
        (None, false) => 0,
        (None, true) => len - 1,
        (Some(i), false) => (i + 1) % len,
        (Some(i), true) => (i + len - 1) % len,
    };
    Some(enabled[next])
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: [f32; 6] = [1.0, 1.25, 1.5, 1.75, 2.0, 2.5];

    fn is_whole(v: f32) -> bool {
        (v - v.round()).abs() < 1e-4
    }

    fn fill(geometry: &IconGeometry) -> Rect {
        match geometry.shape {
            IconShape::Fill(r) => r,
            _ => panic!("expected a fill"),
        }
    }

    #[test]
    fn icon_frames_are_even_and_area_gaps_equal_at_every_scale() {
        for scale in SCALES {
            let full = layout_icon(
                IconGlyph::Area {
                    fx: 0.0,
                    fy: 0.0,
                    fw: 1.0,
                    fh: 1.0,
                },
                scale,
            );
            assert_eq!(full.w % 2.0, 0.0, "scale {scale}");
            assert_eq!(full.h % 2.0, 0.0, "scale {scale}");
            let r = fill(&full);
            let left = r.x;
            let top = r.y;
            let right = full.w - r.right();
            let bottom = full.h - r.bottom();
            assert!(left > full.stroke, "scale {scale}");
            assert_eq!(left, top, "scale {scale}");
            assert_eq!(left, right, "scale {scale}");
            assert_eq!(left, bottom, "scale {scale}");
        }
    }

    #[test]
    fn icon_halves_and_quarters_meet_on_whole_pixels() {
        for scale in SCALES {
            for (fx, fy, fw, fh) in [
                (0.0, 0.0, 0.5, 1.0),
                (0.5, 0.0, 0.5, 1.0),
                (0.0, 0.5, 1.0, 0.5),
                (0.5, 0.5, 0.5, 0.5),
            ] {
                let r = fill(&layout_icon(IconGlyph::Area { fx, fy, fw, fh }, scale));
                for v in [r.x, r.y, r.w, r.h] {
                    assert!(is_whole(v), "scale {scale}: {r:?}");
                }
            }
        }
    }

    #[test]
    fn centered_icon_glyph_is_centered_on_whole_pixels() {
        for scale in SCALES {
            let g = layout_icon(IconGlyph::Center, scale);
            let r = fill(&g);
            assert!(is_whole(r.x) && is_whole(r.y), "scale {scale}");
            assert_eq!(r.x, g.w - r.right(), "scale {scale}");
            assert_eq!(r.y, g.h - r.bottom(), "scale {scale}");
        }
    }

    #[test]
    fn chevrons_point_the_right_way() {
        let IconShape::Chevron(next) = layout_icon(IconGlyph::Next, 1.0).shape else {
            panic!("expected a chevron");
        };
        let IconShape::Chevron(prev) = layout_icon(IconGlyph::Previous, 1.0).shape else {
            panic!("expected a chevron");
        };
        assert!(next[1].0 > next[0].0);
        assert!(prev[1].0 < prev[0].0);
        assert_eq!(next[0].1 + next[2].1, 2.0 * next[1].1);
    }

    #[test]
    fn display_mode_icon_is_two_equal_screens_centered_on_whole_pixels() {
        for scale in SCALES {
            let g = layout_icon(IconGlyph::DisplayMode, scale);
            let IconShape::Pair([left, right]) = g.shape else {
                panic!("expected two screens");
            };
            for v in [left.x, left.y, left.w, left.h, right.x, right.w] {
                assert!(is_whole(v), "scale {scale}: {left:?} {right:?}");
            }
            assert_eq!((left.w, left.h, left.y), (right.w, right.h, right.y));
            assert!(left.w > left.h, "scale {scale}: screens are landscape");
            assert!(right.x > left.right(), "scale {scale}: a gap between");
            assert_eq!(left.x, g.w - right.right(), "scale {scale}");
            assert_eq!(left.y, g.h - left.bottom(), "scale {scale}");
            assert!(left.x > g.stroke, "scale {scale}");
        }
    }

    #[test]
    fn rotate_icons_turn_the_stand_clockwise_inside_the_frame() {
        for scale in SCALES {
            for degrees in [0, 90, 180, 270] {
                let g = layout_icon(IconGlyph::Rotate(degrees), scale);
                let IconShape::Pair([screen, stand]) = g.shape else {
                    panic!("expected a screen and its stand");
                };
                let place = format!("scale {scale}, {degrees}: {screen:?} {stand:?}");
                for r in [screen, stand] {
                    for v in [r.x, r.y, r.w, r.h] {
                        assert!(is_whole(v), "{place}");
                    }
                    assert!(r.x > g.stroke && r.right() < g.w - g.stroke, "{place}");
                    assert!(r.y > g.stroke && r.bottom() < g.h - g.stroke, "{place}");
                }
                assert_eq!(screen.w > screen.h, degrees % 180 == 0, "{place}");
                let side = match degrees {
                    0 => stand.y > screen.bottom(),
                    90 => stand.right() < screen.x,
                    180 => stand.bottom() < screen.y,
                    _ => stand.x > screen.right(),
                };
                assert!(side, "{place}");
            }
        }
    }

    #[test]
    fn the_rotate_arrow_goes_clockwise_inside_the_frame() {
        for scale in SCALES {
            let g = layout_icon(IconGlyph::RotateNext, scale);
            let IconShape::Turn { arc, head } = g.shape else {
                panic!("expected an arrow");
            };
            for &(x, y) in arc.iter().chain(&head) {
                assert!(x > g.stroke && x < g.w - g.stroke, "scale {scale}: x {x}");
                assert!(y > g.stroke && y < g.h - g.stroke, "scale {scale}: y {y}");
            }
            // From the right it first goes down, which is clockwise.
            assert!(arc[1].1 > arc[0].1, "scale {scale}");
            assert_eq!(head[1], arc[TURN_POINTS - 1], "scale {scale}");
        }
    }

    #[test]
    fn snap_rounds_to_physical_pixels() {
        let snap = Snap::new(1.5);
        assert_eq!(snap.hairline(), 1.0 / 1.5);
        assert!(is_whole(snap.round(10.3) * 1.5));
        assert_eq!(snap.even(36.0) * 1.5, 54.0);
        assert_eq!(Snap::new(1.25).even(36.0) * 1.25, 46.0);
        assert_eq!(Snap::new(0.0).scale, 1.0);
    }

    fn scroll() -> Scroll {
        Scroll {
            offset: 0.0,
            content: 1000.0,
            viewport: 250.0,
        }
    }

    #[test]
    fn scroll_clamps_and_reveals() {
        let mut s = scroll();
        s.offset = -50.0;
        s.clamp();
        assert_eq!(s.offset, 0.0);
        s.offset = 5000.0;
        s.clamp();
        assert_eq!(s.offset, 750.0);
        s.reveal(100.0, 120.0, 8.0);
        assert_eq!(s.offset, 92.0);
        s.reveal(500.0, 520.0, 8.0);
        assert_eq!(s.offset, 278.0);
        s.reveal(300.0, 320.0, 8.0);
        assert_eq!(s.offset, 278.0);
        let mut short = Scroll {
            offset: 30.0,
            content: 100.0,
            viewport: 250.0,
        };
        short.clamp();
        assert_eq!(short.offset, 0.0);
        assert!(short.bar(Rect::new(0.0, 0.0, 400.0, 250.0)).is_none());
    }

    #[test]
    fn thumb_tracks_offset_and_drag_round_trips() {
        let viewport = Rect::new(0.0, 41.0, 400.0, 250.0);
        let mut s = scroll();
        let top = s.thumb(viewport, false).expect("scrollable");
        assert_eq!(top.y, 41.0 + 16.0);
        assert_eq!(top.right(), 396.0);
        assert_eq!(top.w, 2.0);
        assert_eq!(s.thumb(viewport, true).expect("scrollable").w, 6.0);
        s.offset = s.max();
        let bottom = s.thumb(viewport, false).expect("scrollable");
        assert!((bottom.bottom() - (viewport.bottom() - 16.0)).abs() < 1e-3);

        s.offset = 0.0;
        let dy = bottom.y - top.y;
        assert!((s.drag(viewport, 0.0, dy) - s.max()).abs() < 1e-3);
        assert_eq!(s.drag(viewport, 0.0, -40.0), 0.0);
        let half = s.drag(viewport, 0.0, dy / 2.0);
        assert!((half - s.max() / 2.0).abs() < 1e-3);
    }

    #[test]
    fn focus_step_wraps_and_skips_disabled() {
        let order = [(1, true), (2, false), (3, true), (4, true)];
        assert_eq!(focus_step(&order, None, false), Some(1));
        assert_eq!(focus_step(&order, None, true), Some(4));
        assert_eq!(focus_step(&order, Some(1), false), Some(3));
        assert_eq!(focus_step(&order, Some(4), false), Some(1));
        assert_eq!(focus_step(&order, Some(1), true), Some(4));
        assert_eq!(focus_step(&order, Some(2), false), Some(1));
        assert_eq!(focus_step::<i32>(&[(1, false)], None, false), None);
    }

    #[test]
    fn rect_helpers() {
        let r = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert!(r.contains(10.0, 20.0));
        assert!(!r.contains(40.0, 20.0));
        assert_eq!(r.inset(1.0), Rect::new(11.0, 21.0, 28.0, 38.0));
        assert_eq!(r.offset(1.0, -2.0), Rect::new(11.0, 18.0, 30.0, 40.0));
    }
}
