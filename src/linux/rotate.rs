//! Turns a screen through RandR. X11 leaves the rest of the layout to the
//! client: the X screen has to be resized to hold every monitor, and the
//! monitors beside the turned one have to make room.

use x11rb::connection::Connection;
use x11rb::protocol::randr::{self, ConnectionExt as _, Rotation, SetConfig};
use x11rb::protocol::xproto::ConnectionExt as _;
use x11rb::{CURRENT_TIME, NONE};

use super::x11;
use crate::layout::{self, Action, Rect};

const ANGLES: [(Rotation, u32); 4] = [
    (Rotation::ROTATE0, 0),
    (Rotation::ROTATE90, 90),
    (Rotation::ROTATE180, 180),
    (Rotation::ROTATE270, 270),
];

/// A monitor that shows something: RandR's CRTC, how it is set up now, and
/// where it is on the X screen.
struct Lit {
    crtc: randr::Crtc,
    info: randr::GetCrtcInfoReply,
    rect: Rect,
}

/// RandR turns the picture counterclockwise, which is right for a monitor
/// that stands turned clockwise by the same angle, so its angles are the
/// ones `Action::rotation_after` uses.
fn angle_of(rotation: Rotation) -> u32 {
    let bits = u16::from(rotation);
    ANGLES
        .iter()
        .find(|(angle, _)| bits & u16::from(*angle) != 0)
        .map_or(0, |(_, degrees)| *degrees)
}

/// `rotation` turned to `degrees`, mirrored as it was before.
fn rotation_at(rotation: Rotation, degrees: u32) -> Rotation {
    let mirrored = u16::from(Rotation::REFLECT_X) | u16::from(Rotation::REFLECT_Y);
    let angle = ANGLES
        .iter()
        .find(|(_, at)| *at == degrees)
        .map_or(Rotation::ROTATE0, |(angle, _)| *angle);
    Rotation::from(u16::from(angle) | (u16::from(rotation) & mirrored))
}

/// The size of an X screen that holds every monitor.
fn screen_size(monitors: &[Rect]) -> (i32, i32) {
    let right = monitors.iter().map(Rect::right).max().unwrap_or(1);
    let bottom = monitors.iter().map(Rect::bottom).max().unwrap_or(1);
    (right.max(1), bottom.max(1))
}

pub fn turn_screen_under_pointer(action: Action) -> bool {
    turn(action).is_some()
}

fn turn(action: Action) -> Option<()> {
    let shared = x11::shared();
    let conn = &shared.conn;
    let pointer = conn.query_pointer(shared.root).ok()?.reply().ok()?;
    let pointer = (i32::from(pointer.root_x), i32::from(pointer.root_y));
    let resources = conn
        .randr_get_screen_resources_current(shared.root)
        .ok()?
        .reply()
        .ok()?;
    let lit: Vec<Lit> = resources
        .crtcs
        .iter()
        .filter_map(|&crtc| {
            let info = conn
                .randr_get_crtc_info(crtc, resources.config_timestamp)
                .ok()?
                .reply()
                .ok()?;
            let rect = Rect::new(
                i32::from(info.x),
                i32::from(info.y),
                i32::from(info.width),
                i32::from(info.height),
            );
            (info.mode != NONE && !info.outputs.is_empty()).then_some(Lit { crtc, info, rect })
        })
        .collect();
    let index = lit.iter().position(|screen| {
        let r = screen.rect;
        (r.x..r.right()).contains(&pointer.0) && (r.y..r.bottom()).contains(&pointer.1)
    })?;

    let info = &lit[index].info;
    let from = angle_of(info.rotation);
    let to = action.rotation_after(from)?;
    if to == from {
        return Some(());
    }
    let rotation = rotation_at(info.rotation, to);
    if u16::from(info.rotations) & u16::from(rotation) != u16::from(rotation) {
        return None;
    }
    let (w, h) = layout::turned_size(u32::from(info.width), u32::from(info.height), from, to);
    let before: Vec<Rect> = lit.iter().map(|screen| screen.rect).collect();
    let after = layout::make_room(&before, index, w as i32, h as i32);
    let limits = conn
        .randr_get_screen_size_range(shared.root)
        .ok()?
        .reply()
        .ok()?;
    let (screen_w, screen_h) = screen_size(&after);
    if screen_w > i32::from(limits.max_width) || screen_h > i32::from(limits.max_height) {
        return None;
    }

    let mut rotations: Vec<Rotation> = lit.iter().map(|screen| screen.info.rotation).collect();
    let old_rotations = rotations.clone();
    rotations[index] = rotation;
    let changed: Vec<usize> = (0..lit.len())
        .filter(|&i| i == index || after[i] != before[i])
        .collect();

    // Grabbed, so nothing draws or lays windows out for the steps between.
    let _ = conn.grab_server();
    let config = resources.config_timestamp;
    let turned = arrange(&lit, &changed, &after, &rotations, config);
    if turned.is_none() {
        let _ = arrange(&lit, &changed, &before, &old_rotations, config);
    }
    let _ = conn.ungrab_server();
    let _ = conn.flush();
    turned?;

    // The next press turns the screen under the pointer, so it must not end
    // up on the one beside it.
    let (x, y) = layout::carry_point(pointer, before[index], after[index]);
    let _ = conn.warp_pointer(NONE, shared.root, 0, 0, 0, 0, x as i16, y as i16);
    let _ = conn.flush();
    Some(())
}

