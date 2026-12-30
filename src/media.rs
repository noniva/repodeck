use egui::{pos2, Color32, ColorImage, Rect, Stroke, Vec2};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Decoding huge images/meshes on the UI thread freezes the app; refuse past this size.
pub const MAX_MEDIA_DECODE_BYTES: u64 = 64 * 1024 * 1024;

pub(crate) fn check_media_size(path: &Path) -> Result<(), String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_MEDIA_DECODE_BYTES {
        return Err(format!(
            "File too large to preview ({} MB > {} MB)",
            len / 1_048_576,
            MAX_MEDIA_DECODE_BYTES / 1_048_576
        ));
    }
    Ok(())
}

/// GUI app bundles on macOS inherit a minimal PATH without Homebrew, so check standard bin dirs too.
pub fn resolve_tool(name: &str) -> PathBuf {
    if let Some(paths) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&paths) {
            let cand = dir.join(name);
            if cand.is_file() {
                return cand;
            }
        }
    }
    #[cfg(unix)]
    for dir in ["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"] {
        let cand = Path::new(dir).join(name);
        if cand.is_file() {
            return cand;
        }
    }
    PathBuf::from(name)
}

pub fn load_color_image(path: &Path) -> Result<ColorImage, String> {
    check_media_size(path)?;
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    decode_color_image(&bytes)
}

pub fn decode_color_image(bytes: &[u8]) -> Result<ColorImage, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    Ok(ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
}

pub fn load_icon_thumbnail(path: &Path) -> Option<ColorImage> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();
    let bytes = if ext == "svg" {
        let out = Command::new(resolve_tool("rsvg-convert"))
            .args(["-w", "64", "-h", "64"])
            .arg(path)
            .output()
            .ok()?;
        if !out.status.success() {
            return None;
        }
        out.stdout
    } else {
        std::fs::read(path).ok()?
    };
    let img = image::load_from_memory(&bytes)
        .ok()?
        .resize_to_fill(64, 64, image::imageops::FilterType::Lanczos3)
        .to_rgba8();
    Some(ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    ))
}

pub fn probe_duration_secs(path: &Path) -> Option<f64> {
    let out = Command::new(resolve_tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-show_entries",
            "format=duration",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|d| d.is_finite() && *d > 0.0)
}

pub fn probe_has_audio(path: &Path) -> bool {
    let Ok(out) = Command::new(resolve_tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "a:0",
            "-show_entries",
            "stream=codec_type",
            "-of",
            "default=noprint_wrappers=1:nokey=1",
        ])
        .arg(path)
        .output()
    else {
        return true;
    };
    if !out.status.success() {
        return true;
    }
    !String::from_utf8_lossy(&out.stdout).trim().is_empty()
}

pub fn probe_video_dimensions(path: &Path) -> Option<(u32, u32)> {
    let out = Command::new(resolve_tool("ffprobe"))
        .args([
            "-v",
            "error",
            "-select_streams",
            "v:0",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=s=x:p=0",
        ])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&out.stdout);
    let (w, h) = s.trim().split_once('x')?;
    Some((w.trim().parse().ok()?, h.trim().parse().ok()?))
}

/// Keep aspect ratio, cap width at `max_w`, and round both dimensions to even integers >= 2.
pub fn scaled_even_size(w: u32, h: u32, max_w: u32) -> (u32, u32) {
    let w = w.max(2);
    let h = h.max(2);
    let (sw, sh) = if w > max_w {
        let ratio = max_w as f64 / w as f64;
        (max_w, ((h as f64 * ratio).round() as u32).max(2))
    } else {
        (w, h)
    };
    ((sw & !1).max(2), (sh & !1).max(2))
}

struct VideoStream {
    child: Option<Child>,
    latest_frame: Arc<Mutex<Option<ColorImage>>>,
}

