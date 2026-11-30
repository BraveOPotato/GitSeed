//! The seed-head glyph: a key drawn so lookalike keys look different (a visual aid, not proof).
use super::*;
use crate::prelude::*;

/// A seed head drawn from every byte of a key: 32 filaments, each byte setting one filament's angle
/// jitter and length, and some seeds "blown away". Two keys that share their first characters look
/// nothing alike, which is what a person comparing keys at a glance needs. A visual aid, not proof.
/// assets/search.js has the same function, so search results and pages draw the same glyph.
pub fn seed_glyph(key: &str, px: u32, grow: bool) -> String {
    let b = hex::decode(key).unwrap_or_default();
    let mut d = String::new();
    if b.len() == 32 {
        for i in 0..32 {
            let (x, y) = (b[i], b[(i + 11) % 32]);
            if (x ^ y) & 7 == 0 {
                continue;
            }
            let a = (i as f64 / 32.0 * 360.0 + ((x & 15) as f64 - 7.5) * 1.6).to_radians();
            let len = 26.0 + (x >> 4) as f64 * 1.3 + (y & 3) as f64 * 1.5;
            let (tx, ty) = (a.cos() * len, a.sin() * len);
            d.push_str(&format!("M{:.1} {:.1}L{tx:.1} {ty:.1}", a.cos() * 6.0, a.sin() * 6.0));
            for k in [-0.5f64, 0.0, 0.5] {
                let f = a + k;
                d.push_str(&format!("M{tx:.1} {ty:.1}L{:.1} {:.1}", tx + f.cos() * 7.0, ty + f.sin() * 7.0));
            }
        }
    }
    format!(
        "<svg class='glyph{}' viewBox='-50 -50 100 100' width={px} height={px} role=img aria-label='Seed-head glyph of key {}'><path d='{d}' fill=none stroke=currentColor stroke-width={} stroke-linecap=round /><circle r=5 fill=currentColor /></svg>",
        if grow { " grow" } else { "" },
        esc(&fpr(key)),
        if px < 48 { "2.4" } else { "1.4" }
    )
}
