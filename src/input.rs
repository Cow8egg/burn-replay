//! One schema, with strictly increasing UTC bucket ends within each service.
use crate::engine::Counts;
use std::collections::BTreeMap;
use time::{OffsetDateTime, PrimitiveDateTime, macros::format_description};

pub(crate) type Streams = BTreeMap<String, Vec<(i64, Counts)>>;

const UTC_MINUTE: &[time::format_description::BorrowedFormatItem<'static>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]Z");

pub(crate) fn stamp(minute: i64) -> String {
    OffsetDateTime::from_unix_timestamp(minute * 60)
        .unwrap()
        .format(UTC_MINUTE)
        .unwrap()
}

pub(crate) fn minute(value: &str) -> Option<i64> {
    if value.len() != 17 {
        return None;
    }
    let time = PrimitiveDateTime::parse(value, UTC_MINUTE)
        .ok()?
        .assume_utc()
        .unix_timestamp()
        / 60;
    (stamp(time) == value).then_some(time)
}

/// Parse bounded CSV bytes without including source values in diagnostics.
pub(crate) fn parse(data: &[u8]) -> Result<Streams, String> {
    let mut reader = csv::ReaderBuilder::new().quoting(false).from_reader(data);
    if !reader
        .headers()
        .map_err(|_| "invalid CSV header")?
        .iter()
        .eq(["version", "service", "utc_minute", "total", "failed"])
    {
        return Err("expected version,service,utc_minute,total,failed".into());
    }
    let mut services = Streams::new();
    for (i, row) in reader.records().enumerate() {
        if i >= 200_000 {
            return Err("limit is 200000 records".into());
        }
        let error = |msg: &str| format!("data record {}: {msg}", i + 1);
        let row = row.map_err(|_| error("expected five unquoted UTF-8 fields"))?;
        let name = &row[1];
        if &row[0] != "1"
            || name.trim().is_empty()
            || name.len() > 96
            || name.chars().any(char::is_control)
        {
            return Err(error(
                "expected version 1 and a service name of 1..96 printable bytes",
            ));
        }
        let time =
            minute(&row[2]).ok_or_else(|| error("use a real UTC minute YYYY-MM-DDTHH:MMZ"))?;
        let count = |s: &str| {
            s.parse::<u64>()
                .ok()
                .filter(|_| s.bytes().all(|b| b.is_ascii_digit()))
                .ok_or_else(|| error("expected unsigned 64-bit counts"))
        };
        let total = count(&row[3])?;
        let errors = count(&row[4])?;
        if errors > total {
            return Err(error("failed exceeds total"));
        }
        if services.len() == 64 && !services.contains_key(name) {
            return Err("limit is 64 services".into());
        }
        let stream = services.entry(name.to_owned()).or_default();
        if stream.last().is_some_and(|(last, _)| time <= *last) {
            return Err(error("duplicate or out-of-order minute for this service"));
        }
        stream.push((time, Counts { total, errors }));
    }
    if services.is_empty() {
        return Err("no data records".into());
    }
    Ok(services)
}

#[test]
fn utc_minute_round_trips_at_calendar_boundaries() {
    for value in [
        "0000-01-01T00:00Z",
        "1969-12-31T23:59Z",
        "2000-02-29T12:04Z",
        "9999-12-31T23:59Z",
    ] {
        assert_eq!(stamp(minute(value).unwrap()), value);
    }
    assert_eq!(minute("1900-02-29T00:00Z"), None);
    assert_eq!(minute("2026-03-29T24:00Z"), None);
}