impl VideoStream {
    fn start(
        path: &Path,
        start_secs: f64,
        width: u32,
        height: u32,
        ctx: Option<egui::Context>,
    ) -> Option<Self> {
        let (tw, th) = scaled_even_size(width, height, 720);
        let frame_bytes = (tw as usize) * (th as usize) * 4;
        let mut child = Command::new(resolve_tool("ffmpeg"))
            .args([
                "-v",
                "error",
                "-re",
                "-ss",
                &format!("{start_secs:.2}"),
                "-i",
            ])
            .arg(path)
            .args([
                "-vf",
                &format!("scale={tw}:{th}"),
                "-r",
                "24",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "rgba",
                "-",
            ])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut stdout = child.stdout.take()?;
        let latest_frame = Arc::new(Mutex::new(None));
        let slot = Arc::clone(&latest_frame);
        std::thread::spawn(move || {
            let mut buf = vec![0u8; frame_bytes];
            while stdout.read_exact(&mut buf).is_ok() {
                let img = ColorImage::from_rgba_unmultiplied([tw as usize, th as usize], &buf);
                if let Ok(mut guard) = slot.lock() {
                    *guard = Some(img);
                }
                if let Some(c) = &ctx {
                    c.request_repaint();
                }
            }
        });
        Some(Self {
            child: Some(child),
            latest_frame,
        })
    }

    fn take_latest(&self) -> Option<ColorImage> {
        self.latest_frame.lock().ok()?.take()
    }

    fn stop(&mut self) {
        if let Some(mut child) = self.child.take() {
            std::thread::spawn(move || {
                let _ = child.kill();
                let _ = child.wait();
            });
        }
    }
}

impl Drop for VideoStream {
    fn drop(&mut self) {
        self.stop();
    }
}

