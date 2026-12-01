//! Capture model: selections, zones, presets, hotkeys, multi-area composition, freehand masks,
//! scrolling stitcher and capture-time effects. OS access is behind the `ScreenSource` trait.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable
)]

use screenit_algo as algo;
use screenit_doc::Metadata;
use screenit_geom::{Point, PointF, Rect, Size, virtual_screen};
use screenit_raster::Raster;
use serde::{Deserialize, Serialize};

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("invalid selection: {0}")]
    BadSelection(String),
    #[error("no such monitor {0}")]
    NoMonitor(u32),
    #[error("no such window {0}")]
    NoWindow(u64),
    #[error("platform capture failed: {0}")]
    Platform(String),
    #[error("nothing to capture")]
    Empty,
    #[error(transparent)]
    Raster(#[from] screenit_raster::RasterError),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    pub rect: Rect,
    pub dpi: u32,
    pub primary: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowInfo {
    pub id: u64,
    pub title: String,
    pub process: String,
    pub rect: Rect,
    pub minimized: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CursorInfo {
    pub pos: Point,
}

/// Everything the engine needs from the OS to take screenshots. Implemented by `screenit-platform`
/// and by `testkit::FakeScreen`.
pub trait ScreenSource: Send + Sync {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError>;
    /// Visible top-level windows, topmost first.
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError>;
    /// Pixels of a rectangle in virtual-screen coordinates.
    fn grab(&self, rect: Rect) -> Result<Raster, CaptureError>;
    /// Like grab, for a steady stream of frames (recording). Sources may use a faster path that
    /// is only worthwhile when called repeatedly; the default is grab.
    fn grab_stream(&self, rect: Rect) -> Result<Raster, CaptureError> {
        self.grab(rect)
    }
    fn grab_window(&self, id: u64) -> Result<Raster, CaptureError>;
    fn cursor(&self) -> Option<CursorInfo>;
    fn foreground(&self) -> Option<WindowInfo>;
    /// Scroll the content under `at` by `notches` wheel notches (positive = down).
    fn scroll(&self, _at: Point, _notches: i32) -> Result<(), CaptureError> {
        Err(CaptureError::Platform(
            "scrolling is not supported by this screen source".into(),
        ))
    }
    /// Put the mouse pointer at `at`, so it stops hovering the content being captured.
    fn move_cursor(&self, _at: Point) -> Result<(), CaptureError> {
        Ok(())
    }
    /// Deepest UI element (child window / control) under the point.
    fn object_at(&self, _p: Point) -> Option<WindowInfo> {
        None
    }
    /// Open popup menus, topmost first.
    fn menus(&self) -> Vec<WindowInfo> {
        Vec::new()
    }
    /// Password edit controls that intersect `rect`, as reported by the OS accessibility layer.
    fn secret_fields(&self, _rect: Rect) -> Vec<Rect> {
        Vec::new()
    }
}

/// One recognised line of text with its bounding box in image coordinates.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OcrLine {
    pub text: String,
    pub rect: Rect,
}

/// Text recognition, implemented by the platform layer (Windows.Media.Ocr) and by test fakes.
pub trait Ocr: Send + Sync {
    fn recognize(&self, image: &Raster) -> Result<Vec<OcrLine>, CaptureError>;

    /// Recognise with a language hint (`auto`, `en`, `ar`, any BCP-47 tag). Engines without
    /// language selection ignore it.
    fn recognize_lang(&self, image: &Raster, lang: &str) -> Result<Vec<OcrLine>, CaptureError> {
        let _ = lang;
        self.recognize(image)
    }

    /// BCP-47 tags of the installed recognition languages (empty when unknown).
    fn languages(&self) -> Vec<String> {
        Vec::new()
    }
}

/// Where a language-model OCR server lives (an OpenAI-compatible API such as LM Studio).
#[derive(Clone, Debug, PartialEq)]
pub struct LlmConfig {
    pub url: String,
    pub model: String,
    /// Bearer token for servers that require one (LM Studio allows an empty key).
    pub api_key: String,
    pub timeout_secs: u32,
}

/// OCR through a vision language model. Returns plain text only (no boxes).
pub trait LlmOcr: Send + Sync {
    fn transcribe(&self, image: &Raster, cfg: &LlmConfig) -> Result<String, CaptureError>;
    /// A text-only completion (no image). Servers that cannot do it return an error.
    fn complete_text(&self, _prompt: &str, _cfg: &LlmConfig) -> Result<String, CaptureError> {
        Err(CaptureError::Platform(
            "this language model cannot complete text".into(),
        ))
    }
    /// Model ids the server offers (also a connection test).
    fn models(&self, cfg: &LlmConfig) -> Result<Vec<String>, CaptureError>;
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Selection {
    Region { rect: Rect },
    Window { id: u64 },
    Fullscreen { monitor: Option<u32> },
    Fixed { size: Size, at: Point },
    LastRegion,
    MultiArea { rects: Vec<Rect> },
    Freehand { points: Vec<Point> },
}

pub struct CaptureOutput {
    pub image: Raster,
    pub metadata: Metadata,
    /// Region of the virtual screen that was captured (used for "repeat last region").
    pub region: Option<Rect>,
}

const MAX_AREAS: usize = 64;

/// Topmost visible window containing the point (snap-to-window under the crosshair).
pub fn window_at(windows: &[WindowInfo], p: Point) -> Option<&WindowInfo> {
    windows.iter().find(|w| !w.minimized && w.rect.contains(p))
}

/// Even-odd polygon containment.
fn in_polygon(pts: &[PointF], x: f32, y: f32) -> bool {
    let mut inside = false;
    let mut j = pts.len().saturating_sub(1);
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > y) != (b.y > y) && x < (b.x - a.x) * (y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn base_metadata(src: &dyn ScreenSource, source: &str, monitor: u32, dpi: u32) -> Metadata {
    let fg = src.foreground();
    Metadata {
        app: fg.as_ref().map(|w| w.process.clone()).unwrap_or_default(),
        title: fg.map(|w| w.title).unwrap_or_default(),
        url: None,
        captured_at: chrono_now(),
        monitor,
        dpi,
        source: source.to_string(),
        tags: Vec::new(),
    }
}

fn chrono_now() -> String {
    // RFC 3339 seconds-resolution timestamp from the system clock.
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!("{secs}")
}

fn monitor_for(monitors: &[MonitorInfo], r: Rect) -> (u32, u32) {
    monitors
        .iter()
        .filter_map(|m| m.rect.intersect(&r).map(|i| (i.area(), m)))
        .max_by_key(|(a, _)| *a)
        .map_or((0, 96), |(_, m)| (m.id, m.dpi))
}

pub fn capture(
    src: &dyn ScreenSource,
    sel: &Selection,
    last: Option<Rect>,
) -> Result<CaptureOutput, CaptureError> {
    let monitors = src.monitors()?;
    let screen = virtual_screen(&monitors.iter().map(|m| m.rect).collect::<Vec<_>>());
    let clip = |r: Rect| -> Result<Rect, CaptureError> {
        r.intersect(&screen)
            .ok_or_else(|| CaptureError::BadSelection("outside the screen".into()))
    };
    match sel {
        Selection::Region { rect } => {
            let r = clip(*rect)?;
            let (mon, dpi) = monitor_for(&monitors, r);
            Ok(CaptureOutput {
                image: src.grab(r)?,
                metadata: base_metadata(src, "region", mon, dpi),
                region: Some(r),
            })
        }
        Selection::LastRegion => {
            let r =
                clip(last.ok_or_else(|| CaptureError::BadSelection("no previous region".into()))?)?;
            let (mon, dpi) = monitor_for(&monitors, r);
            Ok(CaptureOutput {
                image: src.grab(r)?,
                metadata: base_metadata(src, "last_region", mon, dpi),
                region: Some(r),
            })
        }
        Selection::Fixed { size, at } => {
            if size.w == 0 || size.h == 0 {
                return Err(CaptureError::BadSelection("zero size".into()));
            }
            let r = clip(Rect::new(at.x, at.y, size.w, size.h))?;
            let (mon, dpi) = monitor_for(&monitors, r);
            Ok(CaptureOutput {
                image: src.grab(r)?,
                metadata: base_metadata(src, "fixed", mon, dpi),
                region: Some(r),
            })
        }
        Selection::Fullscreen { monitor } => {
            let (r, mon, dpi) = match monitor {
                Some(id) => {
                    let m = monitors
                        .iter()
                        .find(|m| m.id == *id)
                        .ok_or(CaptureError::NoMonitor(*id))?;
                    (m.rect, m.id, m.dpi)
                }
                None => (screen, 0, monitors.first().map_or(96, |m| m.dpi)),
            };
            Ok(CaptureOutput {
                image: src.grab(r)?,
                metadata: base_metadata(src, "fullscreen", mon, dpi),
                region: Some(r),
            })
        }
        Selection::Window { id } => {
            let win = src
                .windows()?
                .into_iter()
                .find(|w| w.id == *id)
                .ok_or(CaptureError::NoWindow(*id))?;
            let (mon, dpi) = monitor_for(&monitors, win.rect);
            let mut md = base_metadata(src, "window", mon, dpi);
            md.title = win.title.clone();
            md.app = win.process.clone();
            Ok(CaptureOutput {
                image: src.grab_window(*id)?,
                metadata: md,
                region: Some(win.rect),
            })
        }
        Selection::MultiArea { rects } => {
            if rects.is_empty() || rects.len() > MAX_AREAS {
                return Err(CaptureError::BadSelection("need 1..=64 areas".into()));
            }
            let clipped: Vec<Rect> = rects.iter().filter_map(|r| r.intersect(&screen)).collect();
            if clipped.is_empty() {
                return Err(CaptureError::Empty);
            }
            let bounds = clipped.iter().fold(Rect::default(), |a, r| a.union(r));
            let mut out = Raster::new(bounds.w, bounds.h, [0; 4])?;
            for r in &clipped {
                let img = src.grab(*r)?;
                out.copy_from(&img, r.x - bounds.x, r.y - bounds.y);
            }
            let (mon, dpi) = monitor_for(&monitors, bounds);
            Ok(CaptureOutput {
                image: out,
                metadata: base_metadata(src, "multi_area", mon, dpi),
                region: Some(bounds),
            })
        }
        Selection::Freehand { points } => {
            if points.len() < 3 || points.len() > 100_000 {
                return Err(CaptureError::BadSelection(
                    "freehand needs 3..=100000 points".into(),
                ));
            }
            let (mut a, mut b) = (points[0], points[0]);
            for p in points {
                a = Point::new(a.x.min(p.x), a.y.min(p.y));
                b = Point::new(b.x.max(p.x), b.y.max(p.y));
            }
            let r = clip(Rect::from_points(a, b))?;
            let mut img = src.grab(r)?;
            let poly: Vec<PointF> = points
                .iter()
                .map(|p| PointF::new((p.x - r.x) as f32 + 0.5, (p.y - r.y) as f32 + 0.5))
                .collect();
            for y in 0..img.height() as i32 {
                for x in 0..img.width() as i32 {
                    if !in_polygon(&poly, x as f32 + 0.5, y as f32 + 0.5) {
                        img.put(x, y, [0, 0, 0, 0]);
                    }
                }
            }
            let (mon, dpi) = monitor_for(&monitors, r);
            Ok(CaptureOutput {
                image: img,
                metadata: base_metadata(src, "freehand", mon, dpi),
                region: Some(r),
            })
        }
    }
}

/// Draw the cursor (a simple arrow glyph) into a capture taken at `origin`.
pub fn composite_cursor(img: &mut Raster, origin: Point, cursor: CursorInfo) {
    let (cx, cy) = (cursor.pos.x - origin.x, cursor.pos.y - origin.y);
    let shape: [(i32, i32); 10] = [
        (0, 0),
        (0, 14),
        (4, 11),
        (7, 17),
        (9, 16),
        (6, 10),
        (11, 10),
        (0, 0),
        (0, 0),
        (0, 0),
    ];
    for dy in 0..18 {
        let width = if dy < 14 { dy * 2 / 3 + 1 } else { 0 };
        for dx in 0..width.min(12) {
            img.put(cx + dx, cy + dy, [0, 0, 0, 255]);
        }
    }
    let _ = shape;
}

// ---------------------------------------------------------------- scrolling stitcher

/// Width of the right-hand strip ignored when matching rows (a scrollbar whose thumb moves).
const SCROLLBAR_STRIP: u32 = 24;
/// Strips are only ignored on frames at least this wide.
const STRIP_MIN_WIDTH: u32 = 120;

/// Columns compared in a row: skip a fixed side panel on the left and a scrollbar (or fixed
/// panel) on the right. A side menu that does not scroll must not be part of the match, or no
/// row lines up and each screenshot is pasted in full underneath the last one.
struct CmpSpan {
    x0: u32,
    n: usize,
    /// Columns at each edge that sat still next to a neighbouring frame. They are matched and
    /// pasted from no frame but the first, so a side menu shows once instead of once per screenful.
    fixed_left: u32,
    fixed_right: u32,
}

fn scrollbar_span(w: u32) -> CmpSpan {
    let n = if w >= STRIP_MIN_WIDTH {
        w - SCROLLBAR_STRIP
    } else {
        w
    };
    CmpSpan {
        x0: 0,
        n: n as usize,
        fixed_left: 0,
        fixed_right: 0,
    }
}

/// A column is fixed when its top `rows` pixels are the same in both frames (a side menu, a
/// margin). Only the top part is compared because a footer scrolling in at the bottom covers a
/// pinned side menu too.
fn column_eq(a: &Raster, b: &Raster, x: u32, rows: u32) -> bool {
    if a.width() != b.width() || a.height() != b.height() || x >= a.width() {
        return false;
    }
    let w = a.width() as usize;
    let x = x as usize;
    let (da, db) = (a.data(), b.data());
    for y in 0..rows.min(a.height()) as usize {
        let i = (y * w + x) * 4;
        let (Some(p), Some(q)) = (da.get(i..i + 4), db.get(i..i + 4)) else {
            return false;
        };
        if p != q {
            return false;
        }
    }
    true
}

/// Left and right runs of columns that are identical in two frames, or `None` when the frames
/// carry no information (different size, or the same picture).
fn pair_margins(a: &Raster, b: &Raster, fallback: &CmpSpan) -> Option<(u32, u32)> {
    let (w, h) = (a.width(), a.height());
    if b.width() != w || b.height() != h || (0..h).all(|y| row_eq(a, y, b, y, fallback)) {
        return None;
    }
    let rows = (h / 2).max(1);
    let left = (0..w).take_while(|&x| column_eq(a, b, x, rows)).count() as u32;
    let right = (0..w)
        .take_while(|&i| column_eq(a, b, w - 1 - i, rows))
        .count() as u32;
    Some((left, right))
}

/// Columns to compare for frame `i`: skip edge columns that sit still next to either neighbour
/// (a side menu, possibly one that only became sticky after the first scroll) and the scrollbar.
/// Falls back to ignoring only the scrollbar when the fixed strips would leave too little.
fn frame_span(frames: &[Raster], i: usize) -> CmpSpan {
    let w = frames.get(i).map_or(0, Raster::width);
    let fallback = scrollbar_span(w);
    let Some(f) = frames.get(i) else {
        return fallback;
    };
    let prev = i.checked_sub(1).and_then(|p| frames.get(p));
    let margins = [prev, frames.get(i + 1)]
        .into_iter()
        .flatten()
        .filter_map(|o| pair_margins(f, o, &fallback))
        .fold(None, |acc: Option<(u32, u32)>, (l, r)| {
            Some(acc.map_or((l, r), |(al, ar)| (al.max(l), ar.max(r))))
        });
    let Some((left, fixed_right)) = margins else {
        return fallback;
    };
    // Keep ignoring the scrollbar even when the thumb moved, so that strip is not "fixed".
    let right = fixed_right.max(w.saturating_sub(fallback.n as u32));
    if left.saturating_add(right).saturating_add(32) > w {
        return fallback;
    }
    CmpSpan {
        x0: left,
        n: (w - left - right) as usize,
        fixed_left: left,
        fixed_right,
    }
}

/// Where and how to paste one frame's page part (frame rows from `k` down) into the result.
struct Paste<'a> {
    page: &'a Raster,
    frame: &'a Raster,
    prev: Option<&'a Raster>,
    k: u32,
    y: u32,
}

/// Paste the page part of a frame at `p.y`. In its fixed edge columns, rows the result already
/// has keep their pixels, and a new pixel that sat still since the previous frame (part of a
/// pinned side menu) continues the pixel above it instead, so the menu shows once rather than
/// once per screenful. Pixels that changed there, like a footer scrolling in, are pasted.
fn paste_page(next: &mut Raster, acc: &Raster, p: &Paste<'_>, span: &CmpSpan) {
    next.copy_from(p.page, 0, p.y as i32);
    let w = next.width();
    let right_start = w.saturating_sub(span.fixed_right).max(span.fixed_left);
    let cols = (0..span.fixed_left.min(w)).chain(right_start..w);
    for x in cols {
        let xi = x as i32;
        for row in p.y..p.y.saturating_add(p.page.height()) {
            let keep = if row < acc.height() {
                acc.get(xi, row as i32)
            } else {
                let fr = (p.k + row - p.y) as i32;
                let still = p.prev.is_some_and(|q| {
                    q.get(xi, fr).is_some() && q.get(xi, fr) == p.frame.get(xi, fr)
                });
                if still && row > 0 {
                    next.get(xi, row as i32 - 1)
                } else {
                    None
                }
            };
            if let Some(px) = keep {
                next.put(xi, row as i32, px);
            }
        }
    }
}

fn row_bytes<'a>(r: &'a Raster, y: u32, span: &CmpSpan) -> Option<&'a [u8]> {
    let stride = r.width() as usize * 4;
    let start = y as usize * stride + span.x0 as usize * 4;
    r.data()
        .get(start..start.saturating_add(span.n.saturating_mul(4)))
}

