use crate::terminal::{DockStatus, ProjectRunState};
use image::{ImageFormat, RgbaImage};
use std::collections::HashMap;
use std::io::Cursor;
use std::sync::OnceLock;

const APP_ICON_PNG: &[u8] = include_bytes!("../../assets/app-icon.png");

const OBSIDIAN: [f32; 3] = [11.0, 13.0, 19.0];
const WAITING_PULSE_PHASES: [f32; 4] = [0.0, 0.5, 1.0, 0.5];

pub fn render_dock_icon_rgba(status: DockStatus) -> Option<RgbaImage> {
    render_dock_icon_rgba_phase(status, 0.0)
}

pub fn render_dock_icon_rgba_phase(status: DockStatus, pulse: f32) -> Option<RgbaImage> {
    let mut img = image::load_from_memory_with_format(APP_ICON_PNG, ImageFormat::Png)
        .ok()?
        .into_rgba8();
    if status == DockStatus::None {
        return Some(img);
    }

    let p = pulse.clamp(0.0, 1.0);
    let (w, h) = img.dimensions();
    let s = w.min(h) as f32 / 256.0;
    let cx = w as f32 * 0.805;
    let cy = h as f32 * 0.195;
    let outer_r = if status == DockStatus::Waiting {
        (43.5 + p * 3.0) * s
    } else {
        44.0 * s
    };
    let inner_r = if status == DockStatus::Waiting {
        (36.0 + p * 2.5) * s
    } else {
        36.5 * s
    };
    let halo_r = outer_r + (6.0 + p * 10.0) * s;

    let x0 = (cx - halo_r - 6.0 * s).floor().max(0.0) as u32;
    let y0 = (cy - halo_r - 6.0 * s).floor().max(0.0) as u32;
    let x1 = (cx + halo_r + 6.0 * s).ceil().min(w as f32) as u32;
    let y1 = (cy + halo_r + 6.0 * s).ceil().min(h as f32) as u32;

    for y in y0..y1 {
        for x in x0..x1 {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let dx = px - cx;
            let dy = py - cy;
            let dist = (dx * dx + dy * dy).sqrt();
            let px_out = &mut img.get_pixel_mut(x, y).0;

            if status == DockStatus::Waiting && dist > outer_r - 1.0 && dist < halo_r {
                let falloff = (1.0 - (dist - outer_r) / (halo_r - outer_r)).clamp(0.0, 1.0);
                let glow_a = falloff * falloff * (0.28 + p * 0.55);
                blend_over(px_out, [255.0, 92.0, 138.0], glow_a);
            }

            // Soft drop shadow beneath the badge for separation from the squircle edge.
            let sdist = (dx * dx + (dy - 3.0 * s).powi(2)).sqrt();
            let shadow_a = (1.0 - (sdist - outer_r) / (7.0 * s)).clamp(0.0, 1.0);
            if shadow_a > 0.0 && dist > outer_r - 1.0 {
                blend_over(px_out, [0.0, 0.0, 0.0], shadow_a * shadow_a * 0.48);
            }

            let outer_a = (0.5 - (dist - outer_r)).clamp(0.0, 1.0);
            if outer_a <= 0.0 {
                continue;
            }
            blend_over(px_out, OBSIDIAN, outer_a);

            let inner_a = (0.5 - (dist - inner_r)).clamp(0.0, 1.0);
            if inner_a > 0.0 {
                let t = ((dy + inner_r) / (2.0 * inner_r)).clamp(0.0, 1.0);
                let fill = match status {
                    DockStatus::Running => lerp_rgb([252.0, 206.0, 96.0], [234.0, 158.0, 34.0], t),
                    DockStatus::Waiting => {
                        let base = lerp_rgb([255.0, 118.0, 152.0], [225.0, 56.0, 108.0], t);
                        lerp_rgb(base, [255.0, 198.0, 214.0], p * 0.28)
                    }
                    DockStatus::AllDone => lerp_rgb([82.0, 232.0, 210.0], [28.0, 186.0, 168.0], t),
                    DockStatus::None => unreachable!(),
                };
                blend_over(px_out, fill, inner_a);

                // Subtle top specular rim matching the Obsidian Atlas glass style.
                let rim = (1.0 - ((dist - (inner_r - 1.6 * s)).abs()) / (1.3 * s)).clamp(0.0, 1.0);
                let top_weight = (-dy / inner_r).clamp(0.0, 1.0);
                blend_over(px_out, [255.0, 255.0, 255.0], rim * top_weight * 0.35);

                let glyph_d = match status {
                    DockStatus::Running => sd_rounded_triangle(
                        (dx, dy),
                        (-10.0 * s, -14.5 * s),
                        (-10.0 * s, 14.5 * s),
                        (15.0 * s, 0.0),
                        3.0 * s,
                    ),
                    DockStatus::Waiting => {
                        let bar = sd_segment((dx, dy), (0.0, -15.5 * s), (0.0, 2.5 * s)) - 4.6 * s;
                        let dot = (dx * dx + (dy - 14.5 * s).powi(2)).sqrt() - 4.8 * s;
                        bar.min(dot)
                    }
                    DockStatus::AllDone => {
                        let d1 = sd_segment((dx, dy), (-15.0 * s, 1.0 * s), (-4.5 * s, 12.0 * s));
                        let d2 = sd_segment((dx, dy), (-4.5 * s, 12.0 * s), (16.5 * s, -11.5 * s));
                        d1.min(d2) - 4.8 * s
                    }
                    DockStatus::None => unreachable!(),
                };
                let glyph_a = (0.5 - glyph_d).clamp(0.0, 1.0);
                blend_over(px_out, OBSIDIAN, glyph_a);
            }
        }
    }

    Some(img)
}

