//! Focus timer: a deadline-based state machine plus session history.
//! Time comes from a monotonic clock, so a slow or busy machine never causes drift.
use crate::Result;
use crate::lang::tr;
use crate::database::{parse_stamp, stamp_text};
use crate::settings::Settings;
use chrono::NaiveDateTime;
use rusqlite::{Connection, params};
use crate::clock::Instant;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Sessions recorded by versions before 1.4; no longer offered.
    Focus,
    Short,
    Long,
    Custom,
    /// Counts up until it is stopped, for work of unknown length.
    Open,
}

/// An open session nobody stops ends here, so one forgotten overnight does not grow forever.
const OPEN_CAP: Duration = Duration::from_secs(12 * 3600);
/// The last stretch of a countdown, during which it can be extended.
const EXTEND_WINDOW: Duration = Duration::from_secs(2 * 60);
pub const EXTEND_STEP: Duration = Duration::from_secs(5 * 60);

impl Phase {
    /// The number stored in the database. 1 and 2 were rest periods and are not reused.
    pub fn code(self) -> i64 {
        match self {
            Self::Focus => 0,
            Self::Custom => 3,
            Self::Short => 4,
            Self::Long => 5,
            Self::Open => 6,
        }
    }

    pub fn from_code(code: i64) -> Self {
        match code {
            3 => Self::Custom,
            4 => Self::Short,
            5 => Self::Long,
            6 => Self::Open,
            _ => Self::Focus,
        }
    }

    /// The position of this choice on the Focus page.
    pub fn index(self) -> i32 {
        match self {
            Self::Short | Self::Focus => 0,
            Self::Long => 1,
            Self::Custom => 2,
            Self::Open => 3,
        }
    }

    pub fn from_index(index: i32) -> Self {
        match index {
            1 => Self::Long,
            2 => Self::Custom,
            3 => Self::Open,
            _ => Self::Short,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Focus => tr("Focus", "تركيز"),
            Self::Short => tr("Short", "قصير"),
            Self::Long => tr("Long", "طويل"),
            Self::Custom => tr("Custom", "مخصص"),
            Self::Open => tr("Count up", "تصاعدي"),
        }
    }

    /// The mode's name as the user sees it: their own, or the usual one.
    pub fn name(self, s: &Settings) -> String {
        let own = match self {
            Self::Focus => "",
            _ => &s.mode_names[self.index() as usize],
        };
        if own.is_empty() { self.label().into() } else { own.into() }
    }

    pub fn duration(self, s: &Settings) -> Duration {
        let minutes = match self {
            Self::Short | Self::Focus => s.short_min,
            Self::Long => s.long_min,
            Self::Custom => s.custom_min,
            Self::Open => return OPEN_CAP,
        };
        Duration::from_secs(u64::from(minutes) * 60)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    Idle,
    Running { deadline: Instant },
    // Time spent, not time left: it stays true whatever happens to the length meanwhile.
    Paused { spent: Duration },
}

/// A finished or abandoned stretch of time, ready to be stored.
#[derive(Debug, Clone, PartialEq)]
pub struct Record {
    pub phase: Phase,
    pub planned: Duration,
    pub actual: Duration,
    pub completed: bool,
}

/// Abandoned sessions shorter than this are not worth remembering.
const MIN_PARTIAL: Duration = Duration::from_secs(60);

#[derive(Debug)]
pub struct Timer {
    pub phase: Phase,
    planned: Duration,
    /// Time added to this session on top of its mode's length.
    extra: Duration,
    state: State,
}

impl Timer {
    pub fn new(settings: &Settings) -> Self {
        Self { phase: Phase::Short, planned: Phase::Short.duration(settings), extra: Duration::ZERO, state: State::Idle }
    }

    pub fn running(&self) -> bool {
        matches!(self.state, State::Running { .. })
    }

    pub fn paused(&self) -> bool {
        matches!(self.state, State::Paused { .. })
    }

    pub fn planned(&self) -> Duration {
        self.planned
    }

