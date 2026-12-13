//! Sayzap's look: brand colours, type, icons and the small building blocks every page uses.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::LazyLock;

use rune::tok::{self, radius, space, type_};
use rune::{Color, El, Family, Icon, TextStyle, col, el, icon, row, text};
use rune_kit::ScrollBar;
use sayzap_core::styles::Style;

pub const FONT_BRICOLAGE: &[u8] = include_bytes!("../../assets/fonts/BricolageGrotesque-Variable.ttf");
pub const FONT_JETBRAINS: &[u8] = include_bytes!("../../assets/fonts/JetBrainsMono-Variable.ttf");
pub const FONTS: &[&[u8]] = &[FONT_BRICOLAGE, FONT_JETBRAINS];
pub const FAMILIES: (&str, &str) = ("Inter", "JetBrains Mono, ui-monospace");

pub const DISPLAY: TextStyle = TextStyle::new(30.0, 800.0).family(Family::Named("Bricolage Grotesque")).tracking(-0.5);
pub const H1: TextStyle = TextStyle::new(23.0, 800.0).family(Family::Named("Bricolage Grotesque")).tracking(-0.3);
pub const H2: TextStyle = TextStyle::new(15.0, 650.0);
pub const BODY: TextStyle = type_::BODY;
pub const SMALL: TextStyle = TextStyle::new(12.0, 420.0);
pub const LABEL: TextStyle = type_::LABEL;
pub const MONO: TextStyle = TextStyle::new(11.5, 550.0).family(Family::Mono);
pub const MICRO_MONO: TextStyle = TextStyle::new(10.5, 600.0).family(Family::Mono).tracking(0.5);
pub const KEYCAP_BIG: TextStyle = TextStyle::new(17.0, 650.0).tracking(-0.1);
pub const KEYCAP_SM: TextStyle = TextStyle::new(12.0, 600.0);
pub const STAT: TextStyle = TextStyle::new(26.0, 800.0).family(Family::Named("Bricolage Grotesque")).tracking(-0.4);

pub struct BrandColors {
    pub volt_grad: Color,
    pub orchid_grad: Color,
    pub pop_grad: Color,
    pub zap_grad: Color,
    pub dark_bg: Color,
    pub light_bg: Color,
    pub dark_fg: Color,
    pub light_fg: Color,
    pub dark_volt: Color,
    pub light_volt: Color,
    pub dark_muted: Color,
    pub light_muted: Color,
    pub dark_card: Color,
    pub dark_pop: Color,
    pub light_pop: Color,
    pub dark_mint: Color,
    pub light_mint: Color,
    pub dark_tangerine: Color,
    pub light_tangerine: Color,
    pub dark_sidebar: Color,
    pub light_sidebar: Color,
    pub dark_inset: Color,
    pub light_inset: Color,
    pub light_zap_ink: Color,
    pub dark_keycap: Color,
}

pub static BRAND: LazyLock<BrandColors> = LazyLock::new(|| {
    let h = |s: &str| rune::color::hex(s).unwrap_or(Color::BLACK);
    BrandColors {
        volt_grad: h("#7C5CFF"),
        orchid_grad: h("#C44CE8"),
        pop_grad: h("#FF4D8D"),
        zap_grad: h("#FFD23F"),
        dark_bg: h("#100E17"),
        light_bg: h("#FAF7F2"),
        dark_fg: h("#F5F2FB"),
        light_fg: h("#14121B"),
        dark_volt: h("#9B82FF"),
        light_volt: h("#6B4BF5"),
        dark_muted: h("#A7A0B8"),
        light_muted: h("#5A5568"),
        dark_card: h("#191624"),
        dark_pop: h("#FF5C97"),
        light_pop: h("#E63779"),
        dark_mint: h("#2EE6A6"),
        light_mint: h("#0B8F62"),
        dark_tangerine: h("#FF964F"),
        light_tangerine: h("#D96216"),
        dark_sidebar: h("#0B0911"),
        light_sidebar: h("#F2EEE8"),
        dark_inset: h("#120F1C"),
        light_inset: h("#F4F1EC"),
        light_zap_ink: h("#A37300"),
        dark_keycap: h("#262236"),
    }
});