pub fn extract_video_frame(path: &Path, at_secs: f64) -> Result<ColorImage, String> {
    let out = Command::new(resolve_tool("ffmpeg"))
        .args(["-v", "error", "-ss", &format!("{at_secs:.2}"), "-i"])
        .arg(path)
        .args([
            "-frames:v",
            "1",
            "-vf",
            "scale=960:-1",
            "-f",
            "image2pipe",
            "-vcodec",
            "png",
            "-",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() || out.stdout.is_empty() {
        return Err("Unable to extract video frame (ffmpeg failed)".into());
    }
    decode_color_image(&out.stdout)
}

pub fn format_time(secs: f64) -> String {
    let total = secs.max(0.0).floor() as u64;
    let m = total / 60;
    let s = total % 60;
    format!("{m:02}:{s:02}")
}

#[derive(Default)]
pub struct MediaPlayer {
    pub path: Option<PathBuf>,
    pub duration_secs: Option<f64>,
    pub has_audio: bool,
    pub is_video: bool,
    pub video_dims: Option<(u32, u32)>,
    pub position_secs: f64,
    pub playing: bool,
    pub last_error: Option<String>,
    play_started_at: Option<Instant>,
    play_origin_secs: f64,
    child: Option<Child>,
    video_stream: Option<VideoStream>,
    egui_ctx: Option<egui::Context>,
    pub last_frame_at: Option<Instant>,
}

impl MediaPlayer {
    pub fn set_context(&mut self, ctx: egui::Context) {
        self.egui_ctx = Some(ctx);
    }

    pub fn load(&mut self, path: PathBuf) {
        self.load_inner(path, false);
    }

    pub fn load_video(&mut self, path: PathBuf) {
        self.load_inner(path, true);
    }

    fn load_inner(&mut self, path: PathBuf, is_video: bool) {
        if self.path.as_ref() == Some(&path) && self.is_video == is_video {
            return;
        }
        self.stop();
        self.duration_secs = probe_duration_secs(&path);
        self.has_audio = probe_has_audio(&path);
        self.is_video = is_video;
        self.video_dims = if is_video {
            probe_video_dimensions(&path)
        } else {
            None
        };
        self.path = Some(path);
        self.position_secs = 0.0;
        self.last_error = None;
        self.last_frame_at = None;
    }

    pub fn take_latest_video_frame(&mut self) -> Option<ColorImage> {
        self.video_stream.as_ref()?.take_latest()
    }

    pub fn is_streaming_video(&self) -> bool {
        self.video_stream.is_some()
    }

    pub fn current_position(&self) -> f64 {
        let mut pos = if self.playing {
            self.play_origin_secs
                + self
                    .play_started_at
                    .map(|t| t.elapsed().as_secs_f64())
                    .unwrap_or(0.0)
        } else {
            self.position_secs
        };
        if let Some(dur) = self.duration_secs {
            pos = pos.min(dur);
        }
        pos.max(0.0)
    }

    pub fn poll(&mut self) {
        if let Some(child) = &mut self.child {
            if let Ok(Some(_)) = child.try_wait() {
                self.child = None;
                self.playing = false;
                if let Some(dur) = self.duration_secs {
                    self.position_secs = dur;
                }
                self.play_started_at = None;
                self.stop_video_stream();
            }
        } else if self.playing {
            // Silent video playback advances purely on the frame clock.
            if let Some(dur) = self.duration_secs {
                if self.current_position() >= dur {
                    self.playing = false;
                    self.position_secs = dur;
                    self.play_started_at = None;
                    self.stop_video_stream();
                }
            }
        }
    }

    pub fn play(&mut self, volume: f32) {
        let Some(path) = self.path.clone() else {
            return;
        };
        if let Some(dur) = self.duration_secs {
            if self.position_secs >= dur - 0.1 {
                self.position_secs = 0.0;
            }
        }
        self.kill_child();
        self.stop_video_stream();
        // Start single streaming ffmpeg decoder (raw RGBA pipe at 24fps) instead of respawning per frame.
        if self.is_video {
            if let Some((w, h)) = self.video_dims {
                self.video_stream =
                    VideoStream::start(&path, self.position_secs, w, h, self.egui_ctx.clone());
            }
        }
        if !self.has_audio {
            // ffplay -nodisp exits immediately on silent MP4s; play frames using the clock instead.
            self.playing = true;
            self.play_origin_secs = self.position_secs;
            self.play_started_at = Some(Instant::now());
            self.last_error = None;
            return;
        }
        let vol_pct = (volume.clamp(0.0, 1.0) * 100.0).round() as u32;
        match Command::new(resolve_tool("ffplay"))
            .args([
                "-nodisp",
                "-autoexit",
                "-loglevel",
                "quiet",
                "-ss",
                &format!("{:.2}", self.position_secs),
                "-volume",
                &vol_pct.to_string(),
            ])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => {
                self.child = Some(child);
                self.playing = true;
                self.play_origin_secs = self.position_secs;
                self.play_started_at = Some(Instant::now());
                self.last_error = None;
            }
            Err(err) => {
                self.playing = false;
                self.stop_video_stream();
                self.last_error = Some(format!("ffplay unavailable: {err}"));
            }
        }
    }

    pub fn pause(&mut self) {
        if !self.playing {
            return;
        }
        self.position_secs = self.current_position();
        self.playing = false;
        self.play_started_at = None;
        self.kill_child();
        self.stop_video_stream();
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.position_secs = 0.0;
        self.play_origin_secs = 0.0;
        self.play_started_at = None;
        self.kill_child();
        self.stop_video_stream();
    }

    fn stop_video_stream(&mut self) {
        if let Some(mut vs) = self.video_stream.take() {
            vs.stop();
        }
    }

    pub fn seek(&mut self, target_secs: f64, volume: f32) {
        let clamped = if let Some(dur) = self.duration_secs {
            target_secs.clamp(0.0, dur)
        } else {
            target_secs.max(0.0)
        };
        self.position_secs = clamped;
        self.play_origin_secs = clamped;
        if self.playing {
            self.play(volume);
        }
    }

    pub fn apply_volume(&mut self, volume: f32) {
        if self.playing {
            self.position_secs = self.current_position();
            self.play(volume);
        }
    }

    pub fn should_refresh_video_frame(&mut self) -> bool {
        if !self.playing || self.video_stream.is_some() {
            return false;
        }
        let now = Instant::now();
        let due = self
            .last_frame_at
            .is_none_or(|last| now.duration_since(last) >= Duration::from_millis(200));
        if due {
            self.last_frame_at = Some(now);
        }
        due
    }

    fn kill_child(&mut self) {
        if let Some(mut child) = self.child.take() {
            std::thread::spawn(move || {
                let _ = child.kill();
                let _ = child.wait();
            });
        }
    }
}

impl Drop for MediaPlayer {
    fn drop(&mut self) {
        self.kill_child();
    }
}

#[derive(Clone, Debug, Default)]
pub struct ObjMesh {
    pub vertices: Vec<[f32; 3]>,
    pub faces: Vec<[usize; 3]>,
}

impl ObjMesh {
    pub fn parse(source: &str) -> Self {
        let mut vertices = Vec::new();
        let mut faces = Vec::new();
        for line in source.lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed.strip_prefix("v ") {
                let nums: Vec<f32> = rest
                    .split_whitespace()
                    .filter_map(|t| t.parse::<f32>().ok())
                    .collect();
                if nums.len() >= 3 {
                    vertices.push([nums[0], nums[1], nums[2]]);
                }
            } else if let Some(rest) = trimmed.strip_prefix("f ") {
                let idxs: Vec<usize> = rest
                    .split_whitespace()
                    .filter_map(|tok| tok.split('/').next()?.parse::<isize>().ok())
                    .filter_map(|i| {
                        if i > 0 {
                            Some((i - 1) as usize)
                        } else if i < 0 {
                            let resolved = vertices.len() as isize + i;
                            (resolved >= 0).then_some(resolved as usize)
                        } else {
                            None
                        }
                    })
                    .collect();
                if idxs.len() >= 3 {
                    // Fan-triangulate quads and n-gons.
                    for i in 1..(idxs.len() - 1) {
                        let a = idxs[0];
                        let b = idxs[i];
                        let c = idxs[i + 1];
                        if a < vertices.len() && b < vertices.len() && c < vertices.len() {
                            faces.push([a, b, c]);
                        }
                    }
                }
            }
        }
        Self { vertices, faces }
    }

    pub fn normalize(&mut self) {
        if self.vertices.is_empty() {
            return;
        }
        let mut min = [f32::INFINITY; 3];
        let mut max = [f32::NEG_INFINITY; 3];
        for v in &self.vertices {
            for k in 0..3 {
                min[k] = min[k].min(v[k]);
                max[k] = max[k].max(v[k]);
            }
        }
        let center = [
            (min[0] + max[0]) * 0.5,
            (min[1] + max[1]) * 0.5,
            (min[2] + max[2]) * 0.5,
        ];
        let span = (max[0] - min[0])
            .max(max[1] - min[1])
            .max(max[2] - min[2])
            .max(1e-5);
        let scale = 2.0 / span;
        for v in &mut self.vertices {
            for k in 0..3 {
                v[k] = (v[k] - center[k]) * scale;
            }
        }
    }
}

