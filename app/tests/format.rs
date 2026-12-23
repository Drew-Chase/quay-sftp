use super::*;

#[test]
fn sizes_are_short() {
    assert_eq!(size(892), "892 B");
    assert_eq!(size(1024), "1 KB");
    assert_eq!(size(4_915), "4.8 KB");
    assert_eq!(size(1_048_575), "1 MB");
    assert_eq!(size(5 * 1024 * 1024 * 1024), "5 GB");
}

#[test]
fn dates_name_the_year_only_when_it_differs() {
    let time: Timestamp = "2026-05-17T13:02:00Z".parse().unwrap();
    assert_eq!(date_in(time, TimeZone::UTC, 2026), "May 17 13:02");
    assert_eq!(date_in(time, TimeZone::UTC, 2027), "May 17 2026");
}

#[test]
fn counts_use_the_plural() {
    assert_eq!(count(1, "item"), "1 item");
    assert_eq!(count(0, "item"), "0 items");
}
