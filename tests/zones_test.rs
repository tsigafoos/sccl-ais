#[path = "../src/provider.rt"]
mod provider;
#[path = "../src/setup.rt"]
mod setup;
#[path = "../src/zones.rt"]
mod zones;

fn unix(y: i64, m: i64, d: i64, h: i64) -> i64 { zones::days_from_civil(y, m, d) * 86400 + h * 3600 }

#[test]
fn pacific_winter_and_summer() {
    assert_eq!(zones::offset_minutes("pacific", unix(2026, 12, 20, 15)), -480);
    assert_eq!(zones::offset_minutes("pacific", unix(2026, 7, 1, 12)), -420);
}
#[test]
fn us_switch_days_2026() {
    // DST starts 2026-03-08 at 10:00 UTC (2:00 PST), ends 2026-11-01 at 09:00 UTC (2:00 PDT).
    assert_eq!(zones::offset_minutes("pacific", unix(2026, 3, 8, 9)), -480);
    assert_eq!(zones::offset_minutes("pacific", unix(2026, 3, 8, 10)), -420);
    assert_eq!(zones::offset_minutes("pacific", unix(2026, 11, 1, 8)), -420);
    assert_eq!(zones::offset_minutes("pacific", unix(2026, 11, 1, 9)), -480);
}
#[test]
fn eu_switch_days_2026() {
    // 2026: last Sunday of March is the 29th, of October the 25th.
    assert_eq!(zones::offset_minutes("paris", unix(2026, 3, 29, 0)), 60);
    assert_eq!(zones::offset_minutes("paris", unix(2026, 3, 29, 1)), 120);
    assert_eq!(zones::offset_minutes("london", unix(2026, 10, 25, 0)), 60);
    assert_eq!(zones::offset_minutes("london", unix(2026, 10, 25, 1)), 0);
}
#[test]
fn southern_hemisphere() {
    assert_eq!(zones::offset_minutes("sydney", unix(2026, 1, 15, 0)), 660);
    assert_eq!(zones::offset_minutes("sydney", unix(2026, 6, 15, 0)), 600);
    assert_eq!(zones::offset_minutes("auckland", unix(2026, 12, 20, 0)), 780);
    assert_eq!(zones::offset_minutes("auckland", unix(2026, 6, 20, 0)), 720);
}
#[test]
fn fixed_zones() {
    assert_eq!(zones::offset_minutes("india", unix(2026, 7, 1, 0)), 330);
    assert_eq!(zones::offset_minutes("arizona", unix(2026, 7, 1, 0)), -420);
    assert_eq!(zones::offset_minutes("nowhere", 0), 0);
}
#[test]
fn choices_end_with_other() {
    let c = zones::choices();
    assert_eq!(c.last().unwrap().0, "other");
    assert_eq!(c.len(), zones::ZONES.len() + 1);
}
#[test]
fn ymd_dates() {
    assert_eq!(zones::ymd(0), "19700101");
    assert_eq!(zones::iso_date(0), "1970-01-01");
    assert_eq!(zones::iso_date(unix(2026, 12, 24, 2)), "2026-12-24");
    assert_eq!(zones::ymd(unix(2026, 12, 20, 15)), "20261220");
    assert_eq!(zones::ymd(unix(2028, 2, 29, 23)), "20280229");
}
