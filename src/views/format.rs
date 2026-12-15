use std::time::{SystemTime, UNIX_EPOCH};
use tethr::transfer::Conflict;

pub fn bytes(n: u64) -> String {
    let mut f = n as f64;
    let mut i = 0;
    let units = ["B", "KB", "MB", "GB", "TB", "PB", "EB"];
    while i < 6 && (f >= 1000. || (i > 0 && (f * 10.).round() >= 10_000.)) {
        f /= 1000.;
        i += 1;
    }
    if i == 0 {
        format!("{n} B")
    } else {
        format!("{:.1} {}", f, units[i])
    }
}

pub fn duration(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0. {
        return "0s".into();
    }
    if secs < 1. {
        return "<1s".into();
    }
    let n = secs.min(u64::MAX as f64) as u64;
    if n >= 3600 {
        format!("{}h {}m", n / 3600, n % 3600 / 60)
    } else if n >= 60 {
        format!("{}m {}s", n / 60, n % 60)
    } else {
        format!("{n}s")
    }
}

pub fn speed(rate: f64, bits: bool) -> String {
    let rate = if rate.is_finite() && rate > 0. {
        rate
    } else {
        0.
    };
    if bits {
        format!("{:.3} Gbps", rate * 8. / 1e9)
    } else {
        format!("{:.1} MB/s", rate / 1e6)
    }
}

pub fn ago(secs: u64) -> String {
    if secs == 0 {
        return String::new();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or_default();
    if secs >= now {
        return "Just now".into();
    }
    let diff = now - secs;
    if diff < 120 {
        "Just now".into()
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else if diff < 172_800 {
        "Yesterday".into()
    } else if diff < 2_592_000 {
        format!("{}d ago", diff / 86_400)
    } else {
        format!("{}mo ago", diff / 2_592_000)
    }
}

pub fn policy(c: Conflict) -> &'static str {
    match c {
        Conflict::KeepBoth => "Keep both",
        Conflict::Replace => "Replace",
        Conflict::Skip => "Skip",
    }
}