fn encode_rgba_png(img: &RgbaImage) -> Option<Vec<u8>> {
    let mut buf = Cursor::new(Vec::new());
    img.write_to(&mut buf, ImageFormat::Png).ok()?;
    Some(buf.into_inner())
}

pub fn render_dock_icon_png(status: DockStatus) -> Option<Vec<u8>> {
    if status == DockStatus::None {
        return Some(APP_ICON_PNG.to_vec());
    }
    let img = render_dock_icon_rgba(status)?;
    encode_rgba_png(&img)
}

fn waiting_dock_frame_png(frame_idx: usize) -> Option<&'static [u8]> {
    static CACHE: OnceLock<[Option<Vec<u8>>; 4]> = OnceLock::new();
    let frames = CACHE.get_or_init(|| {
        std::array::from_fn(|i| {
            let img = render_dock_icon_rgba_phase(DockStatus::Waiting, WAITING_PULSE_PHASES[i])?;
            encode_rgba_png(&img)
        })
    });
    frames[frame_idx % frames.len()].as_deref()
}

pub fn apply_dock_status(status: DockStatus) {
    apply_dock_status_frame(status, 0);
}

#[cfg(target_os = "macos")]
pub fn apply_dock_status_frame(status: DockStatus, frame_idx: usize) {
    use objc2::AnyThread;
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::{MainThreadMarker, NSData};

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let owned;
    let png: &[u8] = if status == DockStatus::Waiting {
        let Some(cached) = waiting_dock_frame_png(frame_idx) else {
            return;
        };
        cached
    } else {
        let Some(bytes) = render_dock_icon_png(status) else {
            return;
        };
        owned = bytes;
        &owned
    };
    let data = NSData::with_bytes(png);
    let Some(img) = NSImage::initWithData(NSImage::alloc(), &data) else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    unsafe {
        app.setApplicationIconImage(Some(&img));
    }
}

#[cfg(not(target_os = "macos"))]
pub fn apply_dock_status_frame(_status: DockStatus, _frame_idx: usize) {}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AttentionEvents {
    pub finished_done: Vec<i64>,
    pub started_waiting: Vec<i64>,
}

