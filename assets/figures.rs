//! Figures as T3 Code writes them, for the desktop and the phone.

/// T3's token figures: 950, 1.23K, 12.3K, 123K, 1.20M.
pub fn tokens(n: u64) -> String {
    if n < 1000 {
        return n.to_string();
    }
    let mut scaled = f64::from(u32::try_from(n / 1000).unwrap_or(u32::MAX))
        + f64::from(u32::try_from(n % 1000).unwrap_or(0)) / 1000.;
    let mut unit: usize = 0;
    for _ in 0..3 {
        if trim(scaled).parse::<f64>().unwrap_or(scaled) < 1000. {
            break;
        }
        scaled /= 1000.;
        unit = unit.saturating_add(1);
    }
    let suffix = ["K", "M", "B", "T"].get(unit).copied().unwrap_or("T");
    format!("{}{suffix}", trim(scaled))
}

fn trim(value: f64) -> String {
    let digits = if value >= 100. {
        0
    } else if value >= 10. {
        1
    } else {
        2
    };
    let fixed = format!("{value:.digits$}");
    match fixed.split_once('.') {
        Some((whole, part)) if part.bytes().all(|b| b == b'0') => whole.to_owned(),
        _ => fixed,
    }
}

/// "$1,234.56", as T3 formats dollars.
pub fn usd(value: f64) -> String {
    let cents = format!("{:.2}", value.max(0.));
    let (whole, part) = cents.split_once('.').unwrap_or((&cents, "00"));
    let mut grouped = String::new();
    for (i, digit) in whole.chars().enumerate() {
        let left = whole.len().saturating_sub(i);
        if i > 0 && left % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(digit);
    }
    format!("${grouped}.{part}")
}

/// T3's share: one decimal, never 0% for something or 100% for less than all.
pub fn percent(share: f64) -> String {
    let p = share * 100.;
    if p > 0. && p < 0.1 {
        "<0.1%".into()
    } else if p < 100. && p > 99.9 {
        ">99.9%".into()
    } else {
        format!("{p:.1}%")
    }
}

/// "Dec 13" for a day, "14:00" for an hour.
pub fn period_label(period: &str) -> String {
    if let Some((_, hour)) = period.split_once(' ') {
        return hour.to_owned();
    }
    let month = period
        .get(5..7)
        .and_then(|m| m.parse::<usize>().ok())
        .and_then(|m| m.checked_sub(1));
    let names = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day = period.get(8..10).and_then(|d| d.parse::<u8>().ok());
    match (month.and_then(|m| names.get(m)), day) {
        (Some(name), Some(day)) => format!("{name} {day}"),
        _ => period.to_owned(),
    }
}