pub struct ModelViewerState {
    pub path: Option<PathBuf>,
    pub mesh: Option<ObjMesh>,
    pub glb_scene: Option<std::sync::Arc<crate::glb::GlbScene>>,
    pub glb_generation: u64,
    pub glb_renderer: std::sync::Arc<std::sync::Mutex<Option<crate::glb::GlbRenderer>>>,
    pub glb_gl_error: std::sync::Arc<std::sync::Mutex<Option<String>>>,
    pub anim_idx: Option<usize>,
    pub anim_playing: bool,
    pub anim_time: f32,
    pub anim_last_tick: Option<std::time::Instant>,
    pub pan: [f32; 2],
    pub error: Option<String>,
    pub yaw: f32,
    pub pitch: f32,
    pub zoom: f32,
    pub wireframe: bool,
}

impl Default for ModelViewerState {
    fn default() -> Self {
        Self {
            path: None,
            mesh: None,
            glb_scene: None,
            glb_generation: 0,
            glb_renderer: std::sync::Arc::new(std::sync::Mutex::new(None)),
            glb_gl_error: std::sync::Arc::new(std::sync::Mutex::new(None)),
            anim_idx: None,
            anim_playing: false,
            anim_time: 0.0,
            anim_last_tick: None,
            pan: [0.0, 0.0],
            error: None,
            yaw: 0.65,
            pitch: 0.35,
            zoom: 1.0,
            wireframe: false,
        }
    }
}

