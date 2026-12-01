//! Run the scrolling capture loop on a real screen area and save every frame plus the stitched
//! result: `cargo run -p screenit-platform --example scroll_probe -- X Y W H OUT_DIR`.
use screenit_capture::{ScreenSource, stitch_vertical};
use screenit_geom::{Point, Rect};
use screenit_platform::Win32Screen;
use screenit_raster::Raster;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn save(r: &Raster, p: &Path) {
    if let Ok(bytes) = screenit_codecs::encode(r, screenit_codecs::Format::Png, 90) {
        let _ = std::fs::write(p, bytes);
    }
}

fn main() {
    screenit_platform::init_dpi_awareness();
    let a: Vec<String> = std::env::args().skip(1).collect();
    let n = |i: usize| a.get(i).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let rect = Rect::new(n(0) as i32, n(1) as i32, n(2) as u32, n(3) as u32);
    let out = PathBuf::from(
        a.get(4)
            .cloned()
            .unwrap_or_else(|| "target/scrolltest".into()),
    );
    let _ = std::fs::create_dir_all(&out);
    let screen = Win32Screen::new();
    let park = Point::new(rect.x + rect.w as i32 + 8, rect.y + rect.h as i32 / 2);
    let _ = screen.move_cursor(park);
    std::thread::sleep(Duration::from_millis(150));
    let Ok(first) = screen.grab(rect) else {
        eprintln!("grab failed");
        return;
    };
    let mut frames = vec![first];
    let centre = Point::new(rect.x + rect.w as i32 / 2, rect.y + rect.h as i32 / 2);
    for _ in 1..30 {
        if screen.scroll(centre, 3).is_err() {
            break;
        }
        std::thread::sleep(Duration::from_millis(120));
        let _ = screen.move_cursor(park);
        let Ok(mut next) = screen.grab(rect) else {
            break;
        };
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(60));
            let Ok(again) = screen.grab(rect) else {
                break;
            };
            let stable = next.mean_abs_diff(&again).is_some_and(|d| d < 0.001);
            next = again;
            if stable {
                break;
            }
        }
        let same = frames
            .last()
            .and_then(|f| f.mean_abs_diff(&next))
            .is_some_and(|d| d < 0.01);
        if same {
            break;
        }
        frames.push(next);
    }
    for (i, f) in frames.iter().enumerate() {
        save(f, &out.join(format!("frame_{i:02}.png")));
    }
    match stitch_vertical(&frames) {
        Ok(s) => {
            println!("{} frames -> {}x{}", frames.len(), s.width(), s.height());
            save(&s, &out.join("stitched.png"));
        }
        Err(e) => eprintln!("stitch failed: {e}"),
    }
}
