//! Rasterizes the Sayzap mark (same geometry as `assets/brand/sayzap-icon.svg`) with 8×8
//! supersampling, so icons are reproducible without any SVG tooling.
//!
//! `cargo run -p sayzap-icongen -- <out-dir>` writes:
//! - `icon-{16,24,32,48,64,128,256,512,1024}.png` — full-colour app icon (macOS squircle grid)
//! - `tray-template-{22,44}.png` — black glyph for the macOS menu bar (template image)
//! - `tray-color-{32,64}.png` — colour glyph tile for Windows/Linux trays
//! - `sayzap.ico` — PNG-compressed ICO with 16–256 px entries

use std::path::Path;

type Rgba = [f32; 4];

const fn rgb(hex: u32) -> Rgba {
    [
        ((hex >> 16) & 255) as f32 / 255.0,
        ((hex >> 8) & 255) as f32 / 255.0,
        (hex & 255) as f32 / 255.0,
        1.0,
    ]
}

const TRANSPARENT: Rgba = [0.0; 4];
const WHITE: Rgba = [1.0, 1.0, 1.0, 1.0];
const BLACK: Rgba = [0.0, 0.0, 0.0, 1.0];
const ZAP: Rgba = rgb(0xFFD23F);
const VOLT: Rgba = rgb(0x7C5CFF);
const ORCHID: Rgba = rgb(0xC14BE6);
const POP: Rgba = rgb(0xFF4D8D);

#[inline]
fn lerp(a: Rgba, b: Rgba, t: f32) -> Rgba {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
        a[3] + (b[3] - a[3]) * t,
    ]
}

/// Inside a rounded rect (x, y, w, h, r) in 1024-unit space.
#[inline]
fn in_rrect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> bool {
    if px < x || py < y || px > x + w || py > y + h {
        return false;
    }
    let cx = px.clamp(x + r, x + w - r);
    let cy = py.clamp(y + r, y + h - r);
    let dx = px - cx;
    let dy = py - cy;
    dx * dx + dy * dy <= r * r
}

#[inline]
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