impl ModelViewerState {
    pub fn load_obj(&mut self, path: &Path) {
        if self.path.as_deref() == Some(path) {
            return;
        }
        self.path = Some(path.to_path_buf());
        self.glb_scene = None;
        self.anim_idx = None;
        self.anim_playing = false;
        self.anim_time = 0.0;
        self.anim_last_tick = None;
        self.pan = [0.0, 0.0];
        match check_media_size(path)
            .and_then(|_| std::fs::read_to_string(path).map_err(|e| e.to_string()))
        {
            Ok(text) => {
                let mut mesh = ObjMesh::parse(&text);
                mesh.normalize();
                self.mesh = Some(mesh);
                self.error = None;
            }
            Err(err) => {
                self.mesh = None;
                self.error = Some(err);
            }
        }
    }

    pub fn load_glb(&mut self, path: &Path) {
        if self.path.as_deref() == Some(path) {
            return;
        }
        self.path = Some(path.to_path_buf());
        self.mesh = None;
        self.pan = [0.0, 0.0];
        self.anim_time = 0.0;
        self.anim_last_tick = None;
        if let Ok(mut err) = self.glb_gl_error.lock() {
            *err = None;
        }
        match crate::glb::GlbScene::load_file(path) {
            Ok(scene) => {
                let has_anim = !scene.animations.is_empty();
                self.anim_idx = has_anim.then_some(0);
                self.anim_playing = has_anim;
                self.glb_generation = self.glb_generation.wrapping_add(1).max(1);
                self.glb_scene = Some(std::sync::Arc::new(scene));
                self.error = None;
            }
            Err(err) => {
                self.glb_scene = None;
                self.anim_idx = None;
                self.anim_playing = false;
                self.error = Some(err);
            }
        }
    }

    pub fn paint(&self, painter: &egui::Painter, rect: Rect) {
        let Some(mesh) = &self.mesh else {
            return;
        };
        let (sy, cy) = self.yaw.sin_cos();
        let (sp, cp) = self.pitch.sin_cos();

        let transform = |v: [f32; 3]| -> [f32; 3] {
            let x1 = v[0] * cy + v[2] * sy;
            let z1 = -v[0] * sy + v[2] * cy;
            let y2 = v[1] * cp - z1 * sp;
            let z2 = v[1] * sp + z1 * cp;
            [x1, y2, z2]
        };

        let center = rect.center();
        let scale = rect.size().min_elem() * 0.38 * self.zoom.clamp(0.3, 4.0);
        let project = |p: [f32; 3]| {
            let persp = 3.2 / (3.2 - p[2]).max(0.4);
            pos2(
                center.x + p[0] * scale * persp,
                center.y - p[1] * scale * persp,
            )
        };

        let light = [0.45f32, 0.72, 0.52];
        let mut draw_list: Vec<(f32, [egui::Pos2; 3], f32)> = Vec::with_capacity(mesh.faces.len());
        for face in &mesh.faces {
            let a = transform(mesh.vertices[face[0]]);
            let b = transform(mesh.vertices[face[1]]);
            let c = transform(mesh.vertices[face[2]]);
            let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
            let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
            let nx = ab[1] * ac[2] - ab[2] * ac[1];
            let ny = ab[2] * ac[0] - ab[0] * ac[2];
            let nz = ab[0] * ac[1] - ab[1] * ac[0];
            let nlen = (nx * nx + ny * ny + nz * nz).sqrt().max(1e-6);
            let ndotl = ((nx * light[0] + ny * light[1] + nz * light[2]) / nlen).abs();
            let depth = (a[2] + b[2] + c[2]) / 3.0;
            draw_list.push((depth, [project(a), project(b), project(c)], ndotl));
        }
        draw_list.sort_by(|a, b| a.0.total_cmp(&b.0));

        let wire_stroke = Stroke::new(
            1.0,
            if self.wireframe {
                Color32::from_rgb(0x22, 0xd3, 0xee)
            } else {
                Color32::from_rgba_unmultiplied(168, 220, 240, 55)
            },
        );
        for (_, pts, ndotl) in draw_list {
            if self.wireframe {
                painter.add(egui::Shape::closed_line(pts.to_vec(), wire_stroke));
            } else {
                let r = (24.0 + ndotl * 42.0).round() as u8;
                let g = (40.0 + ndotl * 120.0).round() as u8;
                let b = (58.0 + ndotl * 145.0).round() as u8;
                painter.add(egui::Shape::convex_polygon(
                    pts.to_vec(),
                    Color32::from_rgb(r, g, b),
                    wire_stroke,
                ));
            }
        }
        let _ = Vec2::ZERO;
    }
}