/// Two rows match when at most 1% of the compared pixels differ (tolerates a caret or hover).
fn row_eq(a: &Raster, ya: u32, b: &Raster, yb: u32, span: &CmpSpan) -> bool {
    if span.n == 0 {
        return false;
    }
    let (Some(x), Some(y)) = (row_bytes(a, ya, span), row_bytes(b, yb, span)) else {
        return false;
    };
    let allowed = span.n / 100;
    let mut bad = 0;
    for (p, q) in x.chunks_exact(4).zip(y.chunks_exact(4)) {
        if p != q {
            bad += 1;
            if bad > allowed {
                return false;
            }
        }
    }
    true
}

/// Leftmost and rightmost differing pixel of a row that is not equal under [`row_eq`].
fn row_diff_extent(a: &Raster, ya: u32, b: &Raster, yb: u32, span: &CmpSpan) -> Option<(u32, u32)> {
    let (x, y) = (row_bytes(a, ya, span)?, row_bytes(b, yb, span)?);
    let mut diff = x
        .chunks_exact(4)
        .zip(y.chunks_exact(4))
        .enumerate()
        .filter(|(_, (p, q))| p != q)
        .map(|(i, _)| span.x0 + i as u32);
    let first = diff.next()?;
    Some((first, diff.next_back().unwrap_or(first)))
}

