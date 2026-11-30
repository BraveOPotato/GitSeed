//! Formatting shared by the CLI and the web pages.
use crate::prelude::*;

pub fn human(n: u64) -> String {
    let (mut v, mut u) = (n as f64, "B");
    for unit in ["KiB", "MiB", "GiB", "TiB"] {
        if v < 1024.0 {
            break;
        }
        v /= 1024.0;
        u = unit;
    }
    if u == "B" { format!("{n} B") } else { format!("{v:.1} {u}") }
}

pub fn fmt_time(us: i64) -> String {
    let secs = us / 1_000_000;
    let days = secs.div_euclid(86400);
    // civil-from-days (Howard Hinnant)
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let mo = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if mo <= 2 { y + 1 } else { y };
    let rem = secs.rem_euclid(86400);
    format!("{y:04}-{mo:02}-{d:02} {:02}:{:02} UTC", rem / 3600, rem % 3600 / 60)
}

pub fn short_ref(r: &str) -> &str {
    r.trim_start_matches("refs/heads/").trim_start_matches("refs/tags/")
}

pub fn parse_size(s: &str) -> Result<u64> {
    let s = s.trim();
    let (num, mul) = [("TiB", 1u64 << 40), ("GiB", 1 << 30), ("MiB", 1 << 20), ("KiB", 1 << 10), ("TB", 1_000_000_000_000), ("GB", 1_000_000_000), ("MB", 1_000_000), ("B", 1)]
        .iter()
        .find_map(|(u, m)| s.strip_suffix(u).map(|n| (n.trim(), *m)))
        .unwrap_or((s, 1));
    Ok((num.parse::<f64>().with_context(|| format!("bad size {s}"))? * mul as f64) as u64)
}

pub(crate) fn fmt_age(us: i64) -> String {
    let h = (now_us() - us) / 3_600_000_000;
    if h < 48 { format!("updated {h}h ago") } else { format!("updated {}d ago", h / 24) }
}