    pub fn remaining(&self, now: Instant) -> Duration {
        match self.state {
            State::Idle => self.planned,
            State::Running { deadline } => deadline.saturating_duration_since(now),
            State::Paused { spent } => self.planned.saturating_sub(spent),
        }
    }

    fn spent(&self, now: Instant) -> Duration {
        match self.state {
            State::Paused { spent } => spent,
            _ => self.planned.saturating_sub(self.remaining(now)),
        }
    }

    /// The seconds on the clock: what is left of a countdown, or what has passed of an open
    /// session. Time left is rounded up, so "0:00" appears only when it is really over.
    pub fn clock_secs(&self, now: Instant) -> u64 {
        match self.phase {
            Phase::Open => self.spent(now).as_secs(),
            _ => self.remaining(now).as_secs_f64().ceil() as u64,
        }
    }

    /// How full the dial is, 0.0 ..= 1.0: the share of a countdown already spent, or of the
    /// current hour of an open session. Moves in whole seconds, so nothing repaints between them.
    pub fn progress(&self, now: Instant) -> f32 {
        let clock = self.clock_secs(now);
        match self.phase {
            Phase::Open => (clock % 3600) as f32 / 3600.0,
            _ => 1.0 - clock as f32 / self.planned.as_secs_f32().max(1.0),
        }
    }

    /// Whether this countdown is close enough to its end to offer more time.
    pub fn can_extend(&self, now: Instant) -> bool {
        // Half the session for very short ones, so the offer is not there from the start.
        let window = EXTEND_WINDOW.min(self.planned / 2);
        self.phase != Phase::Open && self.state != State::Idle && self.remaining(now) <= window
    }

    /// Adds time to the session in hand, if it is near its end.
    pub fn extend(&mut self, now: Instant) {
        if !self.can_extend(now) {
            return;
        }
        // A deadline that has just passed, before anything noticed, counts from now.
        if let State::Running { deadline } = &mut self.state {
            *deadline = (*deadline).max(now) + EXTEND_STEP;
        }
        self.planned += EXTEND_STEP;
        self.extra += EXTEND_STEP;
    }

    /// Start, pause or resume.
    pub fn toggle(&mut self, now: Instant) {
        self.state = match self.state {
            State::Idle => State::Running { deadline: now + self.planned },
            State::Running { .. } => State::Paused { spent: self.spent(now) },
            State::Paused { spent } => {
                // A length cut below what was already spent must not forget that time.
                self.planned = self.planned.max(spent);
                State::Running { deadline: now + (self.planned - spent) }
            }
        };
    }

    /// What has been spent so far in the running or paused session, for checkpoints.
    pub fn snapshot(&self, now: Instant) -> Option<Record> {
        (self.state != State::Idle).then(|| Record {
            phase: self.phase,
            planned: self.planned,
            actual: self.spent(now),
            completed: false,
        })
    }

    fn partial(&self, now: Instant) -> Option<Record> {
        let actual = self.spent(now);
        (self.state != State::Idle && actual >= MIN_PARTIAL).then(|| Record {
            phase: self.phase,
            planned: self.planned,
            actual,
            // An open session has no target to fall short of: stopping it is finishing it.
            completed: self.phase == Phase::Open,
        })
    }

    /// Stops the current session and switches phase. Returns what should be logged.
    pub fn select(&mut self, phase: Phase, settings: &Settings, now: Instant) -> Option<Record> {
        let record = self.partial(now);
        self.phase = phase;
        self.planned = phase.duration(settings);
        self.extra = Duration::ZERO;
        self.state = State::Idle;
        record
    }

    pub fn reset(&mut self, settings: &Settings, now: Instant) -> Option<Record> {
        self.select(self.phase, settings, now)
    }

    /// New durations apply to an idle or paused timer at once, keeping the time already spent
    /// and any time added. A running session keeps the length it started with, and the new one
    /// takes effect after it ends or is reset.
    pub fn apply_settings(&mut self, settings: &Settings) {
        if !self.running() {
            self.planned = self.phase.duration(settings) + self.extra;
        }
    }

