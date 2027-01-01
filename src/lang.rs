//! The two interface languages and the few formats that depend on them.
use chrono::{Datelike, NaiveDate, NaiveTime, Timelike, Weekday};
use std::sync::atomic::{AtomicBool, Ordering};

static ARABIC: AtomicBool = AtomicBool::new(false);

pub fn set_arabic(on: bool) {
    ARABIC.store(on, Ordering::Relaxed);
}

pub fn arabic() -> bool {
    ARABIC.load(Ordering::Relaxed)
}

/// Picks the text for the current language.
pub fn tr(en: &'static str, ar: &'static str) -> &'static str {
    if arabic() { ar } else { en }
}

pub fn weekday(day: Weekday) -> &'static str {
    let i = day.num_days_from_monday() as usize;
    if arabic() {
        ["الاثنين", "الثلاثاء", "الأربعاء", "الخميس", "الجمعة", "السبت", "الأحد"][i]
    } else {
        ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"][i]
    }
}

/// Short enough for chart and table columns.
pub fn weekday_short(day: Weekday) -> &'static str {
    let i = day.num_days_from_monday() as usize;
    if arabic() {
        ["اثنين", "ثلاثاء", "أربعاء", "خميس", "جمعة", "سبت", "أحد"][i]
    } else {
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][i]
    }
}

fn month(date: NaiveDate) -> String {
    if arabic() {
        ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر",
         "نوفمبر", "ديسمبر"][date.month0() as usize]
            .to_string()
    } else {
        date.format("%b").to_string()
    }
}

/// "24 Dec"
pub fn day_month(date: NaiveDate) -> String {
    format!("{} {}", date.day(), month(date))
}

/// "Thu 24 Dec"
pub fn weekday_day_month(date: NaiveDate) -> String {
    let name = if arabic() { weekday(date.weekday()) } else { weekday_short(date.weekday()) };
    format!("{name} {}", day_month(date))
}

/// "Thursday, 24 December"
pub fn long_date(date: NaiveDate) -> String {
    if arabic() {
        format!("{}، {}", weekday(date.weekday()), day_month(date))
    } else {
        date.format("%A, %-d %B").to_string()
    }
}

/// "3:05 PM"
pub fn clock(time: NaiveTime) -> String {
    let (pm, hour) = time.hour12();
    let half = if pm { tr("PM", "م") } else { tr("AM", "ص") };
    format!("{hour}:{:02} {half}", time.minute())
}
