//! Productivity figures derived from tasks and focus sessions.
use crate::Result;
use crate::database::parse_stamp;
use crate::lang::{arabic, day_month, weekday_short};
use crate::timer::Phase;
use chrono::{Datelike, Days, NaiveDate, NaiveDateTime, Timelike};
use rusqlite::Connection;
use std::collections::HashSet;

pub struct Data {
    /// Focus work only: (ended at, seconds, ran to completion).
    pub focus: Vec<(NaiveDateTime, i64, bool)>,
    pub completed: Vec<NaiveDateTime>,
    pub total_tasks: usize,
}

#[derive(Debug, Default, PartialEq)]
pub struct Summary {
    pub completed_total: usize,
    pub completion_rate: u32,
    pub completed_today: usize,
    pub today_secs: i64,
    pub week_secs: i64,
    pub last_week_secs: i64,
    pub month_secs: i64,
    pub last_month_secs: i64,
    pub sessions: usize,
    pub streak: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bar {
    pub label: String,
    pub secs: i64,
    pub tasks: usize,
    pub current: bool,
}

#[derive(Clone, Copy, Debug)]
pub enum Range {
    Day,
    Week,
    Month,
}

pub fn load(conn: &Connection) -> Result<Data> {
    let focus = conn
        .prepare_cached("SELECT ended_at,actual_secs,completed FROM sessions WHERE kind IN (?1,?2,?3,?4,?5)")?
        .query_map([Phase::Focus, Phase::Short, Phase::Long, Phase::Custom, Phase::Open].map(Phase::code), |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, bool>(2)?))
        })?
        .filter_map(|r| r.ok().and_then(|(t, s, c)| parse_stamp(&t).map(|t| (t, s, c))))
        .collect();
    let completed = conn
        .prepare_cached("SELECT completed_at FROM tasks WHERE completed_at IS NOT NULL")?
        .query_map([], |r| r.get::<_, String>(0))?
        .filter_map(|r| r.ok().and_then(|t| parse_stamp(&t)))
        .collect();
    let total_tasks = conn.query_row("SELECT COUNT(*) FROM tasks", [], |r| r.get::<_, i64>(0))?;
    Ok(Data { focus, completed, total_tasks: total_tasks as usize })
}

/// Consecutive active days ending today (or yesterday, while today is still open).
pub fn streak(days: &HashSet<NaiveDate>, today: NaiveDate) -> u32 {
    let mut day = if days.contains(&today) { today } else { today - Days::new(1) };
    let mut count = 0;
    while days.contains(&day) {
        count += 1;
        day = day - Days::new(1);
    }
    count
}

fn monday(day: NaiveDate) -> NaiveDate {
    day - Days::new(day.weekday().num_days_from_monday() as u64)
}

impl Data {
    fn secs_between(&self, from: NaiveDate, to: NaiveDate) -> i64 {
        self.focus.iter().filter(|(t, ..)| t.date() >= from && t.date() <= to).map(|f| f.1).sum()
    }

    pub fn summary(&self, today: NaiveDate) -> Summary {
        let week = monday(today);
        let month = today.with_day(1).unwrap_or(today);
        let prev_month_end = month - Days::new(1);
        let prev_month = prev_month_end.with_day(1).unwrap_or(prev_month_end);
        let elapsed = (today - month).num_days() as u64;
        let weekday = today.weekday().num_days_from_monday() as u64;
        let active: HashSet<NaiveDate> = self
            .focus
            .iter()
            .filter(|f| f.2)
            .map(|f| f.0.date())
            .chain(self.completed.iter().map(|t| t.date()))
            .collect();
        Summary {
            completed_total: self.completed.len(),
            completion_rate: (self.completed.len() * 100).checked_div(self.total_tasks).unwrap_or(0) as u32,
            completed_today: self.completed.iter().filter(|t| t.date() == today).count(),
            today_secs: self.secs_between(today, today),
            week_secs: self.secs_between(week, today),
            // Comparisons cover the same number of days in the earlier period.
            last_week_secs: self.secs_between(week - Days::new(7), week - Days::new(7) + Days::new(weekday)),
            month_secs: self.secs_between(month, today),
            last_month_secs: self
                .secs_between(prev_month, (prev_month + Days::new(elapsed)).min(prev_month_end)),
            sessions: self.focus.iter().filter(|f| f.2).count(),
            streak: streak(&active, today),
        }
    }

    pub fn bars(&self, range: Range, today: NaiveDate) -> Vec<Bar> {
        match range {
            // Eight blocks of three hours.
            Range::Day => (0..8u32)
                .map(|block| {
                    let inside = |t: &NaiveDateTime| t.date() == today && t.hour() / 3 == block;
                    Bar {
                        label: if arabic() { format!("{}", block * 3) } else { format!("{:02}h", block * 3) },
                        secs: self.focus.iter().filter(|f| inside(&f.0)).map(|f| f.1).sum(),
                        tasks: self.completed.iter().filter(|t| inside(t)).count(),
                        current: false,
                    }
                })
                .collect(),
            Range::Week => (0..7)
                .map(|i| {
                    let day = monday(today) + Days::new(i);
                    self.bar(day, day, weekday_short(day.weekday()).to_string(), day == today)
                })
                .collect(),
            // Five rolling seven-day blocks, newest last.
            Range::Month => (0..5u64)
                .rev()
                .map(|back| {
                    let end = today - Days::new(back * 7);
                    let start = end - Days::new(6);
                    self.bar(start, end, day_month(start), back == 0)
                })
                .collect(),
        }
    }

    fn bar(&self, from: NaiveDate, to: NaiveDate, label: String, current: bool) -> Bar {
        Bar {
            label,
            secs: self.secs_between(from, to),
            tasks: self.completed.iter().filter(|t| t.date() >= from && t.date() <= to).count(),
            current,
        }
    }
}

/// "2h 40m", "35m", "0m".
pub fn human(secs: i64) -> String {
    let minutes = secs / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    match (arabic(), h) {
        (false, 0) => format!("{m}m"),
        (false, _) => format!("{h}h {m:02}m"),
        (true, 0) => format!("{m} د"),
        (true, _) => format!("{h} س {m:02} د"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streak_and_weeks() {
        let t = |s| parse_stamp(s).unwrap();
        let data = Data {
            focus: vec![
                (t("2026-01-12 10:00:00"), 1500, true),
                (t("2026-01-13 10:00:00"), 1500, true),
                (t("2026-01-05 10:00:00"), 600, false),
            ],
            completed: vec![t("2026-01-11 09:00:00")],
            total_tasks: 4,
        };
        let s = data.summary(t("2026-01-14 08:00:00").date());
        assert_eq!((s.streak, s.week_secs, s.last_week_secs, s.completion_rate), (3, 3000, 600, 25));
        assert_eq!(data.bars(Range::Week, t("2026-01-14 08:00:00").date())[0].secs, 1500);
        assert_eq!(human(9600), "2h 40m");
    }
}
