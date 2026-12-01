//! Rasterizes the Sayzap mark (same geometry as `assets/brand/sayzap-icon.svg`) with 8×8
//! supersampling, so icons are reproducible without any SVG tooling.
//!
//! `cargo run -p sayzap-icongen -- <out-dir>` writes:
//! - `icon-{16,32,64,128,256,512,1024}.png` — full-colour app icon (macOS squircle grid)
//! - `tray-template-{22,44}.png` — black glyph for the macOS menu bar (template image)
//! - `tray-color-{32,64}.png` — colour glyph tile for Windows/Linux trays
//! - `sayzap.ico` — PNG-compressed ICO with 16–256 px entries

use std::path::Path;

type Rgba = [f32; 4];

fn hex(h: &str) -> Rgba {
    let v = u32::from_str_radix(h.trim_start_matches('#'), 16).unwrap();
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0]
}

fn lerp(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

/// Inside a rounded rect (x, y, w, h, r) in 1024-unit space.
fn in_rrect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    if px < x || py < y || px > x + w || py > y + h {
        return false;
    }
    let cx = px.clamp(x + r, x + w - r);
    let cy = py.clamp(y + r, y + h - r);
    (px - cx).powi(2) + (py - cy).powi(2) <= r * r
}

fn in_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = pts[i];
        let (xj, yj) = pts[j];
        if (yi > py) != (yj > py) && px < (xj - xi) * (py - yi) / (yj - yi) + xi {
            inside = !inside;
        }
        j = i;
    }
    inside
}

/// Distance from a point to the polygon's edges (for the bolt's rounded stroke).
fn dist_to_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut d = f32::MAX;
    for i in 0..pts.len() {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % pts.len()];
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let (qx, qy) = (ax + t * dx, ay + t * dy);
        d = d.min(((px - qx).powi(2) + (py - qy).powi(2)).sqrt());
    }
    d
}

const BOLT: [(f32, f32); 6] = [(571.0, 250.0), (433.0, 538.0), (506.0, 538.0), (455.0, 774.0), (595.0, 474.0), (520.0, 474.0)];
const BARS: [(f32, f32, f32, f32); 4] = [(236.0, 436.0, 64.0, 152.0), (340.0, 352.0, 64.0, 320.0), (620.0, 352.0, 64.0, 320.0), (724.0, 436.0, 64.0, 152.0)];

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    App,
    Template,
    TrayColor,
}

/// Colour at a point in 1024-unit space, for each kind of icon.
fn shade(kind: Kind, x: f32, y: f32) -> Rgba {
    let bolt = in_poly(x, y, &BOLT) || dist_to_poly(x, y, &BOLT) <= 11.0;
    let bar = BARS.iter().any(|&(bx, by, bw, bh)| in_rrect(x, y, bx, by, bw, bh, 32.0));
    match kind {
        Kind::App => {
            if !in_rrect(x, y, 100.0, 100.0, 824.0, 824.0, 186.0) {
                return [0.0; 4];
            }
            if bolt {
                return hex("#FFD23F");
            }
            if bar {
                return [1.0, 1.0, 1.0, 1.0];
            }
            // Diagonal Volt → Pink → Pop gradient plus a soft top glow.
            let t = (((x - 100.0) * 0.84 + (y - 100.0) * 0.94) / (824.0 * 1.78)).clamp(0.0, 1.0);
            let base = if t < 0.58 { lerp(hex("#7C5CFF"), hex("#C14BE6"), t / 0.58) } else { lerp(hex("#C14BE6"), hex("#FF4D8D"), (t - 0.58) / 0.42) };
            let g = (1.0 - (((x - 512.0).powi(2) + (y - 430.0).powi(2)).sqrt() / 494.0)).clamp(0.0, 1.0) * 0.22;
            lerp(base, [1.0, 1.0, 1.0, 1.0], g)
        }
        Kind::Template => {
            // The glyph alone, scaled up to fill the menu-bar slot.
            if bolt || bar { [0.0, 0.0, 0.0, 1.0] } else { [0.0; 4] }
        }
        Kind::TrayColor => {
            if !in_rrect(x, y, 40.0, 40.0, 944.0, 944.0, 210.0) {
                return [0.0; 4];
            }
            if bolt {
                return hex("#FFD23F");
            }
            if bar {
                return [1.0, 1.0, 1.0, 1.0];
            }
            lerp(hex("#7C5CFF"), hex("#FF4D8D"), ((x + y) / 2048.0).clamp(0.0, 1.0))
        }
    }
}

fn render(kind: Kind, size: u32) -> Vec<u8> {
    let ss = 8u32;
    // Template icons crop to the glyph's bounding box (236..788 horizontally) for legibility.
    let (ox, oy, span) = match kind {
        Kind::Template => (200.0, 232.0, 624.0),
        _ => (0.0, 0.0, 1024.0),
    };
    let mut out = vec![0u8; (size * size * 4) as usize];
    for py in 0..size {
        for px in 0..size {
            let mut acc = [0.0f32; 4];
            for sy in 0..ss {
                for sx in 0..ss {
                    let x = ox + (px as f32 + (sx as f32 + 0.5) / ss as f32) / size as f32 * span;
                    let y = oy + (py as f32 + (sy as f32 + 0.5) / ss as f32) / size as f32 * span;
                    let c = shade(kind, x, y);
                    // premultiply
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let n = (ss * ss) as f32;
            let a = acc[3] / n;
            let i = ((py * size + px) * 4) as usize;
            if a > 0.0 {
                for k in 0..3 {
                    out[i + k] = ((acc[k] / n / a).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            out[i + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

fn write_png(path: &Path, size: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut w = enc.write_header().unwrap();
        w.write_image_data(rgba).unwrap();
    }
    std::fs::write(path, &bytes).unwrap();
    bytes
}

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "assets/icons".into());
    let out = Path::new(&out);
    std::fs::create_dir_all(out).unwrap();
    let mut ico_entries = Vec::new();
    for size in [16u32, 24, 32, 48, 64, 128, 256, 512, 1024] {
        let px = render(Kind::App, size);
        let bytes = write_png(&out.join(format!("icon-{size}.png")), size, &px);
        if size <= 256 {
            ico_entries.push((size, bytes));
        }
    }
    for size in [22u32, 44] {
        write_png(&out.join(format!("tray-template-{size}.png")), size, &render(Kind::Template, size));
    }
    for size in [32u32, 64] {
        write_png(&out.join(format!("tray-color-{size}.png")), size, &render(Kind::TrayColor, size));
    }
    // ICO with PNG-compressed images (Vista+).
    let mut ico = Vec::new();
    ico.extend_from_slice(&[0, 0, 1, 0]);
    ico.extend_from_slice(&(ico_entries.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * ico_entries.len() as u32;
    for (size, bytes) in &ico_entries {
        let dim = if *size >= 256 { 0u8 } else { *size as u8 };
        ico.extend_from_slice(&[dim, dim, 0, 0, 1, 0, 32, 0]);
        ico.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        ico.extend_from_slice(&offset.to_le_bytes());
        offset += bytes.len() as u32;
    }
    for (_, bytes) in &ico_entries {
        ico.extend_from_slice(bytes);
    }
    std::fs::write(out.join("sayzap.ico"), ico).unwrap();
    eprintln!("wrote icons to {}", out.display());
}