/// `rows` rows of `acc` from `top` line up with `f` from `f_top`, allowing a floating button,
/// badge or notification that stays put on screen while the page moves under it: every row that
/// differs must differ only inside one band at most a quarter of the compared width. A wrong
/// offset differs across the whole width of the text.
fn overlap_matches(
    acc: &Raster,
    top: u32,
    f: &Raster,
    f_top: u32,
    rows: u32,
    span: &CmpSpan,
) -> bool {
    let limit = span.n as u32 / 4;
    let mut band: Option<(u32, u32)> = None;
    for i in 0..rows {
        let (ya, yf) = (top + i, f_top + i);
        if row_eq(acc, ya, f, yf, span) {
            continue;
        }
        let Some((x0, x1)) = row_diff_extent(acc, ya, f, yf, span) else {
            return false;
        };
        let (l, r) = band.map_or((x0, x1), |(l, r)| (l.min(x0), r.max(x1)));
        if r - l >= limit {
            return false;
        }
        band = Some((l, r));
    }
    true
}

fn rows_vary(r: &Raster, y0: u32, n: u32, span: &CmpSpan) -> bool {
    (y0 + 1..y0 + n).any(|y| !row_eq(r, y0, r, y, span))
}

fn frames_equal(a: &Raster, b: &Raster, span: &CmpSpan) -> bool {
    a.height() == b.height() && (0..a.height()).all(|y| row_eq(a, y, b, y, span))
}

/// Rows at the top and bottom that never move between consecutive frames (title bar, sticky
/// header, footer). Pairs of identical frames carry no information and are skipped.
fn fixed_bands(frames: &[Raster], span: &CmpSpan) -> (u32, u32) {
    let h = frames.first().map_or(0, Raster::height);
    let (mut hdr, mut ftr) = (h, h);
    let mut any = false;
    for pair in frames.windows(2) {
        let (a, b) = (&pair[0], &pair[1]);
        if a.height() != h || b.height() != h || frames_equal(a, b, span) {
            continue;
        }
        any = true;
        hdr = hdr.min((0..h).take_while(|&y| row_eq(a, y, b, y, span)).count() as u32);
        ftr = ftr.min(
            (0..h)
                .take_while(|&i| row_eq(a, h - 1 - i, b, h - 1 - i, span))
                .count() as u32,
        );
    }
    if !any || hdr + ftr + 8 > h {
        return (0, 0);
    }
    (hdr, ftr)
}

fn crop_rows(f: &Raster, y0: u32, rows: u32) -> Result<Raster, CaptureError> {
    let mut out = Raster::new(f.width(), rows.max(1), [0; 4])?;
    out.copy_from(f, 0, -(y0 as i32));
    Ok(out)
}

