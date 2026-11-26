use super::*;
use crate::statistics::{Dashboard, Request};

const STATUS: &str = "00002ada-0000-1000-8000-00805f9b34fb";
fn at(second: i64) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339("2026-10-23T09:00:00Z")
        .unwrap()
        .with_timezone(&Utc)
        + chrono::Duration::seconds(second)
}
fn fresh() -> Store {
    Store::initialize(Connection::open_in_memory().unwrap(), chrono_tz::UTC).unwrap()
}
fn event(s: &mut Store, second: i64, connection: &str, kind: &str, uuid: &str, raw: &[u8]) {
    s.record(
        Event {
            key: &format!("{connection}:{second}:{kind}:{raw:?}"),
            device: "pad",
            connection,
            utc: at(second),
            monotonic_ns: Some(second * 1_000_000_000),
            kind,
            uuid,
            raw,
            detail: "synthetic",
        },
        None,
    )
    .unwrap();
}
fn reading(s: &mut Store, second: i64, connection: &str, steps: u32, elapsed: u32, speed: f64) {
    s.record(
        Event {
            key: &format!("{connection}:{second}"),
            device: "pad",
            connection,
            utc: at(second),
            monotonic_ns: Some(second * 1_000_000_000),
            kind: "notification",
            uuid: crate::protocol::TREADMILL,
            raw: &[0x80, 0],
            detail: "synthetic",
        },
        Some(&Sample {
            steps: Some(steps),
            elapsed_s: Some(elapsed),
            distance_m: Some(steps / 2),
            speed_kmh: Some(speed),
            ..Default::default()
        }),
    )
    .unwrap();
}
/// One reading per second from `from`, counters continuing from `steps`/`elapsed`.
fn walk(s: &mut Store, from: i64, seconds: i64, connection: &str, steps: u32, elapsed: u32) {
    for i in 0..=seconds {
        let n = i as u32;
        reading(s, from + i, connection, steps + 2 * n, elapsed + n, 3.0);
    }
}
/// A walk, then Pause: the pad reports zero speed with its final counters.
fn walk_and_pause(s: &mut Store) {
    walk(s, 0, 60, "a", 0, 0);
    event(s, 61, "a", "notification", STATUS, &[2, 2]);
    reading(s, 62, "a", 120, 61, 0.0);
}
/// After a lost link the pad starts a new workout whose first reading shows
/// `steps` and `elapsed`, then the walk continues.
fn reconnect(s: &mut Store, second: i64, steps: u32, elapsed: u32) {
    event(s, second, "a", "disconnected", "", &[]);
    event(s, second + 100, "b", "connected", "", &[]);
    reading(s, second + 101, "b", steps, elapsed, 1.0);
    event(s, second + 101, "b", "notification", STATUS, &[4]);
    walk(s, second + 102, 60, "b", steps + 2, elapsed + 1);
}
fn read(s: &Store) -> Dashboard {
    s.dashboard(
        &Request {
            day: "2026-10-23".into(),
            range: 1,
        },
        at(2000),
    )
    .unwrap()
}

#[test]
fn switched_off_pad_after_a_pause_is_a_tiny_gap_and_reads_as_full() {
    let mut s = fresh();
    walk_and_pause(&mut s);
    reconnect(&mut s, 100, 0, 1);
    let d = read(&s);
    assert_eq!(d.sessions.len(), 1);
    let session = &d.sessions[0];
    // The raw flag stays; only its presentation changes.
    assert!(session.gap && session.minor_gap && !session.recording_gap());
    assert!(d.day.partial_sessions > 0 && d.day.minor_gaps && !d.day.partial());
    assert_eq!(d.day.quality(), "Observed intervals only");
}