/// Puts the `changed` monitors at `rects`. They go dark first: a monitor
/// can't reach past the X screen, neither before nor after its new size.
fn arrange(
    lit: &[Lit],
    changed: &[usize],
    rects: &[Rect],
    rotations: &[Rotation],
    config: u32,
) -> Option<()> {
    let shared = x11::shared();
    let conn = &shared.conn;
    let set = |i: usize, x: i32, y: i32, mode: randr::Mode, rotation, outputs: &[randr::Output]| {
        let reply = conn
            .randr_set_crtc_config(
                lit[i].crtc,
                CURRENT_TIME,
                config,
                x as i16,
                y as i16,
                mode,
                rotation,
                outputs,
            )
            .ok()?
            .reply()
            .ok()?;
        (reply.status == SetConfig::SUCCESS).then_some(())
    };
    for &i in changed {
        set(i, 0, 0, NONE, Rotation::ROTATE0, &[])?;
    }

    let (w, h) = screen_size(rects);
    // The same pixels per millimeter as before, which some apps scale by.
    let root = &conn.setup().roots[shared.screen];
    let mm = |px: i32, mm: u16, of: u16| (px as u32 * u32::from(mm) / u32::from(of.max(1))).max(1);
    conn.randr_set_screen_size(
        shared.root,
        w as u16,
        h as u16,
        mm(w, root.width_in_millimeters, root.width_in_pixels),
        mm(h, root.height_in_millimeters, root.height_in_pixels),
    )
    .ok()?
    .check()
    .ok()?;

    for &i in changed {
        let info = &lit[i].info;
        set(
            i,
            rects[i].x,
            rects[i].y,
            info.mode,
            rotations[i],
            &info.outputs,
        )?;
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn angles_go_to_randr_and_back() {
        for (rotation, degrees) in ANGLES {
            assert_eq!(angle_of(rotation), degrees);
            assert_eq!(rotation_at(Rotation::ROTATE0, degrees), rotation);
        }
    }

    #[test]
    fn a_mirrored_screen_stays_mirrored() {
        let mirrored =
            Rotation::from(u16::from(Rotation::ROTATE90) | u16::from(Rotation::REFLECT_X));
        assert_eq!(angle_of(mirrored), 90);
        let turned = rotation_at(mirrored, 180);
        assert_eq!(
            u16::from(turned),
            u16::from(Rotation::ROTATE180) | u16::from(Rotation::REFLECT_X)
        );
    }

    #[test]
    fn the_screen_holds_every_monitor() {
        let monitors = [Rect::new(0, 0, 1080, 1920), Rect::new(1080, 0, 1280, 1024)];
        assert_eq!(screen_size(&monitors), (2360, 1920));
        assert_eq!(screen_size(&[]), (1, 1));
    }
}