pub fn open_with_system(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg(path).spawn();
    }
    #[cfg(windows)]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", ""])
            .arg(path)
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
}

pub fn reveal_in_file_manager(path: &Path) {
    #[cfg(target_os = "macos")]
    {
        let _ = Command::new("open").arg("-R").arg(path).spawn();
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // raw_arg keeps /select, outside quotes so Explorer handles paths with spaces.
        let _ = Command::new("explorer")
            .raw_arg(format!("/select,\"{}\"", path.display()))
            .spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let target = if path.is_dir() {
            path
        } else {
            path.parent().unwrap_or(path)
        };
        let _ = Command::new("xdg-open").arg(target).spawn();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_mesh_parses_and_triangulates_quads() {
        let obj = "
v 0 0 0
v 1 0 0
v 1 1 0
v 0 1 0
f 1/1 2/2 3/3 4/4
";
        let mut mesh = ObjMesh::parse(obj);
        assert_eq!(mesh.vertices.len(), 4);
        assert_eq!(mesh.faces.len(), 2);
        mesh.normalize();
        let max_abs = mesh
            .vertices
            .iter()
            .flat_map(|v| v.iter())
            .fold(0.0f32, |m, x| m.max(x.abs()));
        assert!((max_abs - 1.0).abs() < 1e-4);
    }

    #[test]
    fn format_time_formats_minutes_and_seconds() {
        assert_eq!(format_time(0.0), "00:00");
        assert_eq!(format_time(65.9), "01:05");
        assert_eq!(format_time(600.0), "10:00");
    }

    #[test]
    fn resolve_tool_and_silent_mp4_probe_work() {
        let ffmpeg = resolve_tool("ffmpeg");
        if !ffmpeg.is_file() {
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let mp4 = dir.path().join("silent.mp4");
        let status = Command::new(&ffmpeg)
            .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
            .arg("color=c=blue:s=64x64:d=1")
            .args(["-pix_fmt", "yuv420p"])
            .arg(&mp4)
            .status()
            .unwrap();
        assert!(status.success());
        assert!(probe_duration_secs(&mp4).is_some_and(|d| d > 0.5));
        assert!(!probe_has_audio(&mp4));
        assert_eq!(probe_video_dimensions(&mp4), Some((64, 64)));
        assert_eq!(scaled_even_size(1920, 1080, 720), (720, 404));
        assert_eq!(scaled_even_size(321, 181, 720), (320, 180));
        assert!(extract_video_frame(&mp4, 0.2).is_ok());
    }
}
