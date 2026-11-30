//! Disk reserve, upload schedule and monthly upload cap.
use super::*;
use crate::prelude::*;
use crate::net::{Net};

/// Free bytes on the filesystem holding the store.
pub fn free_space() -> u64 {
    #[cfg(unix)]
    {
        let p = std::ffi::CString::new(home().to_string_lossy().as_bytes()).unwrap_or_default();
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        // SAFETY: p is a valid NUL-terminated path and s a properly sized out-parameter.
        if unsafe { libc::statvfs(p.as_ptr(), &mut s) } == 0 {
            return (s.f_bavail as u64).saturating_mul(s.f_frsize as u64);
        }
    }
    u64::MAX
}

/// Upload limit in KiB/s for this minute of the (UTC) day; None = unlimited.
pub fn upload_limit(schedule: &str, up_kbps: Option<u32>, minute: u32, month_cap_hit: bool) -> Option<u32> {
    if month_cap_hit {
        return Some(1);
    }
    let parse = |w: &str| -> Option<Option<u32>> {
        match w.trim() {
            "full" => Some(up_kbps),
            "off" => Some(Some(1)),
            p => p.strip_suffix('%').and_then(|n| n.trim().parse::<u32>().ok()).map(|pct| Some(up_kbps.unwrap_or(10_000).saturating_mul(pct) / 100).map(|v| v.max(1))),
        }
    };
    let hm = |t: &str| t.split_once(':').and_then(|(h, m)| Some(h.trim().parse::<u32>().ok()? * 60 + m.trim().parse::<u32>().ok()?));
    let mut fallback = up_kbps;
    for part in schedule.split(';').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(w) = part.strip_prefix("else") {
            fallback = parse(w).unwrap_or(up_kbps);
            continue;
        }
        let Some((span, what)) = part.split_once(' ') else { continue };
        let Some((a, b)) = span.split_once('-').and_then(|(a, b)| Some((hm(a)?, hm(b)?))) else { continue };
        let inside = if a <= b { minute >= a && minute < b } else { minute >= a || minute < b };
        if inside {
            return parse(what).unwrap_or(up_kbps);
        }
    }
    fallback
}

/// Bytes uploaded this calendar month (persisted across restarts) — for `monthly_up`.
pub(crate) fn month_traffic(delta: u64) -> u64 {
    let p = home().join("traffic.json");
    let month = fmt_time(now_us())[..7].to_string();
    let mut v: serde_json::Value = read_json(&p).ok().flatten().unwrap_or_default();
    if v["month"].as_str() != Some(month.as_str()) {
        v = serde_json::json!({"month": month, "up": 0});
    }
    let up = v["up"].as_u64().unwrap_or(0) + delta;
    v["up"] = up.into();
    let _ = write_json(&p, &v);
    up
}

pub(crate) fn apply_limits(net: &Net, s: &librqbit::Session, last_up: &mut u64) {
    let total: u64 = s.with_torrents(|it| it.map(|(_, h)| h.stats().uploaded_bytes).sum());
    let up = month_traffic(total.saturating_sub(*last_up));
    *last_up = total;
    let Ok(c) = SeedConfig::load() else { return };
    let capped = !c.monthly_up.is_empty() && parse_size(&c.monthly_up).is_ok_and(|cap| up >= cap);
    let minute = ((now_us() / 60_000_000) % 1440) as u32;
    let kbps = upload_limit(&c.schedule, net.cfg.up_kbps, minute, capped);
    s.ratelimits.set_upload_bps(kbps.and_then(|k| std::num::NonZeroU32::new(k.saturating_mul(1024))));
}
