//! The map as one SVG: the tiles as `<image>`s holding their PNG as `data:` URLs, the places as
//! pins with their names, an optional cross at the centre (where "Add place here" puts a pin)
//! and the attribution the tiles' licence asks for. The shell draws it through `ui-image`, as
//! an `<img>`: its own `data:` images are allowed there, nothing outside it is fetched.

use crate::geo::{TILE, TileAt, View};

/// The attribution OpenStreetMap's licence asks of every map drawn from its tiles.
pub const ATTRIBUTION: &str = "© OpenStreetMap contributors";
/// The most bytes of SVG `ui-image` draws (`MAX_IMAGE_BYTES` in packages/plugin/src/image.ts):
/// a larger answer is refused whole, and the map cleared.
pub const MAX_BYTES: usize = 2_621_440;
/// How a tile's `<image>` ends, after its base64.
const IMAGE_END: &str = "\"/>";

/// A place to draw, in the view's pixels.
pub struct Pin<'a> {
    pub x: f64,
    pub y: f64,
    pub name: &'a str,
    pub selected: bool,
}

/// What to draw.
pub struct Scene<'a> {
    pub view: View,
    /// Each tile with its PNG, or `None` when there is none (drawn as a grey square).
    pub tiles: Vec<(TileAt, Option<Vec<u8>>)>,
    pub pins: Vec<Pin<'a>>,
    pub crosshair: bool,
    /// Draw the pins' names (the tab does; the small panel keeps the dots only).
    pub labels: bool,
}

/// The SVG's text.
pub fn svg(scene: &Scene<'_>) -> String {
    let (w, h) = (scene.view.width, scene.view.height);
    let mut out = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w}\" height=\"{h}\" viewBox=\"0 0 {w} {h}\" \
         font-family=\"system-ui, sans-serif\"><rect width=\"{w}\" height=\"{h}\" fill=\"#dfe3e8\"/>"
    );
    for (tile, png) in &scene.tiles {
        let (x, y) = (tile.left, tile.top);
        match png {
            Some(bytes) => {
                out.push_str(&image_start(tile));
                out.push_str(&base64(bytes));
                out.push_str(IMAGE_END);
            }
            None => out.push_str(&format!(
                "<rect x=\"{x}\" y=\"{y}\" width=\"{TILE}\" height=\"{TILE}\" fill=\"#cfd5dc\" stroke=\"#bcc3cb\"/>"
            )),
        }
    }
    // The selected pin last, so it stands above the others.
    let (plain, chosen): (Vec<&Pin<'_>>, Vec<&Pin<'_>>) =
        scene.pins.iter().partition(|p| !p.selected);
    for pin in plain.into_iter().chain(chosen) {
        draw_pin(&mut out, pin, scene.labels);
    }
    if scene.crosshair {
        let (cx, cy) = (f64::from(w) / 2.0, f64::from(h) / 2.0);
        out.push_str(&format!(
            "<g stroke-width=\"2\" stroke-linecap=\"round\"><path d=\"M{} {cy}h-8M{} {cy}h8M{cx} {}v-8M{cx} {}v8\" stroke=\"#fff\" stroke-width=\"4\"/>\
             <path d=\"M{} {cy}h-8M{} {cy}h8M{cx} {}v-8M{cx} {}v8\" stroke=\"#111\"/></g>",
            cx - 3.0, cx + 3.0, cy - 3.0, cy + 3.0, cx - 3.0, cx + 3.0, cy - 3.0, cy + 3.0
        ));
    }
    // The attribution, bottom right, on a pale band so it reads on any tile.
    let band = 172.0_f64.min(f64::from(w));
    out.push_str(&format!(
        "<rect x=\"{}\" y=\"{}\" width=\"{band}\" height=\"16\" fill=\"#fff\" fill-opacity=\"0.8\"/>\
         <text x=\"{}\" y=\"{}\" font-size=\"11\" text-anchor=\"end\" fill=\"#333\">{ATTRIBUTION}</text></svg>",
        f64::from(w) - band,
        f64::from(h) - 16.0,
        f64::from(w) - 4.0,
        f64::from(h) - 4.0
    ));
    out
}

/// A tile's `<image>` up to its base64.
fn image_start(tile: &TileAt) -> String {
    let (x, y) = (tile.left, tile.top);
    format!(
        "<image x=\"{x}\" y=\"{y}\" width=\"{TILE}\" height=\"{TILE}\" href=\"data:image/png;base64,"
    )
}

/// The bytes `tile` adds to the SVG when drawn from a PNG of `png` bytes: what [`svg`] writes
/// for it, base64 included.
pub fn image_len(tile: &TileAt, png: usize) -> usize {
    image_start(tile).len() + png.div_ceil(3) * 4 + IMAGE_END.len()
}

fn draw_pin(out: &mut String, pin: &Pin<'_>, labels: bool) {
    let (x, y) = (pin.x, pin.y);
    let (fill, r) = if pin.selected {
        ("#2563eb", 8.0)
    } else {
        ("#dc2626", 6.0)
    };
    out.push_str(&format!(
        "<circle cx=\"{x}\" cy=\"{y}\" r=\"{r}\" fill=\"{fill}\" stroke=\"#fff\" stroke-width=\"2\"/>"
    ));
    if labels {
        out.push_str(&format!(
            "<text x=\"{}\" y=\"{}\" font-size=\"12\" font-weight=\"{}\" fill=\"#111\" stroke=\"#fff\" \
             stroke-width=\"3\" paint-order=\"stroke\">{}</text>",
            x + r + 3.0,
            y + 4.0,
            if pin.selected { 700 } else { 500 },
            escape(pin.name)
        ));
    }
}

/// `text` safe inside an SVG element.
pub fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if (c as u32) < 0x20 && c != '\t' => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// Standard base64 with its `=` padding.
pub fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for (i, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if i <= chunk.len() {
                out.push(char::from(ALPHABET[((n >> shift) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;
