//! Sizes in words for the tray and the bell, which the backend writes itself (the views format
//! their own in the person's locale): the SDK's convention, binary steps and three digits, in
//! English, `1.88 GB`.

/// `n` bytes in words: `512 B`, `262 MB`, `1.88 GB`, `12.3 GB`.
pub fn bytes_text(n: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut value = n as f64;
    let mut unit = 0;
    while value >= 1000.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        return format!("{n} B");
    }
    let digits = if value >= 100.0 {
        0
    } else if value >= 10.0 {
        1
    } else {
        2
    };
    format!("{value:.digits$} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::bytes_text;

    #[test]
    fn sizes_read_as_the_views_write_them() {
        assert_eq!(bytes_text(512), "512 B");
        assert_eq!(bytes_text(274_302_450), "262 MB");
        assert_eq!(bytes_text(2_019_393_189), "1.88 GB");
        assert_eq!(bytes_text(13_200_000_000), "12.3 GB");
    }
}