    /// Call regularly. When the deadline passes, records the session and gets the same
    /// length ready again.
    pub fn poll(&mut self, settings: &Settings, now: Instant) -> Option<Record> {
        if !self.running() || !self.remaining(now).is_zero() {
            return None;
        }
        let record = Record {
            phase: self.phase,
            planned: self.planned,
            actual: self.planned,
            completed: true,
        };
        self.planned = self.phase.duration(settings);
        self.extra = Duration::ZERO;
        self.state = State::Idle;
        Some(record)
    }
}

const STATE_KEY: &str = "session";

impl Timer {
    /// Everything needed to carry on after Android has closed the app. A running session is
    /// stored by the wall-clock moment it ends, which survives the process.
    pub fn save_state(&self, now: Instant, wall_ms: i64) -> String {
        let (kind, value) = match self.state {
            State::Idle => ("I", 0),
            State::Running { .. } => ("R", wall_ms + self.remaining(now).as_millis() as i64),
            State::Paused { spent } => ("P", spent.as_millis() as i64),
        };
        format!("{},{},{},{kind},{value}", self.phase.code(), self.planned.as_secs(), self.extra.as_secs())
    }

    /// The stored session. If it ran out while the app was closed, also returns its record
    /// and how long ago it ended.
    pub fn restore(stored: &str, settings: &Settings, now: Instant, wall_ms: i64) -> (Self, Option<(Record, Duration)>) {
        let mut timer = Self::new(settings);
        let parts: Vec<&str> = stored.split(',').collect();
        let [code, planned, extra, kind, value] = parts[..] else { return (timer, None) };
        let (Ok(code), Ok(planned), Ok(extra), Ok(value)) =
            (code.parse::<i64>(), planned.parse::<u64>(), extra.parse::<u64>(), value.parse::<i64>())
        else {
            return (timer, None);
        };
        timer.phase = Phase::from_code(code);
        timer.planned = Duration::from_secs(planned);
        timer.extra = Duration::from_secs(extra);
        match kind {
            "R" => {
                // Never longer than the session itself, even if the phone's clock was moved.
                let left = Duration::from_millis((value - wall_ms).max(0) as u64).min(timer.planned);
                if left.is_zero() {
                    let record = Record { phase: timer.phase, planned: timer.planned, actual: timer.planned, completed: true };
                    let ago = Duration::from_millis((wall_ms - value).max(0) as u64);
                    timer.planned = timer.phase.duration(settings);
                    timer.extra = Duration::ZERO;
                    return (timer, Some((record, ago)));
                }
                timer.state = State::Running { deadline: now + left };
            }
            "P" => timer.state = State::Paused { spent: Duration::from_millis(value.max(0) as u64) },
            _ => timer.planned = timer.phase.duration(settings) + timer.extra,
        }
        (timer, None)
    }

    /// How long ago a running countdown reached zero.
    pub fn overdue(&self, now: Instant) -> Duration {
        match self.state {
            State::Running { deadline } => now.saturating_duration_since(deadline),
            _ => Duration::ZERO,
        }
    }
}

pub fn load_state(conn: &Connection) -> Option<String> {
    conn.query_row("SELECT value FROM settings WHERE key=?1", params![STATE_KEY], |r| r.get(0)).ok()
}

pub fn store_state(conn: &Connection, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
        params![STATE_KEY, value],
    )?;
    Ok(())
}

/// Focus time recorded on the day of `at`.
pub fn seconds_on(conn: &Connection, at: NaiveDateTime) -> Result<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(SUM(actual_secs),0) FROM sessions WHERE kind NOT IN (1,2) AND ended_at LIKE ?1",
        params![format!("{}%", at.format("%Y-%m-%d"))],
        |r| r.get(0),
    )?)
}

pub fn log(conn: &Connection, r: &Record, at: NaiveDateTime) -> Result<()> {
    conn.execute(
        "INSERT INTO sessions(kind,planned_secs,actual_secs,completed,ended_at) VALUES(?1,?2,?3,?4,?5)",
        params![r.phase.code(), r.planned.as_secs() as i64, r.actual.as_secs() as i64,
                r.completed, stamp_text(at)],
    )?;
    Ok(())
}

