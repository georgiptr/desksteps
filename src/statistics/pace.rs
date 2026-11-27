//! Live finish-time estimates for today's targets, with hysteresis.
//!
//! The pad reports workout distance in 10 m steps while its step counter moves
//! every second, so the steps-per-metre ratio is read only when distance changes,
//! where both counters are in phase. Until the workout has covered some distance,
//! the ratio is blended with the stride of the previous workout.
use super::{Day, met};
use chrono::{DateTime, Duration, DurationRound, Utc};

/// Equal speed readings required before the belt counts as settled.
pub const SETTLED_READINGS: u32 = 5;
/// Workout distance at which the live ratio and the previous stride weigh equally.
pub const BLEND_METRES: f64 = 300.0;
/// A smaller change of the rounded finish is ignored.
pub const MIN_CHANGE_S: i64 = 60;
/// How long a change of at least `MIN_CHANGE_S` must persist before it is shown.
pub const PERSIST_S: i64 = 30;
/// A change at least this large is shown at once.
pub const JUMP_S: i64 = 180;
/// Workout distance from which a final ratio becomes the next starting stride.
pub const PRIOR_METRES: u32 = 200;

/// One decoded pad reading.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub speed: Option<f64>,
    pub steps: Option<u32>,
    pub distance: Option<u32>,
    pub kcal_per_hour: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Shown {
    finish: DateTime<Utc>,
    pending: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pace {
    /// Steps per metre of the previous workout, if known.
    prior: Option<f64>,
    speed: Option<f64>,
    held: u32,
    /// Latest workout counters, to notice a reset.
    counters: Option<(u32, u32)>,
    /// Steps and metres at the latest distance change of this workout.
    tick: Option<(u32, u32)>,
    kcal_per_hour: Option<u32>,
    shown: [Option<Shown>; 3],
}

impl Pace {
    pub fn new(prior: Option<f64>) -> Self {
        Self {
            prior: prior.filter(|p| p.is_finite() && *p > 0.0),
            ..Default::default()
        }
    }
    /// Forgets the belt speed and shown estimates but keeps the workout ratio,
    /// which the pad's counters retain across a pause or reconnect.
    pub fn pause(&mut self) {
        self.speed = None;
        self.held = 0;
        self.shown = [None; 3];
    }
    /// Forgets everything except the starting stride, e.g. for another pad.
    pub fn reset(&mut self) {
        *self = Self::new(self.prior);
    }
    pub fn observe(&mut self, r: Reading) {
        let Some(speed) = r.speed.filter(|s| s.is_finite() && *s > 0.0) else {
            self.pause();
            return;
        };
        if self.speed == Some(speed) {
            self.held = self.held.saturating_add(1);
        } else {
            self.speed = Some(speed);
            self.held = 1;
        }
        self.kcal_per_hour = r.kcal_per_hour;
        let (Some(steps), Some(metres)) = (r.steps, r.distance) else {
            return;
        };
        if let Some((s, m)) = self.counters {
            if steps < s || metres < m {
                // Stop or power-off cleared the workout: its ratio seeds the next one.
                if let Some(ratio) = self.ratio().filter(|_| m >= PRIOR_METRES) {
                    self.prior = Some(ratio);
                }
                self.tick = None;
            } else if metres != m && metres > 0 {
                self.tick = Some((steps, metres));
            }
        }
        self.counters = Some((steps, metres));
    }
    fn ratio(&self) -> Option<f64> {
        self.tick.map(|(s, m)| f64::from(s) / f64::from(m))
    }
    /// Steps per metre: the previous stride blended into this workout's ratio.
    pub fn stride(&self) -> Option<f64> {
        match (self.prior, self.tick) {
            (Some(prior), Some((s, m))) => {
                let w = f64::from(m) / (f64::from(m) + BLEND_METRES);
                Some((1.0 - w) * prior + w * f64::from(s) / f64::from(m))
            }
            (Some(prior), None) => Some(prior),
            (None, _) => self.ratio(),
        }
    }
    /// The settled belt speed in km/h.
    pub fn settled(&self) -> Option<f64> {
        self.speed.filter(|_| self.held >= SETTLED_READINGS)
    }
    /// Steps, walking minutes and displayed kcal per walking minute.
    fn rates(&self, day: &Day) -> [Option<f64>; 3] {
        let Some(speed) = self.settled() else {
            return [None; 3];
        };
        let kcal = match day.preferences.weight {
            Some(w) => met(speed).map(|met| (met - 1.0) * 3.5 / 200.0 * w),
            None => self.kcal_per_hour.map(|k| f64::from(k) / 60.0),
        };
        [
            self.stride().map(|s| speed * 1000.0 / 60.0 * s),
            Some(1.0),
            kcal,
        ]
    }
    /// Shown finish times for the steps, walking-time and kcal targets of `day`
    /// (today's figures) at `now`; `None` where no estimate applies.
    pub fn finishes(&mut self, day: &Day, now: DateTime<Utc>) -> [Option<DateTime<Utc>>; 3] {
        let p = &day.preferences;
        let lefts = [
            p.steps.map(|g| g as f64 - day.steps as f64),
            p.minutes.map(|g| g - day.active_ms as f64 / 60000.0),
            p.calories.zip(day.displayed_kcal()).map(|(g, v)| g - v),
        ];
        // Any speed change unsettles the belt, which clears the shown finish
        // so the next settled speed is shown at once.
        let rates = self.rates(day);
        let mut out = [None; 3];
        for (i, (left, rate)) in lefts.into_iter().zip(rates).enumerate() {
            let candidate = left.zip(rate).and_then(|(l, r)| finish(l, r, now));
            self.shown[i] = candidate.map(|c| hold(self.shown[i], c, now));
            out[i] = self.shown[i].map(|s| s.finish);
        }
        out
    }
}

/// `now` plus `left / rate` minutes, rounded to the nearest minute.
fn finish(left: f64, rate: f64, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if !(left > 0.0 && rate.is_finite() && rate > 0.0) {
        return None;
    }
    let seconds = left / rate * 60.0;
    if seconds > 86_400.0 {
        return None;
    }
    (now + Duration::milliseconds((seconds * 1000.0) as i64))
        .duration_round(Duration::minutes(1))
        .ok()
}

fn hold(shown: Option<Shown>, candidate: DateTime<Utc>, now: DateTime<Utc>) -> Shown {
    let fresh = Shown {
        finish: candidate,
        pending: None,
    };
    let Some(mut s) = shown else {
        return fresh;
    };
    let change = (candidate - s.finish).num_seconds().abs();
    if change >= JUMP_S {
        return fresh;
    }
    if change < MIN_CHANGE_S {
        s.pending = None;
        return s;
    }
    let since = *s.pending.get_or_insert(now);
    if (now - since).num_seconds() >= PERSIST_S {
        return fresh;
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::statistics::Preferences;

    fn day(steps: i64, p: Preferences) -> Day {
        Day {
            date: "2026-10-23".into(),
            steps,
            preferences: p,
            ..Default::default()
        }
    }
    fn steps_goal(goal: i64) -> Preferences {
        Preferences {
            steps: Some(goal),
            ..Default::default()
        }
    }
    fn at(seconds: i64) -> DateTime<Utc> {
        "2026-10-23T14:00:00Z".parse::<DateTime<Utc>>().unwrap() + Duration::seconds(seconds)
    }
    fn reading(speed: f64, steps: u32, distance: u32) -> Reading {
        Reading {
            speed: Some(speed),
            steps: Some(steps),
            distance: Some(distance),
            kcal_per_hour: None,
        }
    }
    fn hm(t: Option<DateTime<Utc>>) -> String {
        t.map(|t| t.format("%H:%M").to_string()).unwrap_or_default()
    }

    #[test]
    fn the_belt_must_hold_one_speed_for_five_readings() {
        let mut p = Pace::new(Some(1.6));
        let d = day(0, steps_goal(4_800));
        for s in [1.0, 1.0, 3.0, 3.0, 3.0, 3.0] {
            p.observe(reading(s, 0, 0));
            assert_eq!(p.finishes(&d, at(0)), [None; 3]);
        }
        p.observe(reading(3.0, 0, 0));
        // 3 km/h is 50 m/min; 1.6 steps per metre is 80 steps/min: 60 min.
        assert_eq!(hm(p.finishes(&d, at(0))[0]), "15:00");
        assert_eq!(p.settled(), Some(3.0));
    }

    #[test]
    fn without_a_previous_stride_steps_wait_for_the_first_distance_change() {
        let mut p = Pace::new(None);
        for _ in 0..5 {
            p.observe(reading(3.0, 5, 0));
        }
        assert_eq!(p.stride(), None);
        // A reading that starts with nonzero distance is not in phase.
        let mut q = Pace::new(None);
        q.observe(reading(3.0, 100, 60));
        assert_eq!(q.stride(), None);
        p.observe(reading(3.0, 16, 10));
        assert_eq!(p.stride(), Some(1.6));
    }

    #[test]
    fn the_ratio_is_read_only_when_distance_changes_and_blends_with_the_prior() {
        let mut p = Pace::new(Some(1.5));
        p.observe(reading(3.0, 0, 0));
        p.observe(reading(3.0, 480, 300));
        // Equal weights at 300 m: (1.5 + 1.6) / 2.
        assert!((p.stride().unwrap() - 1.55).abs() < 1e-9);
        // Steps rise while the reported distance holds: the stride is unchanged.
        p.observe(reading(3.0, 500, 300));
        assert!((p.stride().unwrap() - 1.55).abs() < 1e-9);
    }

    #[test]
    fn ten_metre_distance_steps_do_not_move_the_shown_finish() {
        let d = day(5_000, steps_goal(10_000));
        let mut p = Pace::new(Some(1.6));
        let mut shown = Vec::new();
        // 80 steps/min at 50 m/min, distance floored to 10 m, one reading a second.
        for t in 0..1800 {
            let metres = t * 50 / 60;
            let steps = (t * 80 / 60) as u32;
            p.observe(reading(3.0, steps, (metres / 10 * 10) as u32));
            let left_day = day(5_000 + i64::from(steps), steps_goal(10_000));
            let f = p.finishes(&left_day, at(t));
            if f[0].is_some() && shown.last() != Some(&f[0]) {
                shown.push(f[0]);
            }
        }
        assert_eq!(hm(shown[0]), "15:03");
        assert_eq!(shown.len(), 1, "{shown:?}");
        assert!(p.finishes(&d, at(1800))[0].is_some());
    }

    #[test]
    fn hysteresis_ignores_small_changes_and_delays_medium_ones() {
        let mut p = Pace::new(Some(1.6));
        for _ in 0..5 {
            p.observe(reading(3.0, 0, 0));
        }
        // At 80 steps/min the walker keeps a 15:00 finish; `ahead` steps move it
        // 0.75 s sooner each.
        let mut shown = |t: i64, ahead: i64| {
            let d = day(t * 4 / 3 + ahead, steps_goal(4_800));
            hm(p.finishes(&d, at(t))[0])
        };
        assert_eq!(shown(0, 0), "15:00");
        // 15 s sooner rounds to the same minute.
        assert_eq!(shown(1, 20), "15:00");
        // 75 s sooner (14:58:45) is shown once it has lasted 30 s.
        assert_eq!(shown(3, 100), "15:00");
        assert_eq!(shown(30, 100), "15:00");
        // Falling back below the threshold cancels the pending change.
        assert_eq!(shown(32, 20), "15:00");
        assert_eq!(shown(33, 100), "15:00");
        assert_eq!(shown(63, 100), "14:59");
        // A change of three minutes or more (to 14:56) is shown at once.
        assert_eq!(shown(66, 320), "14:56");
    }

    #[test]
    fn a_new_settled_speed_replaces_the_shown_finish_at_once() {
        let mut p = Pace::new(Some(1.6));
        let d = day(0, steps_goal(4_800));
        for _ in 0..5 {
            p.observe(reading(3.0, 0, 0));
        }
        assert_eq!(hm(p.finishes(&d, at(0))[0]), "15:00");
        p.observe(reading(3.1, 0, 0));
        assert_eq!(p.finishes(&d, at(1))[0], None);
        for _ in 0..4 {
            p.observe(reading(3.1, 0, 0));
        }
        // 4,800 / (3.1 * 1000 / 60 * 1.6) = 58.06 min.
        assert_eq!(hm(p.finishes(&d, at(5))[0]), "14:58");
    }

    #[test]
    fn pauses_keep_the_workout_ratio_and_counter_resets_seed_the_next_stride() {
        let mut p = Pace::new(None);
        p.observe(reading(3.0, 0, 0));
        p.observe(reading(3.0, 340, 200));
        assert_eq!(p.stride(), Some(1.7));
        p.observe(Reading::default());
        assert_eq!(p.settled(), None);
        assert_eq!(p.stride(), Some(1.7));
        // Counters cleared by Stop: the old ratio becomes the starting stride.
        p.observe(reading(3.0, 0, 0));
        assert_eq!(p.stride(), Some(1.7));
        p.observe(reading(3.0, 15, 10));
        let blended = (1.0 - 10.0 / 310.0) * 1.7 + 10.0 / 310.0 * 1.5;
        assert!((p.stride().unwrap() - blended).abs() < 1e-9);
        // A short workout does not replace the starting stride.
        p.observe(reading(3.0, 0, 0));
        assert_eq!(p.stride(), Some(1.7));
        p.reset();
        assert_eq!(p.stride(), Some(1.7));
        assert_eq!(p.settled(), None);
        // Missing counters keep the previous ones.
        p.observe(Reading {
            speed: Some(3.0),
            ..Default::default()
        });
        assert_eq!(p.counters, None);
    }

    #[test]
    fn walking_time_and_kcal_use_their_own_rates() {
        let mut p = Pace::new(None);
        for _ in 0..5 {
            p.observe(Reading {
                speed: Some(3.0),
                kcal_per_hour: Some(120),
                ..Default::default()
            });
        }
        let mut d = day(
            0,
            Preferences {
                minutes: Some(90.0),
                calories: Some(100.0),
                ..Default::default()
            },
        );
        d.active_ms = 30 * 60_000;
        d.pad_calories.total = Some(40.0);
        let f = p.finishes(&d, at(20));
        assert_eq!(f[0], None);
        assert_eq!(hm(f[1]), "15:00");
        // 60 pad kcal at 2 kcal/min.
        assert_eq!(hm(f[2]), "14:30");
        // With weight, the MET model: (2.8 - 1) * 3.5 / 200 * 80 = 2.52 kcal/min.
        d.preferences.weight = Some(80.0);
        d.kcal = Some(40.0);
        let mut q = Pace::new(None);
        for _ in 0..5 {
            q.observe(reading(3.0, 0, 0));
        }
        assert_eq!(hm(q.finishes(&d, at(0))[2]), "14:24");
    }

    #[test]
    fn finishes_need_something_left_a_positive_rate_and_less_than_a_day() {
        assert_eq!(finish(0.0, 1.0, at(0)), None);
        assert_eq!(finish(5.0, f64::NAN, at(0)), None);
        assert_eq!(finish(5.0, 0.0, at(0)), None);
        assert_eq!(finish(1e9, 1.0, at(0)), None);
        // 24.2 minutes from 14:00:50 is 14:25:02, shown as 14:25.
        assert_eq!(hm(finish(24.2, 1.0, at(50))), "14:25");
        assert_eq!(hm(finish(24.7, 1.0, at(0))), "14:25");
        assert_eq!(Pace::new(Some(f64::NAN)).prior, None);
    }
}