pub fn collect_attention_events(
    prev: &mut HashMap<i64, ProjectRunState>,
    current: impl IntoIterator<Item = (i64, ProjectRunState)>,
) -> AttentionEvents {
    let mut next = HashMap::new();
    let mut events = AttentionEvents::default();
    for (project_id, state) in current {
        let before = prev.get(&project_id).copied();
        if state == ProjectRunState::Done && before == Some(ProjectRunState::Running) {
            events.finished_done.push(project_id);
        }
        if state == ProjectRunState::Waiting && before != Some(ProjectRunState::Waiting) {
            events.started_waiting.push(project_id);
        }
        next.insert(project_id, state);
    }
    *prev = next;
    events
}

pub fn finished_running_projects(
    prev: &mut HashMap<i64, ProjectRunState>,
    current: impl IntoIterator<Item = (i64, ProjectRunState)>,
) -> Vec<i64> {
    collect_attention_events(prev, current).finished_done
}

pub fn any_project_finished_running(
    prev: &mut HashMap<i64, ProjectRunState>,
    current: impl IntoIterator<Item = (i64, ProjectRunState)>,
) -> bool {
    !finished_running_projects(prev, current).is_empty()
}

#[cfg(target_os = "macos")]
pub fn request_dock_attention_critical() {
    use objc2_app_kit::{NSApplication, NSRequestUserAttentionType};
    use objc2_foundation::MainThreadMarker;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let app = NSApplication::sharedApplication(mtm);
    let _ = app.requestUserAttention(NSRequestUserAttentionType::CriticalRequest);
}

#[cfg(not(target_os = "macos"))]
pub fn request_dock_attention_critical() {}

fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn blend_over(dst: &mut [u8; 4], src: [f32; 3], src_a: f32) {
    let sa = src_a.clamp(0.0, 1.0);
    if sa <= 0.001 {
        return;
    }
    let da = dst[3] as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.001 {
        *dst = [0, 0, 0, 0];
        return;
    }
    for i in 0..3 {
        let dc = dst[i] as f32;
        dst[i] = ((src[i] * sa + dc * da * (1.0 - sa)) / out_a)
            .round()
            .clamp(0.0, 255.0) as u8;
    }
    dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
}