/// Stitch frames of a vertical scroll. Rows that stay fixed between frames (header, footer) are
/// kept once; the scrolling body is joined by matching each frame against the bottom of the
/// result. Identical frames are skipped.
pub fn stitch_vertical(frames: &[Raster]) -> Result<Raster, CaptureError> {
    let first = frames.first().ok_or(CaptureError::Empty)?;
    let (hdr, ftr) = fixed_bands(frames, &scrollbar_span(first.width()));
    if hdr == 0 && ftr == 0 {
        return stitch_body(frames);
    }
    let w = first.width();
    let bodies: Result<Vec<Raster>, CaptureError> = frames
        .iter()
        .map(|f| {
            if f.width() != w || f.height() != first.height() {
                return Err(CaptureError::BadSelection("frames differ in size".into()));
            }
            crop_rows(f, hdr, f.height() - hdr - ftr)
        })
        .collect();
    let body = stitch_body(&bodies?)?;
    let last = frames.last().unwrap_or(first);
    let mut out = Raster::new(w, hdr + body.height() + ftr, [0; 4])?;
    out.copy_from(first, 0, 0);
    out.copy_from(&body, 0, hdr as i32);
    if ftr > 0 {
        let footer = crop_rows(last, last.height() - ftr, ftr)?;
        out.copy_from(&footer, 0, (hdr + body.height()) as i32);
    }
    Ok(out)
}

/// Rows at the top of frame `i` that sit still on screen next to a neighbouring frame: a menu
/// bar that only becomes sticky once the page has scrolled past a banner. Such rows cover the
/// page, so they are neither matched nor pasted. At most half the frame.
fn sticky_top(frames: &[Raster], i: usize, span: &CmpSpan) -> u32 {
    let Some(f) = frames.get(i) else {
        return 0;
    };
    let h = f.height();
    let same = |o: Option<&Raster>| {
        o.filter(|o| o.height() == h && !frames_equal(f, o, span))
            .map_or(0, |o| {
                (0..h).take_while(|&y| row_eq(f, y, o, y, span)).count() as u32
            })
    };
    let prev = i.checked_sub(1).and_then(|p| frames.get(p));
    same(prev).max(same(frames.get(i + 1))).min(h / 2)
}

/// How far `f` reaches below the bottom of `acc`, comparing `f` from row `k` down.
fn find_shift(acc: &Raster, f: &Raster, k: u32, span: &CmpSpan) -> Option<u32> {
    let h = f.height();
    (0..h.saturating_sub(k)).find(|&s| {
        let overlap = h - s;
        if acc.height() < overlap {
            return false;
        }
        let top = acc.height() - overlap;
        let rows = overlap - k;
        overlap_matches(acc, top + k, f, k, rows, span) && (rows < 2 || rows_vary(f, k, rows, span))
    })
}

/// Where a frame's rows from `k` down landed in the stitched body.
struct Placement<'a> {
    frame: &'a Raster,
    k: u32,
    y: u32,
}