const DOT_KEYS: [&str; 5] = ["d0", "d1", "d2", "d3", "d4"];
const SEP_KEYS: [&str; 16] = [
    "sep0", "sep1", "sep2", "sep3", "sep4", "sep5", "sep6", "sep7",
    "sep8", "sep9", "sep10", "sep11", "sep12", "sep13", "sep14", "sep15",
];

type PaintSlot = Option<(u32, Rc<Paint>)>;

thread_local! {
    /// Keyed by `(dark, scale_bits)` so `Paint::new` returns an `Rc<Paint>` with zero heap
    /// allocations or `Kit` clones per frame.
    static PAINT_CACHE: RefCell<[PaintSlot; 2]> = const { RefCell::new([None, None]) };
}

/// Everything a view needs to paint itself.
#[derive(Clone)]
pub struct Paint {
    pub dark: bool,
    pub t: tok::Theme,
    pub k: rune_kit::Kit,
    pub volt: Color,
    pub pop: Color,
    pub zap: Color,
    pub mint: Color,
    pub tangerine: Color,
    pub bg: Color,
    pub sidebar: Color,
    pub surface_inset: Color,
    pub hair: f32,
}

impl Paint {
    fn build(dark: bool, scale: f32) -> Self {
        let b = &*BRAND;
        let bg = if dark { b.dark_bg } else { b.light_bg };
        let fg = if dark { b.dark_fg } else { b.light_fg };
        let volt = if dark { b.dark_volt } else { b.light_volt };
        let mut k = rune_kit::Kit::from_palette(rune_kit::PaletteSeed { bg, fg, accent: volt });
        k.c.border_focus = volt;
        k.radius.md = 9.0;
        let mut t = tok::theme(dark);
        t.bg = bg;
        t.text = fg;
        t.text_secondary = if dark { b.dark_muted } else { b.light_muted };
        t.card = if dark { b.dark_card } else { Color::WHITE };
        t.card_border = if dark { Color::WHITE.alpha(0.085) } else { b.light_fg.alpha(0.085) };
        t.separator = if dark { Color::WHITE.alpha(0.075) } else { b.light_fg.alpha(0.075) };
        Self {
            dark,
            t,
            k,
            volt,
            pop: if dark { b.dark_pop } else { b.light_pop },
            zap: b.zap_grad,
            mint: if dark { b.dark_mint } else { b.light_mint },
            tangerine: if dark { b.dark_tangerine } else { b.light_tangerine },
            bg,
            sidebar: if dark { b.dark_sidebar } else { b.light_sidebar },
            surface_inset: if dark { b.dark_inset } else { b.light_inset },
            hair: 1.0 / scale.max(1.0),
        }
    }

    pub fn new(dark: bool, scale: f32) -> Rc<Self> {
        let clamped = scale.max(1.0);
        let bits = clamped.to_bits();
        PAINT_CACHE.with(|cache| {
            let mut slot = cache.borrow_mut();
            let idx = usize::from(dark);
            if let Some((cached_bits, rc)) = &slot[idx]
                && *cached_bits == bits
            {
                return Rc::clone(rc);
            }
            let rc = Rc::new(Self::build(dark, clamped));
            slot[idx] = Some((bits, Rc::clone(&rc)));
            rc
        })
    }

    pub fn muted(&self) -> Color {
        self.t.text_secondary
    }

    pub fn zap_ink(&self) -> Color {
        if self.dark { self.zap } else { BRAND.light_zap_ink }
    }
}

pub fn style_tint(p: &Paint, style: Style) -> Color {
    match style {
        Style::Clean => p.volt,
        Style::Email => p.pop,
        Style::Chat => p.mint,
        Style::Notes => p.tangerine,
        Style::CodeComment => p.zap_ink(),
        Style::Verbatim => p.muted(),
    }
}

// ----------------------------------------------------------------- icons (16 pt line icons)

