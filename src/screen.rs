//! Placerar fönstret vid start så att det ligger helt inom skärmens användbara
//! yta (skärmen minus aktivitetsfältet), och krymper det om det inte får plats.

use eframe::egui::{self, Pos2, Rect, Vec2, ViewportCommand, pos2};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};

const MARGIN: f32 = 12.0;

/// Användbar yta (fysiska pixlar) för skärmen som innehåller punkten.
fn work_area_px(x: i32, y: i32) -> Option<Rect> {
    let mon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(mon, &mut info) }.ok().ok()?;
    let r = info.rcWork;
    Some(Rect::from_min_max(pos2(r.left as f32, r.top as f32), pos2(r.right as f32, r.bottom as f32)))
}

/// Centrerar fönstret inom användbar yta. Returnerar `true` när det är gjort
/// (fönstrets mått finns först efter första bildrutan).
pub fn center_in_work_area(ctx: &egui::Context) -> bool {
    let (outer, inner) = ctx.input(|i| (i.viewport().outer_rect, i.viewport().inner_rect));
    let (Some(outer), Some(inner)) = (outer, inner) else { return false };
    let ppp = ctx.pixels_per_point();
    let c = outer.center() * ppp;
    let Some(work_px) = work_area_px(c.x as i32, c.y as i32) else { return true };
    let work = Rect::from_min_max((work_px.min.to_vec2() / ppp).to_pos2(), (work_px.max.to_vec2() / ppp).to_pos2()).shrink(MARGIN);

    // Krymp om fönstret (inklusive titelrad och ram) inte ryms.
    let frame = outer.size() - inner.size();
    let size = outer.size().min(work.size());
    if size != outer.size() {
        ctx.send_viewport_cmd(ViewportCommand::InnerSize((size - frame).max(Vec2::splat(100.0))));
    }
    let pos: Pos2 = work.center() - size / 2.0;
    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
    true
}