/// A fixed badge or toast covers a given page row in only one of the frames that saw it, so where
/// three or more frames saw a pixel the majority value wins. A pinned menu shows different items
/// on a page row in each frame, so it has no majority and is left as pasted.
fn vote_overlays(out: &mut Raster, placed: &[Placement<'_>]) {
    let stride = out.width() as usize * 4;
    for r in 0..out.height() {
        let rows: Vec<&[u8]> = placed
            .iter()
            .filter_map(|p| {
                let fr = p.k.checked_add(r.checked_sub(p.y)?)?;
                if fr >= p.frame.height() {
                    return None;
                }
                let start = fr as usize * stride;
                p.frame.data().get(start..start.saturating_add(stride))
            })
            .collect();
        if rows.len() < 3 {
            continue;
        }
        let start = r as usize * stride;
        let Some(dst) = out.data_mut().get_mut(start..start.saturating_add(stride)) else {
            continue;
        };
        let wins = |v: &[u8], i: usize| {
            rows.iter().filter(|s| s.get(i..i + 4) == Some(v)).count() * 2 > rows.len()
        };
        for i in (0..stride).step_by(4) {
            let Some(cur) = dst.get(i..i + 4) else {
                continue;
            };
            if wins(cur, i) {
                continue;
            }
            if let Some(v) = rows
                .iter()
                .filter_map(|s| s.get(i..i + 4))
                .find(|v| wins(v, i))
            {
                if let Some(d) = dst.get_mut(i..i + 4) {
                    d.copy_from_slice(v);
                }
            }
        }
    }
}

fn stitch_body(frames: &[Raster]) -> Result<Raster, CaptureError> {
    let first = frames.first().ok_or(CaptureError::Empty)?;
    let w = first.width();
    let mut acc = first.clone();
    let mut placed = vec![Placement {
        frame: first,
        k: 0,
        y: 0,
    }];
    for (idx, f) in frames.iter().enumerate().skip(1) {
        if f.width() != w {
            return Err(CaptureError::BadSelection("frames differ in width".into()));
        }
        let h = f.height();
        let span = frame_span(frames, idx);
        let sticky = sticky_top(frames, idx, &span);
        let mut found = None;
        for k in [sticky, 0] {
            found = find_shift(&acc, f, k, &span).map(|s| (s, k));
            if found.is_some() || k == 0 {
                break;
            }
        }
        let (shift, k) = found.map_or((None, sticky), |(s, k)| (Some(s), k));
        let page = crop_rows(f, k, h - k)?;
        let (height, y) = match shift {
            Some(0) => continue,
            Some(s) => (acc.height() + s, acc.height() + s + k - h),
            None => (acc.height() + page.height(), acc.height()),
        };
        let mut next = Raster::new(w, height, [0; 4])?;
        next.copy_from(&acc, 0, 0);
        let paste = Paste {
            page: &page,
            frame: f,
            prev: frames.get(idx - 1),
            k,
            y,
        };
        paste_page(&mut next, &acc, &paste, &span);
        acc = next;
        placed.push(Placement { frame: f, k, y });
    }
    vote_overlays(&mut acc, &placed);
    Ok(acc)
}

fn transpose(r: &Raster) -> Result<Raster, CaptureError> {
    let mut out = Raster::new(r.height(), r.width(), [0; 4])?;
    for y in 0..r.height() as i32 {
        for x in 0..r.width() as i32 {
            if let Some(p) = r.get(x, y) {
                out.put(y, x, p);
            }
        }
    }
    Ok(out)
}

/// Horizontal scroll variant of [`stitch_vertical`].
pub fn stitch_horizontal(frames: &[Raster]) -> Result<Raster, CaptureError> {
    let t: Result<Vec<Raster>, _> = frames.iter().map(transpose).collect();
    transpose(&stitch_vertical(&t?)?)
}

// ---------------------------------------------------------------- effects

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Effects {
    pub border: Option<(u32, [u8; 4])>,
    pub corner_radius: Option<u32>,
    pub scale_percent: Option<u32>,
    pub shadow: bool,
}

/// Apply capture-time effects in a fixed order: scale, corner rounding, border, shadow.
pub fn apply_effects(img: &Raster, fx: &Effects) -> Result<Raster, CaptureError> {
    let mut out = img.clone();
    if let Some(p) = fx.scale_percent {
        if p == 0 || p > 800 {
            return Err(CaptureError::BadSelection(
                "scale must be 1..=800 percent".into(),
            ));
        }
        if p != 100 {
            let w = (u64::from(out.width()) * u64::from(p) / 100).max(1) as u32;
            let h = (u64::from(out.height()) * u64::from(p) / 100).max(1) as u32;
            out = algo::resize(&out, w, h)?;
        }
    }
    if let Some(rad) = fx.corner_radius {
        round_corners(&mut out, rad);
    }
    if let Some((w, c)) = fx.border {
        out = algo::border(&out, w, c)?;
    }
    if fx.shadow {
        out = algo::drop_shadow(&out, 4, 6, [0, 0, 0, 140])?;
    }
    Ok(out)
}

fn round_corners(r: &mut Raster, radius: u32) {
    let rad = radius.min(r.width() / 2).min(r.height() / 2) as i32;
    if rad == 0 {
        return;
    }
    let (w, h) = (r.width() as i32, r.height() as i32);
    for y in 0..rad {
        for x in 0..rad {
            let (dx, dy) = ((rad - x) as f32 - 0.5, (rad - y) as f32 - 0.5);
            if (dx * dx + dy * dy).sqrt() > rad as f32 {
                for (px, py) in [
                    (x, y),
                    (w - 1 - x, y),
                    (x, h - 1 - y),
                    (w - 1 - x, h - 1 - y),
                ] {
                    r.put(px, py, [0, 0, 0, 0]);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- presets and hotkeys

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Image,
    Video,
    AllInOne,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub mode: Mode,
    pub selection: Selection,
    pub delay_ms: u32,
    pub include_cursor: bool,
    pub copy_to_clipboard: bool,
    pub open_in_editor: bool,
    pub hotkey: Option<String>,
    pub effects: Effects,
}

impl Preset {
    pub fn new(name: &str, selection: Selection) -> Self {
        Self {
            name: name.to_string(),
            mode: Mode::Image,
            selection,
            delay_ms: 0,
            include_cursor: false,
            copy_to_clipboard: false,
            open_in_editor: true,
            hotkey: None,
            effects: Effects::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Hotkey {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
    /// Windows virtual-key code.
    pub vk: u32,
}

/// Parse `Ctrl+Shift+S`, `Alt+F9`, `PrintScreen`, ... into modifiers + virtual-key code.
pub fn parse_hotkey(s: &str) -> Result<Hotkey, CaptureError> {
    let bad = |m: &str| CaptureError::BadSelection(format!("hotkey `{s}`: {m}"));
    let mut hk = Hotkey {
        ctrl: false,
        shift: false,
        alt: false,
        win: false,
        vk: 0,
    };
    let parts: Vec<&str> = s.split('+').map(str::trim).collect();
    let Some((key, mods)) = parts.split_last() else {
        return Err(bad("empty"));
    };
    for m in mods {
        match m.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => hk.ctrl = true,
            "shift" => hk.shift = true,
            "alt" => hk.alt = true,
            "win" | "super" => hk.win = true,
            _ => return Err(bad("unknown modifier")),
        }
    }
    let k = key.to_ascii_lowercase();
    hk.vk = match k.as_str() {
        "printscreen" | "prtsc" | "snapshot" => 0x2C,
        "space" => 0x20,
        "enter" => 0x0D,
        "escape" | "esc" => 0x1B,
        _ if k.len() == 1 && k.is_ascii() => {
            let c = k.as_bytes().first().copied().unwrap_or(0);
            if c.is_ascii_alphanumeric() {
                u32::from(c.to_ascii_uppercase())
            } else {
                return Err(bad("unknown key"));
            }
        }
        _ if k.starts_with('f') => {
            let n: u32 = k[1..].parse().map_err(|_| bad("unknown key"))?;
            if !(1..=24).contains(&n) {
                return Err(bad("function key out of range"));
            }
            0x6F + n
        }
        _ => return Err(bad("unknown key")),
    };
    if hk.vk != 0x2C && !(hk.ctrl || hk.alt || hk.win || hk.shift) && !k.starts_with('f') {
        return Err(bad("needs a modifier"));
    }
    Ok(hk)
}

/// Detect duplicate hotkeys across presets; returns (preset a, preset b) conflicts.
pub fn hotkey_conflicts(presets: &[Preset]) -> Vec<(String, String)> {
    let mut seen: Vec<(Hotkey, &str)> = Vec::new();
    let mut out = Vec::new();
    for p in presets {
        let Some(h) = p.hotkey.as_deref().and_then(|s| parse_hotkey(s).ok()) else {
            continue;
        };
        if let Some((_, other)) = seen.iter().find(|(k, _)| *k == h) {
            out.push(((*other).to_string(), p.name.clone()));
        } else {
            seen.push((h, &p.name));
        }
    }
    out
}

pub fn default_presets() -> Vec<Preset> {
    let mut all_in_one = Preset::new(
        "All-in-One",
        Selection::Region {
            rect: Rect::default(),
        },
    );
    all_in_one.mode = Mode::AllInOne;
    all_in_one.hotkey = Some("PrintScreen".into());
    all_in_one.copy_to_clipboard = true;
    let mut fullscreen = Preset::new("Fullscreen", Selection::Fullscreen { monitor: None });
    fullscreen.hotkey = Some("Ctrl+Shift+F".into());
    fullscreen.copy_to_clipboard = true;
    let mut last = Preset::new("Last region", Selection::LastRegion);
    last.copy_to_clipboard = true;
    vec![all_in_one, fullscreen, last]
}

/// A frozen snapshot of the whole virtual screen, served as a `ScreenSource`. The region overlay
/// shows this image while the user selects, and captures are cropped from it, so what the user
/// sees is exactly what is captured (and the overlay itself never appears in the result).
pub struct FrozenScreen {
    origin: Point,
    image: Raster,
    monitors: Vec<MonitorInfo>,
    windows: Vec<WindowInfo>,
    cursor: Option<CursorInfo>,
    foreground: Option<WindowInfo>,
    secrets: Vec<Rect>,
}

impl FrozenScreen {
    pub fn snapshot(src: &dyn ScreenSource) -> Result<Self, CaptureError> {
        Self::snapshot_with(src, false)
    }

    /// Like [`snapshot`](Self::snapshot); `with_secrets` also records the password fields on
    /// screen at this moment (slower, so only when Hide secrets is on).
    pub fn snapshot_with(src: &dyn ScreenSource, with_secrets: bool) -> Result<Self, CaptureError> {
        let monitors = src.monitors()?;
        let bounds = virtual_screen(&monitors.iter().map(|m| m.rect).collect::<Vec<_>>());
        let secrets = if with_secrets {
            src.secret_fields(bounds)
        } else {
            Vec::new()
        };
        let image = src.grab(bounds)?;
        Ok(Self {
            origin: Point::new(bounds.x, bounds.y),
            image,
            monitors,
            windows: src.windows().unwrap_or_default(),
            cursor: src.cursor(),
            foreground: src.foreground(),
            secrets,
        })
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(
            self.origin.x,
            self.origin.y,
            self.image.width(),
            self.image.height(),
        )
    }

    pub fn image(&self) -> &Raster {
        &self.image
    }

    pub fn windows_snapshot(&self) -> &[WindowInfo] {
        &self.windows
    }
}

impl ScreenSource for FrozenScreen {
    fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError> {
        Ok(self.monitors.clone())
    }
    fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
        Ok(self.windows.clone())
    }
    fn grab(&self, rect: Rect) -> Result<Raster, CaptureError> {
        let r = rect.intersect(&self.bounds()).ok_or(CaptureError::Empty)?;
        let local = Rect::new(r.x - self.origin.x, r.y - self.origin.y, r.w, r.h);
        self.image.crop(local).ok_or(CaptureError::Empty)
    }
    fn grab_window(&self, id: u64) -> Result<Raster, CaptureError> {
        let w = self
            .windows
            .iter()
            .find(|w| w.id == id)
            .ok_or(CaptureError::NoWindow(id))?;
        self.grab(w.rect)
    }
    fn cursor(&self) -> Option<CursorInfo> {
        self.cursor
    }
    fn foreground(&self) -> Option<WindowInfo> {
        self.foreground.clone()
    }
    fn secret_fields(&self, rect: Rect) -> Vec<Rect> {
        self.secrets
            .iter()
            .filter(|r| r.intersect(&rect).is_some())
            .copied()
            .collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        screen: Raster,
    }

    impl Fake {
        fn new() -> Self {
            let mut screen = Raster::new(200, 100, [10, 10, 10, 255]).unwrap();
            screen.fill_rect(Rect::new(20, 20, 30, 30), [255, 0, 0, 255]);
            Self { screen }
        }
    }

    impl ScreenSource for Fake {
        fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError> {
            Ok(vec![MonitorInfo {
                id: 1,
                name: "A".into(),
                rect: Rect::new(0, 0, 200, 100),
                dpi: 96,
                primary: true,
            }])
        }
        fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
            Ok(vec![WindowInfo {
                id: 7,
                title: "Win".into(),
                process: "app.exe".into(),
                rect: Rect::new(20, 20, 30, 30),
                minimized: false,
            }])
        }
        fn grab(&self, rect: Rect) -> Result<Raster, CaptureError> {
            self.screen.crop(rect).ok_or(CaptureError::Empty)
        }
        fn grab_window(&self, id: u64) -> Result<Raster, CaptureError> {
            let w = self
                .windows()?
                .into_iter()
                .find(|w| w.id == id)
                .ok_or(CaptureError::NoWindow(id))?;
            self.grab(w.rect)
        }
        fn cursor(&self) -> Option<CursorInfo> {
            Some(CursorInfo {
                pos: Point::new(5, 5),
            })
        }
        fn foreground(&self) -> Option<WindowInfo> {
            self.windows().ok()?.into_iter().next()
        }
    }

    #[test]
    fn region_is_clipped_to_screen() {
        let f = Fake::new();
        let out = capture(
            &f,
            &Selection::Region {
                rect: Rect::new(150, 50, 500, 500),
            },
            None,
        )
        .unwrap();
        assert_eq!((out.image.width(), out.image.height()), (50, 50));
        assert!(
            capture(
                &f,
                &Selection::Region {
                    rect: Rect::new(900, 900, 5, 5)
                },
                None
            )
            .is_err()
        );
    }

    #[test]
    fn window_capture_has_metadata() {
        let f = Fake::new();
        let out = capture(&f, &Selection::Window { id: 7 }, None).unwrap();
        assert_eq!(out.metadata.title, "Win");
        assert_eq!(out.image.get(0, 0), Some([255, 0, 0, 255]));
        assert!(capture(&f, &Selection::Window { id: 99 }, None).is_err());
    }

    #[test]
    fn fullscreen_and_last_region() {
        let f = Fake::new();
        let out = capture(&f, &Selection::Fullscreen { monitor: None }, None).unwrap();
        assert_eq!(out.image.width(), 200);
        let again = capture(&f, &Selection::LastRegion, Some(Rect::new(20, 20, 30, 30))).unwrap();
        assert_eq!(again.image.get(1, 1), Some([255, 0, 0, 255]));
        assert!(capture(&f, &Selection::LastRegion, None).is_err());
        assert!(capture(&f, &Selection::Fullscreen { monitor: Some(9) }, None).is_err());
    }

    #[test]
    fn multi_area_composes_on_transparent_canvas() {
        let f = Fake::new();
        let sel = Selection::MultiArea {
            rects: vec![Rect::new(20, 20, 10, 10), Rect::new(100, 60, 10, 10)],
        };
        let out = capture(&f, &sel, None).unwrap();
        assert_eq!((out.image.width(), out.image.height()), (90, 50));
        assert_eq!(out.image.get(0, 0), Some([255, 0, 0, 255]));
        assert_eq!(out.image.get(40, 5), Some([0, 0, 0, 0]));
        assert_eq!(out.image.get(85, 45), Some([10, 10, 10, 255]));
        assert!(capture(&f, &Selection::MultiArea { rects: vec![] }, None).is_err());
    }

    #[test]
    fn freehand_masks_outside_polygon() {
        let f = Fake::new();
        let tri = vec![Point::new(20, 20), Point::new(49, 20), Point::new(20, 49)];
        let out = capture(&f, &Selection::Freehand { points: tri }, None).unwrap();
        assert_eq!(out.image.get(1, 1), Some([255, 0, 0, 255]));
        assert_eq!(out.image.get(28, 28).map(|p| p[3]), Some(0));
        assert!(
            capture(
                &f,
                &Selection::Freehand {
                    points: vec![Point::new(0, 0)]
                },
                None
            )
            .is_err()
        );
    }

    #[test]
    fn window_snap_picks_topmost() {
        let f = Fake::new();
        let ws = f.windows().unwrap();
        assert_eq!(window_at(&ws, Point::new(25, 25)).map(|w| w.id), Some(7));
        assert!(window_at(&ws, Point::new(0, 0)).is_none());
    }

    fn page(h: u32, offset: u32) -> Raster {
        // Unique content per absolute row so overlaps are unambiguous.
        let mut r = Raster::new(8, h, [0, 0, 0, 255]).unwrap();
        for y in 0..h {
            let v = (y + offset) as u8;
            for x in 0..8 {
                r.put(x, y as i32, [v, v.wrapping_mul(3), x as u8 * 7, 255]);
            }
        }
        r
    }

    #[test]
    fn stitch_reassembles_scroll() {
        let frames = vec![page(20, 0), page(20, 12), page(20, 24), page(20, 24)];
        let out = stitch_vertical(&frames).unwrap();
        assert_eq!(out.height(), 44);
        assert_eq!(out, page(44, 0));
    }

    /// A 200-wide window: `hdr` fixed rows on top, `ftr` fixed rows at the bottom, scrolling body
    /// in between, plus a scrollbar thumb in the right strip that moves with the scroll offset.
    fn window(h: u32, hdr: u32, ftr: u32, offset: u32) -> Raster {
        let mut r = Raster::new(200, h, [0, 0, 0, 255]).unwrap();
        for y in 0..h {
            for x in 0..200u32 {
                let px = if y < hdr {
                    [250, 10, 10, 255]
                } else if y >= h - ftr {
                    [10, 10, 250, 255]
                } else {
                    let v = (y - hdr + offset) as u8;
                    [v, v.wrapping_mul(3), (x % 150) as u8, 255]
                };
                r.put(x as i32, y as i32, px);
            }
            // scrollbar thumb
            if (y + offset) % 7 < 3 {
                for x in 180..200 {
                    r.put(x, y as i32, [90, 90, 90, 255]);
                }
            }
        }
        r
    }

    #[test]
    fn stitch_keeps_sticky_header_and_footer_once_and_ignores_scrollbar() {
        let (h, hdr, ftr) = (40, 6, 4);
        let frames = vec![
            window(h, hdr, ftr, 0),
            window(h, hdr, ftr, 15),
            window(h, hdr, ftr, 30),
        ];
        let out = stitch_vertical(&frames).unwrap();
        // header + body (30 + 30 rows) + footer
        assert_eq!(out.height(), hdr + (h - hdr - ftr) + 30 + ftr);
        assert_eq!(out.get(0, 0), Some([250, 10, 10, 255]));
        assert_eq!(
            out.get(0, out.height() as i32 - 1),
            Some([10, 10, 250, 255])
        );
        // The body row right after the header is the very first content row.
        assert_eq!(out.get(0, hdr as i32), Some([0, 0, 0, 255]));
        // Content row 45 of the scroll sits at hdr + 45.
        assert_eq!(out.get(0, (hdr + 45) as i32).map(|p| p[0]), Some(45));
    }

    /// A round "back to top" button floats over the page at the same screen spot in every frame.
    #[test]
    fn stitch_ignores_a_floating_button() {
        let (h, hdr, ftr) = (40, 6, 4);
        let mut frames = Vec::new();
        for offset in [0, 15, 30] {
            let mut r = window(h, hdr, ftr, offset);
            for y in 26..32 {
                for x in 150..165 {
                    r.put(x, y, [0, 200, 0, 255]);
                }
            }
            frames.push(r);
        }
        let out = stitch_vertical(&frames).unwrap();
        assert_eq!(out.height(), hdr + (h - hdr - ftr) + 30 + ftr);
        // Earlier frames' buttons are covered by the next frame's page content, and the header
        // appears only at the top.
        assert_eq!(out.get(155, 30).map(|p| p[0]), Some(24));
        assert!((hdr..out.height()).all(|y| out.get(0, y as i32) != Some([250, 10, 10, 255])));
        assert_eq!(
            out.get(155, 58),
            Some([0, 200, 0, 255]),
            "the last one stays"
        );
    }

    /// Short scroll steps: every page row is seen by several frames, but a fixed badge covers it
    /// in only one of them, so the badge is not repeated down the page.
    #[test]
    fn stitch_does_not_repeat_a_fixed_badge() {
        let (h, hdr, ftr) = (40, 6, 4);
        let badge = [0, 200, 0, 255];
        let frames: Vec<Raster> = (0..6)
            .map(|i| {
                let mut r = window(h, hdr, ftr, i * 8);
                for y in 10..14 {
                    for x in 150..165 {
                        r.put(x, y, badge);
                    }
                }
                r
            })
            .collect();
        let out = stitch_vertical(&frames).unwrap();
        assert_eq!(out.height(), hdr + (h - hdr - ftr) + 40 + ftr);
        let rows: Vec<u32> = (0..out.height())
            .filter(|&y| out.get(155, y as i32) == Some(badge))
            .collect();
        // Rows seen by only two frames have no majority, so the second frame's badge stays too.
        assert_eq!(rows, vec![10, 11, 12, 13, 18, 19, 20, 21]);
        assert_eq!(out.get(155, 30).map(|p| p[0]), Some(24));
    }

    /// A menu bar scrolls with the page at first, then sticks under the browser bar once the
    /// banner above it is gone. Each later frame used to be pasted whole, menu bar included.
    #[test]
    fn stitch_handles_a_menu_bar_that_becomes_sticky() {
        let (h, hdr, ftr) = (40, 6, 4);
        let nav = [200, 200, 0, 255];
        let mut frames = vec![window(h, hdr, ftr, 0)];
        for offset in [15, 30] {
            let mut r = window(h, hdr, ftr, offset);
            for y in hdr..hdr + 6 {
                for x in 0..200 {
                    r.put(x, y as i32, nav);
                }
            }
            frames.push(r);
        }
        let out = stitch_vertical(&frames).unwrap();
        assert_eq!(out.height(), hdr + (h - hdr - ftr) + 30 + ftr);
        assert!(
            (hdr..out.height()).all(|y| out.get(10, y as i32) != Some(nav)),
            "the pinned menu bar is not pasted into the page"
        );
        // Rows the menu bar covered in the second frame come from the first.
        assert_eq!(out.get(10, 23).map(|p| p[0]), Some(17));
        assert_eq!(out.get(10, 60).map(|p| p[0]), Some(54));
    }

    /// A side menu scrolls with the page in the first frame and is pinned from then on, so it is
    /// fixed between later frames but not between the first two.
    #[test]
    fn stitch_handles_a_side_menu_that_becomes_sticky() {
        let (h, hdr, ftr) = (40, 6, 4);
        let bg = [240, 240, 240, 255];
        // Ten menu items starting at `top`, plain background elsewhere in the menu column.
        let menu = |y: u32, top: u32| {
            if (top..top + 10).contains(&y) {
                [20, ((y - top) * 7) as u8, 40, 255]
            } else {
                bg
            }
        };
        let paint = |offset: u32, top: u32| {
            let mut r = window(h, hdr, ftr, offset);
            for y in hdr..h - ftr {
                for x in 0..36 {
                    r.put(x, y as i32, menu(y, top));
                }
            }
            r
        };
        // Natural place lower down first, pinned at the top afterwards.
        let frames = vec![paint(0, hdr + 8), paint(15, hdr), paint(30, hdr)];
        let out = stitch_vertical(&frames).unwrap();
        assert_eq!(out.height(), hdr + (h - hdr - ftr) + 30 + ftr);
        for y in hdr..out.height() - ftr {
            assert_eq!(out.get(10, y as i32), Some(menu(y, hdr + 8)), "row {y}");
        }
        assert_eq!(out.get(40, (hdr + 45) as i32).map(|p| p[0]), Some(45));
    }

    /// Text lines that only line up one row apart must not be taken for a scroll offset.
    #[test]
    fn stitch_rejects_an_offset_that_differs_across_the_row() {
        let page = |rows: u32, start: u32| {
            let mut r = Raster::new(200, rows, [255, 255, 255, 255]).unwrap();
            for y in 0..rows {
                let v = y + start;
                for x in 0..176u32 {
                    if (x * 7 + v * 13) % 11 < 4 {
                        r.put(x as i32, y as i32, [v as u8, 0, 0, 255]);
                    }
                }
            }
            r
        };
        let out = stitch_vertical(&[page(20, 0), page(20, 100)]).unwrap();
        assert_eq!(out.height(), 40);
    }

    /// A side menu that stays put while the page moves. Matching whole rows used to fail, so
    /// each screenshot was pasted in full under the last one.
    #[test]
    fn stitch_ignores_a_fixed_side_menu() {
        let (h, hdr, ftr) = (40, 6, 4);
        let mut frames = Vec::new();
        for offset in [0, 15, 30] {
            let mut r = window(h, hdr, ftr, offset);
            for y in 0..h {
                for x in 0..36 {
                    r.put(x, y as i32, [20, (y * 3) as u8, 40, 255]);
                }
            }
            frames.push(r);
        }
        let out = stitch_vertical(&frames).unwrap();
        assert_eq!(out.height(), hdr + (h - hdr - ftr) + 30 + ftr);
        assert_eq!(out.get(0, 10), Some([20, 30, 40, 255]), "the menu stays");
        // The menu is the first frame's, and below that screenful it continues with its last
        // row instead of a copy from each later frame.
        assert_eq!(out.get(10, 30), Some([20, 90, 40, 255]));
        assert_eq!(out.get(10, 60), Some([20, 105, 40, 255]));
        assert_eq!(out.get(40, (hdr + 45) as i32).map(|p| p[0]), Some(45));
    }

    #[test]
    fn stitch_tolerates_a_blinking_caret() {
        let mut a = window(40, 0, 0, 0);
        let b = window(40, 0, 0, 25);
        // Caret in the overlap region of frame a (content row 30) differs by one pixel.
        a.put(0, 30, [255, 255, 255, 255]);
        let out = stitch_vertical(&[a, b]).unwrap();
        assert_eq!(out.height(), 65);
    }

    #[test]
    fn stitch_no_overlap_appends_and_rejects_mismatch() {
        let out = stitch_vertical(&[page(10, 0), page(10, 100)]).unwrap();
        assert_eq!(out.height(), 20);
        assert!(stitch_vertical(&[]).is_err());
        assert!(stitch_vertical(&[page(10, 0), Raster::new(4, 4, [0; 4]).unwrap()]).is_err());
    }

    #[test]
    fn stitch_horizontal_works() {
        let t = |r: &Raster| transpose(r).unwrap();
        let frames = vec![t(&page(20, 0)), t(&page(20, 12))];
        let out = stitch_horizontal(&frames).unwrap();
        assert_eq!(out, t(&page(32, 0)));
    }

    #[test]
    fn effects_apply_in_order() {
        let img = Raster::new(20, 20, [255, 255, 255, 255]).unwrap();
        let fx = Effects {
            border: Some((2, [0, 0, 0, 255])),
            corner_radius: Some(5),
            scale_percent: Some(200),
            shadow: false,
        };
        let out = apply_effects(&img, &fx).unwrap();
        assert_eq!((out.width(), out.height()), (44, 44));
        assert!(
            apply_effects(
                &img,
                &Effects {
                    scale_percent: Some(0),
                    ..Default::default()
                }
            )
            .is_err()
        );
    }

    #[test]
    fn hotkeys_parse_and_conflict() {
        let h = parse_hotkey("Ctrl+Shift+S").unwrap();
        assert!(h.ctrl && h.shift && !h.alt);
        assert_eq!(h.vk, u32::from(b'S'));
        assert_eq!(parse_hotkey("PrintScreen").unwrap().vk, 0x2C);
        assert_eq!(parse_hotkey("alt+f9").unwrap().vk, 0x78);
        for bad in ["", "Ctrl+", "Hyper+X", "S", "F99", "Ctrl+é", "+++"] {
            assert!(parse_hotkey(bad).is_err(), "{bad}");
        }
        let mut a = Preset::new("a", Selection::LastRegion);
        let mut b = Preset::new("b", Selection::LastRegion);
        a.hotkey = Some("Ctrl+1".into());
        b.hotkey = Some("ctrl+1".into());
        assert_eq!(
            hotkey_conflicts(&[a, b]),
            vec![("a".to_string(), "b".to_string())]
        );
        assert!(hotkey_conflicts(&default_presets()).is_empty());
    }

    #[test]
    fn cursor_compositing_stays_in_bounds() {
        let mut img = Raster::new(10, 10, [255; 4]).unwrap();
        composite_cursor(
            &mut img,
            Point::new(0, 0),
            CursorInfo {
                pos: Point::new(2, 2),
            },
        );
        assert_eq!(img.get(2, 2), Some([0, 0, 0, 255]));
        composite_cursor(
            &mut img,
            Point::new(0, 0),
            CursorInfo {
                pos: Point::new(-50, 99),
            },
        );
    }

    #[test]
    fn frozen_screen_serves_crops_in_virtual_coordinates() {
        struct Two;
        impl ScreenSource for Two {
            fn monitors(&self) -> Result<Vec<MonitorInfo>, CaptureError> {
                Ok(vec![
                    MonitorInfo {
                        id: 0,
                        name: "L".into(),
                        rect: Rect::new(-10, 0, 10, 10),
                        dpi: 96,
                        primary: false,
                    },
                    MonitorInfo {
                        id: 1,
                        name: "R".into(),
                        rect: Rect::new(0, 0, 10, 10),
                        dpi: 96,
                        primary: true,
                    },
                ])
            }
            fn windows(&self) -> Result<Vec<WindowInfo>, CaptureError> {
                Ok(vec![])
            }
            fn grab(&self, rect: Rect) -> Result<Raster, CaptureError> {
                let mut r = Raster::new(rect.w, rect.h, [0, 0, 0, 255])?;
                for y in 0..rect.h {
                    for x in 0..rect.w {
                        r.put(
                            x as i32,
                            y as i32,
                            [
                                (rect.x + x as i32 + 10) as u8,
                                (rect.y + y as i32) as u8,
                                0,
                                255,
                            ],
                        );
                    }
                }
                Ok(r)
            }
            fn grab_window(&self, id: u64) -> Result<Raster, CaptureError> {
                Err(CaptureError::NoWindow(id))
            }
            fn cursor(&self) -> Option<CursorInfo> {
                None
            }
            fn foreground(&self) -> Option<WindowInfo> {
                None
            }
        }
        let f = FrozenScreen::snapshot(&Two).unwrap();
        assert_eq!(f.bounds(), Rect::new(-10, 0, 20, 10));
        let g = f.grab(Rect::new(-3, 2, 4, 2)).unwrap();
        assert_eq!(
            g.get(0, 0),
            Some([7, 2, 0, 255]),
            "virtual x=-3 maps to marker 7"
        );
        assert_eq!(g.get(3, 1), Some([10, 3, 0, 255]));
        assert!(f.grab(Rect::new(100, 100, 5, 5)).is_err());
    }
}

fn is_rtl_char(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

/// Windows OCR reports the words of a right-to-left line in left-to-right (visual) order.
/// Reverse each run of consecutive RTL words so the text reads in logical order; Latin words,
/// numbers and punctuation keep their place.
pub fn rtl_logical_order(line: &str) -> String {
    let words: Vec<&str> = line.split_whitespace().collect();
    if !words.iter().any(|w| w.chars().any(is_rtl_char)) {
        return line.to_string();
    }
    let mut out: Vec<&str> = Vec::with_capacity(words.len());
    let mut run: Vec<&str> = Vec::new();
    for w in words {
        if w.chars().any(is_rtl_char) {
            run.push(w);
        } else {
            out.extend(run.drain(..).rev());
            out.push(w);
        }
    }
    out.extend(run.drain(..).rev());
    out.join(" ")
}

#[cfg(test)]
mod rtl_tests {
    use super::rtl_logical_order;

    #[test]
    fn reverses_arabic_runs_only() {
        let visual = "\u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} \u{645}\u{631}\u{62D}\u{628}\u{627} - screenIt";
        let logical = "\u{645}\u{631}\u{62D}\u{628}\u{627} \u{628}\u{627}\u{644}\u{639}\u{627}\u{644}\u{645} - screenIt";
        assert_eq!(rtl_logical_order(visual), logical);
        assert_eq!(rtl_logical_order("Total: 1,250 USD"), "Total: 1,250 USD");
        assert_eq!(rtl_logical_order(""), "");
    }
}