/// Squared distance from a point to the polygon's edges (avoids per-edge `sqrt()`).
#[inline]
fn dist_sq_to_poly(px: f32, py: f32, pts: &[(f32, f32)]) -> f32 {
    let mut d2 = f32::MAX;
    for i in 0..pts.len() {
        let (ax, ay) = pts[i];
        let (bx, by) = pts[(i + 1) % pts.len()];
        let (dx, dy) = (bx - ax, by - ay);
        let t = (((px - ax) * dx + (py - ay) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
        let (qx, qy) = (ax + t * dx, ay + t * dy);
        let ex = px - qx;
        let ey = py - qy;
        d2 = d2.min(ex * ex + ey * ey);
    }
    d2
}

const BOLT: [(f32, f32); 6] = [
    (571.0, 250.0),
    (433.0, 538.0),
    (506.0, 538.0),
    (455.0, 774.0),
    (595.0, 474.0),
    (520.0, 474.0),
];
const BOLT_STROKE: f32 = 11.0;
const BOLT_STROKE_SQ: f32 = BOLT_STROKE * BOLT_STROKE;
// Axis-aligned bounding box of BOLT expanded by BOLT_STROKE (rejects ~85% of pixels immediately).
const BOLT_MIN_X: f32 = 433.0 - BOLT_STROKE;
const BOLT_MAX_X: f32 = 595.0 + BOLT_STROKE;
const BOLT_MIN_Y: f32 = 250.0 - BOLT_STROKE;
const BOLT_MAX_Y: f32 = 774.0 + BOLT_STROKE;

const BARS: [(f32, f32, f32, f32); 4] = [
    (236.0, 436.0, 64.0, 152.0),
    (340.0, 352.0, 64.0, 320.0),
    (620.0, 352.0, 64.0, 320.0),
    (724.0, 436.0, 64.0, 152.0),
];

#[inline]
fn in_bolt(x: f32, y: f32) -> bool {
    if !(BOLT_MIN_X..=BOLT_MAX_X).contains(&x) || !(BOLT_MIN_Y..=BOLT_MAX_Y).contains(&y) {
        return false;
    }
    in_poly(x, y, &BOLT) || dist_sq_to_poly(x, y, &BOLT) <= BOLT_STROKE_SQ
}

#[inline]
fn in_bars(x: f32, y: f32) -> bool {
    if !(236.0..=788.0).contains(&x) || !(352.0..=672.0).contains(&y) {
        return false;
    }
    BARS.iter().any(|&(bx, by, bw, bh)| in_rrect(x, y, bx, by, bw, bh, 32.0))
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    App,
    Template,
    TrayColor,
}

/// Colour at a point in 1024-unit space, for each kind of icon.
#[inline]
fn shade(kind: Kind, x: f32, y: f32) -> Rgba {
    match kind {
        Kind::App => {
            if !in_rrect(x, y, 100.0, 100.0, 824.0, 824.0, 186.0) {
                return TRANSPARENT;
            }
            if in_bolt(x, y) {
                return ZAP;
            }
            if in_bars(x, y) {
                return WHITE;
            }
            // Diagonal Volt → Pink → Pop gradient plus a soft top glow.
            let t = (((x - 100.0) * 0.84 + (y - 100.0) * 0.94) / (824.0 * 1.78)).clamp(0.0, 1.0);
            let base = if t < 0.58 {
                lerp(VOLT, ORCHID, t / 0.58)
            } else {
                lerp(ORCHID, POP, (t - 0.58) / 0.42)
            };
            let dx = x - 512.0;
            let dy = y - 430.0;
            let g = (1.0 - (dx * dx + dy * dy).sqrt() / 494.0).clamp(0.0, 1.0) * 0.22;
            lerp(base, WHITE, g)
        }
        Kind::Template => {
            // The glyph alone, scaled up to fill the menu-bar slot.
            if in_bolt(x, y) || in_bars(x, y) { BLACK } else { TRANSPARENT }
        }
        Kind::TrayColor => {
            if !in_rrect(x, y, 40.0, 40.0, 944.0, 944.0, 210.0) {
                return TRANSPARENT;
            }
            if in_bolt(x, y) {
                return ZAP;
            }
            if in_bars(x, y) {
                return WHITE;
            }
            lerp(VOLT, POP, ((x + y) / 2048.0).clamp(0.0, 1.0))
        }
    }
}

fn render_rows(kind: Kind, size: u32, y_start: u32, buf: &mut [u8]) {
    const SS: u32 = 8;
    const INV_N: f32 = 1.0 / (SS * SS) as f32;
    // Template icons crop to the glyph's bounding box (236..788 horizontally) for legibility.
    let (ox, oy, span) = match kind {
        Kind::Template => (200.0, 232.0, 624.0),
        _ => (0.0, 0.0, 1024.0),
    };
    let step = span / size as f32;
    let sub_step = step / SS as f32;
    let row_bytes = (size * 4) as usize;
    for (row_idx, row) in buf.chunks_exact_mut(row_bytes).enumerate() {
        let py = y_start + row_idx as u32;
        let base_y = oy + py as f32 * step + 0.5 * sub_step;
        for px in 0..size {
            let base_x = ox + px as f32 * step + 0.5 * sub_step;
            let mut acc = [0.0f32; 4];
            for sy in 0..SS {
                let y = base_y + sy as f32 * sub_step;
                for sx in 0..SS {
                    let x = base_x + sx as f32 * sub_step;
                    let c = shade(kind, x, y);
                    // premultiply
                    acc[0] += c[0] * c[3];
                    acc[1] += c[1] * c[3];
                    acc[2] += c[2] * c[3];
                    acc[3] += c[3];
                }
            }
            let a = acc[3] * INV_N;
            let i = (px * 4) as usize;
            if a > 0.0 {
                let inv_a = INV_N / a;
                for k in 0..3 {
                    row[i + k] = ((acc[k] * inv_a).clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            row[i + 3] = (a * 255.0).round() as u8;
        }
    }
}

fn render(kind: Kind, size: u32) -> Vec<u8> {
    let row_bytes = (size * 4) as usize;
    let mut out = vec![0u8; row_bytes * size as usize];
    let threads = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    if size < 128 || threads <= 1 {
        render_rows(kind, size, 0, &mut out);
        return out;
    }
    let rows_per_chunk = (size as usize).div_ceil(threads).max(1);
    let chunk_bytes = rows_per_chunk * row_bytes;
    std::thread::scope(|scope| {
        for (idx, chunk) in out.chunks_mut(chunk_bytes).enumerate() {
            let y_start = (idx * rows_per_chunk) as u32;
            scope.spawn(move || render_rows(kind, size, y_start, chunk));
        }
    });
    out
}

fn write_png(path: &Path, size: u32, rgba: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut bytes, size, size);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(png::Compression::High);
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
