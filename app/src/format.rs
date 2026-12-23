use jiff::Timestamp;
use jiff::tz::TimeZone;

const UNITS: [&str; 5] = ["KB", "MB", "GB", "TB", "PB"];

pub fn size(bytes: u64) -> String {
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut amount = bytes as f64 / 1024.;
    let mut unit = 0;
    while amount >= 1023.95 && unit + 1 < UNITS.len() {
        amount /= 1024.;
        unit += 1;
    }
    let text = format!("{amount:.1}");
    format!("{} {}", text.trim_end_matches(".0"), UNITS[unit])
}

/// `May 17 13:02`, or `May 17 2024` for another year.
pub fn date(time: Timestamp) -> String {
    let zone = TimeZone::system();
    let year = Timestamp::now().to_zoned_datetime(zone.clone()).year();
    date_in(time, zone, year)
}

fn date_in(time: Timestamp, zone: TimeZone, this_year: i16) -> String {
    let time = time.to_zoned_datetime(zone);
    let pattern = if time.year() == this_year {
        "%b %d %H:%M"
    } else {
        "%b %d %Y"
    };
    time.strftime(pattern).to_string()
}

pub fn clock(time: Timestamp) -> String {
    time.to_zoned_datetime(TimeZone::system())
        .strftime("%H:%M:%S")
        .to_string()
}

pub fn count(number: usize, singular: &str) -> String {
    match number {
        1 => format!("1 {singular}"),
        _ => format!("{number} {singular}s"),
    }
}

#[cfg(test)]
#[path = "../tests/format.rs"]
mod tests;