macro_rules! line_icon {
    ($name:ident, $id:literal, $body:literal) => {
        pub static $name: Icon = Icon {
            name: $id,
            view: 16.0,
            body: concat!(r#"<g fill="none" stroke="currentColor" stroke-width="1.45" stroke-linecap="round" stroke-linejoin="round">"#, $body, "</g>"),
        };
    };
}

line_icon!(I_HOME, "sz-home", r#"<path d="M2.5 7.2 8 2.8l5.5 4.4V13a.5.5 0 0 1-.5.5H9.6V10H6.4v3.5H3a.5.5 0 0 1-.5-.5z"/>"#);
line_icon!(I_HISTORY, "sz-history", r#"<circle cx="8" cy="8" r="5.6"/><path d="M8 4.8V8l2.2 1.4"/>"#);
line_icon!(I_STYLES, "sz-styles", r#"<path d="M3 13 10.5 5.5M9.3 4.3l2.4 2.4M12 2v2M13 3h-2M4.5 2.5v1.6M5.3 3.3H3.7M13.2 10v1.6M14 10.8h-1.6"/>"#);
line_icon!(I_VOCAB, "sz-vocab", r#"<path d="M3 3.2h4.2c.6 0 .8.4.8.9v9.3c0-.6-.4-.9-1-.9H3z M13 3.2H8.8c-.6 0-.8.4-.8.9v9.3c0-.6.4-.9 1-.9h4z"/>"#);
line_icon!(I_MODELS, "sz-models", r#"<rect x="4" y="4" width="8" height="8" rx="1.2"/><rect x="6.3" y="6.3" width="3.4" height="3.4" rx=".4"/><path d="M6 1.8V4M10 1.8V4M6 12v2.2M10 12v2.2M1.8 6H4M1.8 10H4M12 6h2.2M12 10h2.2"/>"#);
line_icon!(I_SETTINGS, "sz-settings", r#"<circle cx="8" cy="8" r="2"/><path d="M8 1.8v1.6M8 12.6v1.6M3.6 3.6l1.1 1.1M11.3 11.3l1.1 1.1M1.8 8h1.6M12.6 8h1.6M3.6 12.4l1.1-1.1M11.3 4.7l1.1-1.1"/>"#);
line_icon!(I_INFO, "sz-info", r#"<circle cx="8" cy="8" r="5.8"/><path d="M8 7.3v3.6M8 5.1v.1"/>"#);
line_icon!(I_MIC, "sz-mic", r#"<rect x="5.8" y="1.8" width="4.4" height="7.6" rx="2.2"/><path d="M3.6 7.6a4.4 4.4 0 0 0 8.8 0M8 12v2.2"/>"#);
line_icon!(I_BOLT, "sz-bolt", r#"<path d="M9 1.8 3.8 9h3.6L6.8 14.2 12.2 7H8.6z"/>"#);
line_icon!(I_COPY, "sz-copy", r#"<rect x="5.3" y="5.3" width="8" height="8" rx="1.3"/><path d="M10.7 5.3V3.6c0-.7-.5-1.1-1.1-1.1H3.6c-.7 0-1.1.4-1.1 1.1v6c0 .7.4 1.1 1.1 1.1h1.7"/>"#);
line_icon!(I_TRASH, "sz-trash", r#"<path d="M2.8 4.3h10.4M6.3 4.3V2.8h3.4v1.5M4.2 4.3l.6 8.8c0 .6.5 1 1.1 1h4.2c.6 0 1-.4 1.1-1l.6-8.8"/>"#);
line_icon!(I_CHECK, "sz-check", r#"<path d="m3.2 8.4 3 3 6.6-6.8"/>"#);
line_icon!(I_LOCK, "sz-lock", r#"<rect x="3.2" y="7" width="9.6" height="6.8" rx="1.3"/><path d="M5.3 7V5.2a2.7 2.7 0 0 1 5.4 0V7"/>"#);
line_icon!(I_X, "sz-x", r#"<path d="m4 4 8 8M12 4l-8 8"/>"#);
line_icon!(I_SHIELD, "sz-shield", r#"<path d="M8 1.9 3 3.8v4c0 3 2.1 5.1 5 6.3 2.9-1.2 5-3.3 5-6.3v-4z"/><path d="m5.8 8.1 1.6 1.6 3-3.1"/>"#);
line_icon!(I_CHIP, "sz-chip", r#"<rect x="2.5" y="3.5" width="11" height="9" rx="1.5"/><path d="M5 9.8 7 7.6l1.6 1.4L11 6.2"/>"#);

/// The app mark: gradient tile with waveform bars and the yellow bolt, drawn with shapes so it's
/// crisp at any scale.
pub fn logo(p: &Paint, size: f32) -> El {
    let b = &*BRAND;
    let r = size * 0.23;
    let bar = |x: f32, h: f32| el().absolute(x * size, (0.5 - h / 2.0) * size).size(0.064 * size, h * size).radius(0.032 * size).fill(Color::WHITE);
    el().key("logo")
        .size(size, size)
        .radius(r)
        .linear_gradient(std::f32::consts::PI * 0.75, [(0.0, b.volt_grad), (0.56, b.orchid_grad), (1.0, b.pop_grad)])
        .shadow(size * 0.08, size * 0.24, b.volt_grad.alpha(0.28))
        .a11y_hidden()
        .child(bar(0.165, 0.18))
        .child(bar(0.297, 0.38))
        .child(bar(0.642, 0.38))
        .child(bar(0.773, 0.18))
        .child(el().absolute(0.21 * size, 0.21 * size).size(0.58 * size, 0.58 * size).child(icon(&BOLT_FILLED, 0.58 * size).color(p.zap)))
}

pub static BOLT_FILLED: Icon = Icon {
    name: "sz-bolt-filled",
    view: 16.0,
    body: r#"<path d="M10.2 0.6 3 9.4h4.4l-1.6 6 7.2-8.8H8.6z" fill="currentColor"/>"#,
};

/// A subtle spectrum divider / accent bar (Volt → Pop → Zap).
pub fn spectrum_bar(key: &'static str, height: f32) -> El {
    let b = &*BRAND;
    el().key(key)
        .w_full()
        .h(height)
        .linear_gradient(
            std::f32::consts::FRAC_PI_2,
            [(0.0, b.volt_grad), (0.55, b.pop_grad), (1.0, b.zap_grad)],
        )
        .a11y_hidden()
}

// ----------------------------------------------------------------- building blocks

pub fn page(p: &Paint, key: &'static str, title: &str, subtitle: &str, body: El) -> El {
    col()
        .key(key)
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(rune::ScrollSpec::default())
        .scroll_edge_fade(14.0)
        .child(
            col()
                .key("page-center")
                .w_full()
                .items_center()
                .child(
                    col()
                        .key("page-body")
                        .w_full()
                        .max_w(980.0)
                        .px(26.0)
                        .pt(22.0)
                        .pb(28.0)
                        .gap(18.0)
                        .child(
                            col().key("page-head").gap(4.0)
                                .child(text(title).key("page-title").role("heading").level(1).font(H1).color(p.t.text))
                                .children((!subtitle.is_empty()).then(|| text(subtitle.to_string()).key("page-sub").wrap().font(BODY).color(p.muted()))),
                        )
                        .child(body),
                ),
        )
        .scroll_bar(&p.k)
}

/// A titled card of rows separated by hairlines. Clipped to its rounded border so content never spills.
pub fn section(p: &Paint, key: &str, title: &str, rows: Vec<El>) -> El {
    let b = &*BRAND;
    let n = rows.len();
    let mut card = col()
        .key("card")
        .w_full()
        .fill(p.t.card)
        .radius(radius::LG)
        .clip_rounded(radius::LG)
        .border(p.hair, p.t.card_border)
        .shadow(1.5, 6.0, if p.dark { Color::BLACK.alpha(0.28) } else { b.light_fg.alpha(0.04) })
        .padding(space::S1);
    for (i, r) in rows.into_iter().enumerate() {
        card = card.child(r);
        if i + 1 < n {
            let sep = if let Some(&k) = SEP_KEYS.get(i) {
                el().key(k)
            } else {
                el().key(format!("sep{i}"))
            };
            card = card.child(sep.h(p.hair).mx(space::S3).fill(p.t.separator).a11y_hidden());
        }
    }
    col().key(key.to_string()).gap(8.0).w_full()
        .children((!title.is_empty()).then(|| text(title.to_string()).key("section-title").role("heading").level(2).font(type_::SECTION).color(p.muted()).ml(space::S3)))
        .child(card)
}

/// Label (+ optional detail) on the left, a control on the right.
pub fn row_item(p: &Paint, key: &str, label: &str, detail: Option<&str>, control: El) -> El {
    row()
        .key(key.to_string())
        .min_h(48.0)
        .w_full()
        .px(space::S3)
        .py(9.0)
        .gap(16.0)
        .center_y()
        .justify_between()
        .child(
            col().key("text").gap(2.0).grow(1.0).shrink().min_w(0.0)
                .child(text(label.to_string()).key("label").font(BODY).color(p.t.text))
                .children(detail.map(|d| text(d.to_string()).key("detail").wrap().font(SMALL).color(p.muted()))),
        )
        .child(control)
}

pub fn toggle_row(p: &Paint, key: &str, label: &str, detail: Option<&str>, on: bool, flip: impl Fn(&mut crate::state::Ui) + 'static) -> El {
    let sw = rune_kit::Switch::new(on).label(label.to_string()).hide_label().on_toggle(flip).build(&p.k).key(format!("{key}-switch"));
    row_item(p, key, label, detail, sw)
}

/// A small rounded label with crisp contrast in both light and dark modes.
pub fn chip(p: &Paint, key: &str, label: &str, tint: Color) -> El {
    el().key(key.to_string())
        .h(22.0)
        .px(9.0)
        .center()
        .radius(11.0)
        .fill(tint.alpha(if p.dark { 0.18 } else { 0.11 }))
        .border(p.hair, tint.alpha(if p.dark { 0.30 } else { 0.22 }))
        .child(text(label.to_string()).key("chip-label").font(LABEL).color(if p.dark { tint.mix(Color::WHITE, 0.32) } else { tint.mix(Color::BLACK, 0.22) }))
}

/// A tactile 3D keyboard keycap, e.g. "Right ⌥ Option". Uses Inter so Mac modifier glyphs stay crisp.
pub fn keycap(p: &Paint, key: &str, label: &str, big: bool) -> El {
    let b = &*BRAND;
    let h = if big { 40.0 } else { 26.0 };
    let r = if big { 10.0 } else { 7.0 };
    el().key(key.to_string())
        .h(h)
        .px(if big { 16.0 } else { 10.0 })
        .center()
        .radius(r)
        .fill(if p.dark { b.dark_keycap } else { Color::WHITE })
        .border(1.0, if p.dark { Color::WHITE.alpha(0.18) } else { b.light_fg.alpha(0.18) })
        .shadow(if big { 3.5 } else { 1.5 }, 0.0, if p.dark { Color::BLACK.alpha(0.65) } else { b.light_fg.alpha(0.14) })
        .child(text(label.to_string()).key("keycap-label").font(if big { KEYCAP_BIG } else { KEYCAP_SM }).color(p.t.text))
}

pub fn button(p: &Paint, key: &str, label: &str, primary: bool, f: impl Fn(&mut crate::state::Ui, &mut rune::Tx) + 'static) -> El {
    let variant = if primary { rune_kit::ButtonVariant::Contrast } else { rune_kit::ButtonVariant::Neutral };
    rune_kit::Button::new(label.to_string()).variant(variant).on_press(f).build(&p.k).key(key.to_string())
}

/// The brand call-to-action: Volt→Pop gradient pill with crisp focus ring and tactile depth.
pub fn cta(p: &Paint, key: &str, label: &str, f: impl Fn(&mut crate::state::Ui, &mut rune::Tx) + 'static) -> El {
    let b = &*BRAND;
    el().key(key.to_string())
        .role("button")
        .label(label.to_string())
        .focusable(true)
        .press_on_return()
        .h(38.0)
        .px(20.0)
        .center()
        .radius(19.0)
        .linear_gradient(std::f32::consts::FRAC_PI_2, [(0.0, b.volt_grad), (1.0, b.pop_grad)])
        .border(1.0, Color::WHITE.alpha(0.22))
        .shadow(4.0, 16.0, b.pop_grad.alpha(if p.dark { 0.34 } else { 0.28 }))
        .hover_border(Color::WHITE.alpha(0.55))
        .press_scale(0.97)
        .cursor(rune::Cursor::Pointer)
        .on_press(f)
        .child(text(label.to_string()).key("cta-label").font(TextStyle::new(13.5, 700.0)).color(Color::WHITE).a11y_hidden())
}

pub fn link(p: &Paint, key: &str, label: &str, f: impl Fn(&mut crate::state::Ui, &mut rune::Tx) + 'static) -> El {
    el().key(key.to_string())
        .role("link")
        .label(label.to_string())
        .focusable(true)
        .press_on_return()
        .px(6.0)
        .py(3.0)
        .radius(6.0)
        .hover(p.volt.alpha(0.10))
        .cursor(rune::Cursor::Pointer)
        .on_press(f)
        .child(text(label.to_string()).key("link-label").font(LABEL).color(p.volt).a11y_hidden())
}

pub fn note(p: &Paint, key: &str, message: &str, tint: Color) -> El {
    note_with(p, key, message, tint, None)
}

/// A tinted note, optionally with its fix-it button inside on the right.
pub fn note_with(p: &Paint, key: &str, message: &str, tint: Color, action: Option<El>) -> El {
    row().key(key.to_string())
        .w_full()
        .gap(12.0)
        .px(14.0)
        .py(12.0)
        .center_y()
        .radius(12.0)
        .fill(tint.alpha(if p.dark { 0.14 } else { 0.09 }))
        .border(1.0, tint.alpha(if p.dark { 0.34 } else { 0.28 }))
        .role("note")
        .child(el().key("dot").size(8.0, 8.0).radius(4.0).fill(tint).a11y_hidden())
        .child(text(message.to_string()).key("note-text").grow(1.0).shrink().min_w(0.0).wrap().font(BODY).color(p.t.text))
        .children(action)
}

/// A thin progress bar (0…1) with an accessible percentage name.
pub fn bar(p: &Paint, key: &str, value: f32, tint: Color) -> El {
    let v = value.clamp(0.0, 1.0);
    let pct = (v * 100.0).round() as u32;
    el().key(key.to_string())
        .h(7.0)
        .w_full()
        .radius(3.5)
        .clip_rounded(3.5)
        .fill(p.t.control_track)
        .role("progressbar")
        .label(format!("Download progress: {pct}%"))
        .range_value(v as f64 * 100.0, 0.0, 100.0)
        .child(
            el().key("fill")
                .h_full()
                .w_frac(v)
                .radius(3.5)
                .fill(tint)
                .motion(rune::tok::motion::DEFAULT),
        )
}

/// Five dots for speed/accuracy ratings, with an accessible rating label.
pub fn dots(p: &Paint, key: &str, metric: &str, n: u8, tint: Color) -> El {
    let mut r = row()
        .key(key.to_string())
        .gap(3.0)
        .role("img")
        .label(format!("{metric}: {n} of 5"));
    for (i, &dot_key) in DOT_KEYS.iter().enumerate() {
        r = r.child(el().key(dot_key).size(6.0, 6.0).radius(3.0).fill(if (i as u8) < n { tint } else { p.t.control_track }).a11y_hidden());
    }
    r
}

pub fn spacer() -> El {
    el().grow(1.0)
}

/// 48912 → "48,912".
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let len = s.len();
    let mut out = String::with_capacity(len + len / 3);
    for (i, ch) in s.bytes().enumerate() {
        if i > 0 && (len - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch as char);
    }
    out
}

/// Minutes as "45 min" or "17.6 h".
pub fn minutes(m: u64) -> String {
    if m >= 120 { format!("{:.1} h", m as f64 / 60.0) } else { format!("{m} min") }
}

pub fn mb(bytes: u64) -> String {
    let m = bytes as f64 / (1024.0 * 1024.0);
    if m >= 1000.0 { format!("{:.1} GB", m / 1024.0) } else { format!("{m:.0} MB") }
}