/// Forgets every recorded focus session. A timer that is running is not touched.
pub fn clear_history(conn: &Connection) -> Result<()> {
    conn.execute("DELETE FROM sessions", [])?;
    Ok(())
}

pub fn history(conn: &Connection, limit: u32) -> Result<Vec<(Phase, i64, bool, NaiveDateTime)>> {
    let rows = conn
        .prepare_cached("SELECT kind,actual_secs,completed,ended_at FROM sessions WHERE kind NOT IN (1,2) ORDER BY ended_at DESC, id DESC LIMIT ?1")?
        .query_map([limit], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, i64>(1)?, r.get::<_, bool>(2)?, r.get::<_, String>(3)?))
        })?
        .filter_map(|r| {
            r.ok().and_then(|(k, s, c, t)| parse_stamp(&t).map(|t| (Phase::from_code(k), s, c, t)))
        })
        .collect();
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_resume_and_finish() {
        let s = Settings::default();
        let t0 = Instant::now();
        let min = |m: u64| Duration::from_secs(m * 60);
        let mut timer = Timer::new(&s);
        timer.toggle(t0);
        timer.toggle(t0 + min(10));
        // Time spent paused does not count.
        assert_eq!(timer.remaining(t0 + min(60)), min(15));
        timer.toggle(t0 + min(60));
        assert!(timer.poll(&s, t0 + min(74)).is_none());
        let done = timer.poll(&s, t0 + min(75)).unwrap();
        assert!(done.completed);
        // The same length waits to be started again; nothing starts by itself.
        assert_eq!((done.actual, timer.phase, timer.running()), (min(25), Phase::Short, false));
        assert_eq!(timer.remaining(t0 + min(75)), min(25));
    }

    #[test]
    fn reset_logs_only_meaningful_partials() {
        let s = Settings::default();
        let t0 = Instant::now();
        let mut timer = Timer::new(&s);
        timer.toggle(t0);
        assert!(timer.reset(&s, t0 + Duration::from_secs(30)).is_none());
        timer.toggle(t0);
        let partial = timer.reset(&s, t0 + Duration::from_secs(120)).unwrap();
        assert!(!partial.completed);
    }

    #[test]
    fn a_session_survives_the_app_being_closed() {
        let s = Settings::default();
        let t0 = Instant::now();
        let min = |m: u64| Duration::from_secs(m * 60);
        let wall = 1_000_000_000;
        let mut timer = Timer::new(&s);
        timer.toggle(t0);
        let stored = timer.save_state(t0 + min(5), wall);
        // Reopened three minutes later: still running, with the time gone.
        let (back, done) = Timer::restore(&stored, &s, t0, wall + 180_000);
        assert!(done.is_none() && back.running());
        assert_eq!(back.remaining(t0), min(17));
        // Reopened after the end: recorded once, as finished when it really ended.
        let (back, done) = Timer::restore(&stored, &s, t0, wall + 25 * 60_000);
        let (record, ago) = done.unwrap();
        assert_eq!((record.completed, record.actual, ago), (true, min(25), min(5)));
        assert!(!back.running() && back.remaining(t0) == min(25));
        // A paused session keeps what was spent.
        timer.toggle(t0 + min(5));
        let (back, _) = Timer::restore(&timer.save_state(t0 + min(9), wall), &s, t0, wall + 9_999_999);
        assert!(back.paused() && back.remaining(t0) == min(20));
        assert!(!Timer::restore("rubbish", &s, t0, wall).0.running());
    }

    #[test]
    fn new_length_applies_when_paused_not_when_running() {
        let t0 = Instant::now();
        let min = |m: u64| Duration::from_secs(m * 60);
        let s = Settings::default();
        let mut timer = Timer::new(&s);
        timer.toggle(t0);
        let longer = Settings { short_min: 40, ..Default::default() };
        timer.apply_settings(&longer);
        assert_eq!(timer.planned(), min(25));
        timer.toggle(t0 + min(5));
        timer.apply_settings(&Settings { short_min: 10, ..Default::default() });
        // The five minutes already spent stay spent.
        assert_eq!(timer.planned(), min(10));
        assert_eq!(timer.remaining(t0 + min(5)), min(5));
        timer.apply_settings(&Settings { short_min: 60, ..Default::default() });
        assert_eq!(timer.remaining(t0 + min(5)), min(55));
        // Cut below what was spent and put back: nothing is forgotten.
        timer.apply_settings(&Settings { short_min: 2, ..Default::default() });
        assert_eq!(timer.remaining(t0 + min(5)), min(0));
        timer.apply_settings(&Settings { short_min: 25, ..Default::default() });
        assert_eq!(timer.remaining(t0 + min(5)), min(20));
        // Finishing under a cut length still records the time really spent.
        let cut = Settings { short_min: 2, ..Default::default() };
        timer.apply_settings(&cut);
        timer.toggle(t0 + min(6));
        assert_eq!(timer.poll(&cut, t0 + min(6)).unwrap().actual, min(5));
    }

    #[test]
    fn an_open_session_counts_up_and_stopping_it_finishes_it() {
        let s = Settings::default();
        let t0 = Instant::now();
        let secs = Duration::from_secs;
        let mut timer = Timer::new(&s);
        timer.select(Phase::Open, &s, t0);
        assert_eq!(timer.clock_secs(t0), 0);
        timer.toggle(t0);
        assert_eq!(timer.clock_secs(t0 + secs(3700)), 3700);
        assert!((timer.progress(t0 + secs(3700)) - 100.0 / 3600.0).abs() < 1e-6);
        assert!(!timer.can_extend(t0 + secs(3700)));
        timer.toggle(t0 + secs(3700));
        assert_eq!(timer.clock_secs(t0 + secs(9000)), 3700);
        let done = timer.reset(&s, t0 + secs(9000)).unwrap();
        assert_eq!((done.completed, done.actual, timer.clock_secs(t0)), (true, secs(3700), 0));
        // Too short to keep.
        timer.toggle(t0);
        assert!(timer.reset(&s, t0 + secs(40)).is_none());
        // Forgotten sessions end by themselves.
        timer.toggle(t0);
        assert_eq!(timer.poll(&s, t0 + OPEN_CAP).unwrap().actual, OPEN_CAP);
    }

    #[test]
    fn time_is_added_only_near_the_end() {
        let s = Settings::default();
        let t0 = Instant::now();
        let min = |m: u64| Duration::from_secs(m * 60);
        let mut timer = Timer::new(&s);
        timer.extend(t0);
        assert_eq!(timer.planned(), min(25));
        timer.toggle(t0);
        assert!(!timer.can_extend(t0 + min(22)));
        assert!(timer.can_extend(t0 + min(23)));
        timer.extend(t0 + min(24));
        assert_eq!((timer.planned(), timer.remaining(t0 + min(24))), (min(30), min(6)));
        assert!(!timer.can_extend(t0 + min(24)));
        // A settings change while paused keeps the added time.
        timer.toggle(t0 + min(29));
        timer.apply_settings(&s);
        assert_eq!((timer.planned(), timer.remaining(t0 + min(29))), (min(30), min(1)));
        timer.toggle(t0 + min(40));
        let done = timer.poll(&s, t0 + min(41)).unwrap();
        assert_eq!((done.completed, done.actual), (true, min(30)));
        // The next session is back to the usual length.
        assert_eq!(timer.planned(), min(25));
    }

    #[test]
    fn a_very_short_session_offers_more_time_only_in_its_second_half() {
        let s = Settings { short_min: 1, ..Default::default() };
        let t0 = Instant::now();
        let mut timer = Timer::new(&s);
        timer.toggle(t0);
        assert!(!timer.can_extend(t0 + Duration::from_secs(29)));
        assert!(timer.can_extend(t0 + Duration::from_secs(30)));
    }
}