#[test]
fn a_switched_off_pad_may_show_up_to_100_new_steps() {
    let mut s = fresh();
    walk_and_pause(&mut s);
    reconnect(&mut s, 100, 100, 70);
    assert!(!read(&s).day.partial());

    let mut s = fresh();
    walk_and_pause(&mut s);
    reconnect(&mut s, 100, 101, 70);
    let d = read(&s);
    assert!(d.sessions.iter().any(|x| x.recording_gap()));
    assert!(!d.day.minor_gaps && d.day.partial());

    // A reset without a confirmed stop cannot bound what the old workout hid.
    let mut s = fresh();
    walk(&mut s, 0, 60, "a", 0, 0);
    reconnect(&mut s, 70, 0, 1);
    let d = read(&s);
    assert!(d.sessions.iter().any(|x| x.recording_gap()));
    assert!(d.day.partial());
}

#[test]
fn a_continued_workout_may_hide_up_to_100_steps_however_long_the_gap() {
    for (hidden, partial) in [(100, false), (101, true)] {
        let mut s = fresh();
        walk(&mut s, 0, 60, "a", 0, 0);
        event(&mut s, 70, "a", "disconnected", "", &[]);
        // Twenty minutes later the same workout continues.
        walk(&mut s, 1300, 60, "b", 120 + hidden, 1000);
        assert_eq!(read(&s).day.partial(), partial, "hidden={hidden}");
    }

    // Several gaps of 100 steps each: there is no daily limit.
    let mut s = fresh();
    let (mut t, mut steps) = (0, 0);
    for connection in ["a", "b", "c", "d"] {
        walk(&mut s, t, 100, connection, steps, t as u32);
        steps += 200 + 100;
        event(&mut s, t + 101, connection, "disconnected", "", &[]);
        t += 400;
    }
    let d = read(&s);
    assert!(d.day.partial_sessions > 0 && d.day.minor_gaps && !d.day.partial());
}

#[test]
fn a_reading_without_steps_cannot_bound_a_gap() {
    let mut s = fresh();
    walk(&mut s, 0, 30, "a", 0, 0);
    event(&mut s, 40, "a", "disconnected", "", &[]);
    s.record(
        Event {
            key: "b:stepless",
            device: "pad",
            connection: "b",
            utc: at(50),
            monotonic_ns: Some(50_000_000_000),
            kind: "notification",
            uuid: crate::protocol::TREADMILL,
            raw: &[0x80, 0],
            detail: "synthetic",
        },
        Some(&Sample {
            elapsed_s: Some(40),
            speed_kmh: Some(3.0),
            ..Default::default()
        }),
    )
    .unwrap();
    walk(&mut s, 51, 30, "b", 66, 41);
    assert!(read(&s).day.partial());
}

#[test]
fn compaction_keeps_the_tiny_gap_result_and_old_summaries_upgrade() {
    let mut s = fresh();
    walk_and_pause(&mut s);
    reconnect(&mut s, 100, 0, 1);
    let before = read(&s);
    s.compact(at(3 * 86_400)).unwrap();
    let after = read(&s);
    assert_eq!(before.day, after.day);
    assert!(after.day.minor_gaps && after.sessions[0].minor_gap);
    assert_eq!(before.sessions[0].minor_gap, after.sessions[0].minor_gap);

    // A summary table from before this column starts without it.
    let conn = Connection::open_in_memory().unwrap();
    conn.execute_batch(
        "CREATE TABLE day_summaries(day TEXT PRIMARY KEY) WITHOUT ROWID;
        CREATE TABLE session_summaries(day TEXT NOT NULL, session INTEGER NOT NULL,
            PRIMARY KEY(day,session)) WITHOUT ROWID;
        INSERT INTO day_summaries VALUES('2026-10-01');",
    )
    .unwrap();
    crate::storage::compaction::upgrade(&conn).unwrap();
    crate::storage::compaction::upgrade(&conn).unwrap();
    let minor: bool = conn
        .query_row("SELECT minor_gaps FROM day_summaries", [], |r| r.get(0))
        .unwrap();
    assert!(!minor);
}
