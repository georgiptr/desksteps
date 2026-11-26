//! Reads retained detail into gap bounds; the rules live in `statistics::coverage`.
use super::*;
use crate::statistics::coverage::{Gap, Reading, gap};
use crate::statistics::sessions::stamp;

/// A gap bound at the later reading's time.
pub(super) type TimedGap = (DateTime<Utc>, Option<Gap>);
const STATUS: &str = "00002ada-0000-1000-8000-00805f9b34fb";
struct Row {
    utc: String,
    connection: String,
    /// `None` for a Pause/Stop status notification.
    quality: Option<String>,
    day: Option<String>,
    excluded: bool,
    timed: bool,
    steps: Option<u32>,
    elapsed: Option<u32>,
    speed: Option<f64>,
}

impl Store {
    /// Gaps between consecutive readings of `day`, each at its later reading.
    /// The first reading of a day is compared with the device's previous one.
    pub(super) fn day_gaps(&self, day: &str) -> Result<Vec<TimedGap>, String> {
        let sql = |e: rusqlite::Error| e.to_string();
        let devices: Vec<(String, i64, i64)> = self
            .conn
            .prepare("SELECT e.device,MIN(e.id),MAX(e.id) FROM samples s JOIN events e ON e.id=s.event_id WHERE s.local_day=?1 GROUP BY e.device")
            .map_err(sql)?
            .query_map([day], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .map_err(sql)?
            .collect::<rusqlite::Result<_>>()
            .map_err(sql)?;
        let mut gaps = Vec::new();
        for (device, first, last) in devices {
            let from: i64 = self
                .conn
                .query_row(
                    "SELECT COALESCE(MAX(e.id),?2) FROM samples s JOIN events e ON e.id=s.event_id
                    LEFT JOIN ui_processed p ON p.event_id=s.event_id
                    WHERE e.device=?1 AND e.id<?2 AND s.quality<>'out_of_order' AND COALESCE(p.excluded,0)=0",
                    params![device, first],
                    |r| r.get(0),
                )
                .map_err(sql)?;
            let mut statement = self
                .conn
                .prepare(
                    "SELECT e.utc,e.connection_id,s.quality,s.local_day,COALESCE(p.excluded,0),
                    i.event_id IS NULL OR i.active_ms>0,json_extract(s.decoded,'$.steps'),
                    json_extract(s.decoded,'$.elapsed_s'),json_extract(s.decoded,'$.speed_kmh')
                    FROM events e LEFT JOIN samples s ON s.event_id=e.id
                    LEFT JOIN ui_processed p ON p.event_id=e.id LEFT JOIN ui_intervals i ON i.event_id=e.id
                    WHERE e.device=?1 AND e.id BETWEEN ?2 AND ?3 AND (s.event_id IS NOT NULL
                        OR e.kind='notification' AND e.uuid=?4 AND e.raw IN (x'0202',x'0201'))
                    ORDER BY e.id",
                )
                .map_err(sql)?;
            let rows = statement
                .query_map(params![device, from, last, STATUS], |r| {
                    Ok(Row {
                        utc: r.get(0)?,
                        connection: r.get(1)?,
                        quality: r.get(2)?,
                        day: r.get(3)?,
                        excluded: r.get(4)?,
                        timed: r.get(5)?,
                        steps: r.get(6)?,
                        elapsed: r.get(7)?,
                        speed: r.get(8)?,
                    })
                })
                .map_err(sql)?
                .collect::<rusqlite::Result<Vec<Row>>>()
                .map_err(sql)?;
            let mut prev: Option<Reading> = None;
            for row in rows {
                let Some(quality) = row.quality else {
                    // A Pause or Stop status confirms the belt stopped after the last reading.
                    if let Some(p) = &mut prev {
                        p.stopped = true;
                    }
                    continue;
                };
                let today = row.day.as_deref() == Some(day);
                let utc = stamp(&row.utc).map_err(|e| e.to_string())?;
                if row.excluded {
                    continue;
                }
                if quality == "out_of_order" {
                    if today {
                        gaps.push((utc, None));
                    }
                    continue;
                }
                let cur = Reading {
                    utc,
                    connection: row.connection,
                    ordered: matches!(quality.as_str(), "observed" | "unchanged"),
                    timed: row.timed,
                    steps: row.steps,
                    elapsed: row.elapsed,
                    stopped: row.speed == Some(0.0),
                };
                if today {
                    match &prev {
                        Some(p) => {
                            if let Some(g) = gap(p, &cur) {
                                gaps.push((utc, g));
                            }
                        }
                        // Nothing earlier is known; only an empty counter is bounded.
                        None if cur.steps != Some(0) => gaps.push((utc, None)),
                        None => {}
                    }
                }
                prev = Some(cur);
            }
        }
        Ok(gaps)
    }
}