fn sd_segment(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let pa = (p.0 - a.0, p.1 - a.1);
    let ba = (b.0 - a.0, b.1 - a.1);
    let denom = ba.0 * ba.0 + ba.1 * ba.1;
    let h = if denom > 0.0 {
        ((pa.0 * ba.0 + pa.1 * ba.1) / denom).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = pa.0 - ba.0 * h;
    let dy = pa.1 - ba.1 * h;
    (dx * dx + dy * dy).sqrt()
}

fn sd_rounded_triangle(
    p: (f32, f32),
    a: (f32, f32),
    b: (f32, f32),
    c: (f32, f32),
    radius: f32,
) -> f32 {
    let d_edge = sd_segment(p, a, b)
        .min(sd_segment(p, b, c))
        .min(sd_segment(p, c, a));
    let cross = |u: (f32, f32), v: (f32, f32), q: (f32, f32)| {
        (v.0 - u.0) * (q.1 - u.1) - (v.1 - u.1) * (q.0 - u.0)
    };
    let c1 = cross(a, b, p);
    let c2 = cross(b, c, p);
    let c3 = cross(c, a, p);
    let inside = (c1 >= 0.0 && c2 >= 0.0 && c3 >= 0.0) || (c1 <= 0.0 && c2 <= 0.0 && c3 <= 0.0);
    (if inside { -d_edge } else { d_edge }) - radius
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dock_icon_renders_distinct_running_and_done_badges() {
        let base = render_dock_icon_rgba(DockStatus::None).unwrap();
        let running = render_dock_icon_rgba(DockStatus::Running).unwrap();
        let done = render_dock_icon_rgba(DockStatus::AllDone).unwrap();
        assert_eq!(base.dimensions(), running.dimensions());
        assert_eq!(base.dimensions(), done.dimensions());

        // Upper-right badge fill sample (above the centered play/check glyph).
        let run_px = running.get_pixel(206, 26).0;
        let done_px = done.get_pixel(206, 26).0;
        assert!(
            run_px[0] > 200 && run_px[1] > 150 && run_px[2] < 120,
            "expected amber Running badge, got {run_px:?}"
        );
        assert!(
            done_px[0] < 110 && done_px[1] > 180 && done_px[2] > 160,
            "expected teal AllDone badge, got {done_px:?}"
        );

        // Center glyph stroke stays dark obsidian for contrast at small Dock sizes.
        let run_glyph = running.get_pixel(206, 50).0;
        let done_glyph = done.get_pixel(206, 58).0;
        assert!(run_glyph[0] < 40 && run_glyph[1] < 40 && run_glyph[2] < 45);
        assert!(done_glyph[0] < 40 && done_glyph[1] < 40 && done_glyph[2] < 45);

        assert_eq!(
            render_dock_icon_png(DockStatus::None).unwrap(),
            APP_ICON_PNG.to_vec()
        );
        assert!(render_dock_icon_png(DockStatus::Running)
            .unwrap()
            .starts_with(b"\x89PNG"));
        assert!(render_dock_icon_png(DockStatus::AllDone)
            .unwrap()
            .starts_with(b"\x89PNG"));

        let waiting0 = render_dock_icon_rgba_phase(DockStatus::Waiting, 0.0).unwrap();
        let waiting1 = render_dock_icon_rgba_phase(DockStatus::Waiting, 1.0).unwrap();
        assert_eq!(base.dimensions(), waiting0.dimensions());
        let wait_px = waiting0.get_pixel(206, 26).0;
        assert!(
            wait_px[0] > 200 && wait_px[1] < 135,
            "expected rose Waiting badge, got {wait_px:?}"
        );
        let wait_glyph = waiting0.get_pixel(206, 48).0;
        assert!(wait_glyph[0] < 40 && wait_glyph[1] < 40 && wait_glyph[2] < 45);
        assert_ne!(
            waiting0.as_raw(),
            waiting1.as_raw(),
            "Waiting Dock pulse frames must animate distinctly"
        );
        assert!(waiting_dock_frame_png(0).unwrap().starts_with(b"\x89PNG"));
    }

    #[test]
    fn detects_waiting_and_running_to_done_attention_events() {
        let mut prev = HashMap::new();
        let e1 = collect_attention_events(&mut prev, [(1, ProjectRunState::Waiting)]);
        assert_eq!(e1.started_waiting, vec![1]);
        assert!(e1.finished_done.is_empty());

        // Staying Waiting must not re-bounce.
        let e2 = collect_attention_events(&mut prev, [(1, ProjectRunState::Waiting)]);
        assert!(e2.started_waiting.is_empty());

        // Running -> Waiting bounces again.
        let _ = collect_attention_events(&mut prev, [(1, ProjectRunState::Running)]);
        let e3 = collect_attention_events(&mut prev, [(1, ProjectRunState::Waiting)]);
        assert_eq!(e3.started_waiting, vec![1]);
    }

    #[test]
    fn detects_running_to_done_transition_for_any_single_project() {
        let mut prev = HashMap::new();

        // None -> Done does not bounce.
        assert!(!any_project_finished_running(
            &mut prev,
            [(1, ProjectRunState::Done)]
        ));
        // Running -> Running does not bounce.
        assert!(!any_project_finished_running(
            &mut prev,
            [(1, ProjectRunState::Running), (2, ProjectRunState::Running)]
        ));
        // Project 1 Running -> Done bounces even while Project 2 is still Running.
        assert_eq!(
            finished_running_projects(
                &mut prev,
                [(1, ProjectRunState::Done), (2, ProjectRunState::Running)]
            ),
            vec![1]
        );
        // Repeating the same state does not bounce again.
        assert!(!any_project_finished_running(
            &mut prev,
            [(1, ProjectRunState::Done), (2, ProjectRunState::Running)]
        ));
        // Project 2 Running -> Done bounces too.
        assert!(any_project_finished_running(
            &mut prev,
            [(1, ProjectRunState::Done), (2, ProjectRunState::Done)]
        ));
        // Closing projects never triggers a false bounce.
        assert!(!any_project_finished_running(&mut prev, []));
    }
}
