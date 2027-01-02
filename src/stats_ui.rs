//! The statistics page.
use crate::app::{State, report};
use crate::lang::{arabic, tr};
use crate::statistics::{self, Bar, Data, Range, Summary, human};
use crate::{App, BarRow, StatsStore};
use chrono::{Days, Local, NaiveDate};
use slint::{ComponentHandle, ModelRc, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

fn rows(bars: &[Bar], scale: i64) -> ModelRc<BarRow> {
    let most = bars.iter().map(|b| b.tasks).max().unwrap_or(0).max(1);
    let list: Vec<BarRow> = bars
        .iter()
        .map(|b| BarRow {
            label: b.label.as_str().into(),
            value: b.secs as f32 / scale.max(1) as f32,
            text: human(b.secs).into(),
            current: b.current,
            tasks: b.tasks as i32,
            tasks_value: b.tasks as f32 / most as f32,
        })
        .collect();
    ModelRc::new(VecModel::from(list))
}

/// The change against an earlier period, and whether it went up. Empty with nothing to compare to.
fn delta(now: i64, before: i64) -> (String, bool) {
    if before == 0 {
        return (String::new(), true);
    }
    let change = (now - before) * 100 / before;
    // the mark keeps the sign on the number's left inside Arabic text
    let sign = if change >= 0 { "+" } else { "-" };
    (format!("\u{200e}{sign}{}%", change.abs()), change >= 0)
}

fn days(count: u32) -> String {
    if !arabic() {
        return format!("{count} {}", if count == 1 { "day" } else { "days" });
    }
    match count {
        1 => "يوم واحد".into(),
        2 => "يومين".into(),
        3..=10 => format!("{count} أيام"),
        _ => format!("{count} يوم"),
    }
}

pub(crate) fn show(ui: &App, state: &State) {
    let Some(data) = report(statistics::load(&state.conn)) else { return };
    let today = Local::now().date_naive();
    let s: Summary = data.summary(today);
    let store = ui.global::<StatsStore>();
    store.set_completed_total(s.completed_total as i32);
    store.set_completed_today(s.completed_today as i32);
    store.set_completion_rate(s.completion_rate as i32);
    store.set_sessions(s.sessions as i32);
    store.set_streak(days(s.streak).into());
    store.set_week_focus(human(s.week_secs).into());
    store.set_month_focus(human(s.month_secs).into());
    let (change, _) = delta(s.week_secs, s.last_week_secs);
    store.set_week_compare(if change.is_empty() {
        tr("No focus last week", "لسه مفيش تركيز الأسبوع اللي فات").into()
    } else {
        format!("{} {} ({change})", tr("Was", "كان"), human(s.last_week_secs)).into()
    });
    let (change, _) = delta(s.month_secs, s.last_month_secs);
    store.set_month_compare(if change.is_empty() {
        tr("No focus last month", "لسه مفيش تركيز الشهر اللي فات").into()
    } else {
        format!("{} {} ({change})", tr("Was", "كان"), human(s.last_month_secs)).into()
    });
    show_range(ui, &data, &s, today, i64::from(state.goal_min()) * 60);
}

fn show_range(ui: &App, data: &Data, s: &Summary, today: NaiveDate, goal: i64) {
    let store = ui.global::<StatsStore>();
    let (range, total, before, bucket_goal) = match store.get_range() {
        0 => (Range::Day, s.today_secs, data.summary(today - Days::new(1)).today_secs, 0),
        2 => {
            let span = |end: NaiveDate| data.bars(Range::Month, end).iter().map(|b| b.secs).sum::<i64>();
            (Range::Month, span(today), span(today - Days::new(35)), goal * 7)
        }
        _ => (Range::Week, s.week_secs, s.last_week_secs, goal),
    };
    let bars = data.bars(range, today);
    let scale = bars.iter().map(|b| b.secs).max().unwrap_or(0).max(bucket_goal).max(1);
    store.set_bars(rows(&bars, scale));
    store.set_goal_line(if bucket_goal > 0 { bucket_goal as f32 / scale as f32 } else { -1.0 });
    store.set_goal_text(match range {
        Range::Day => tr("3-hour blocks", "فترات كل 3 ساعات").into(),
        Range::Week => format!("{} {} {}", tr("Dashed line: goal of", "الخط المتقطع: هدف"), human(goal), tr("a day", "في اليوم")).into(),
        Range::Month => format!("{} {} {}", tr("Dashed line: goal of", "الخط المتقطع: هدف"), human(goal * 7), tr("a week", "في الأسبوع")).into(),
    });
    store.set_range_focus(human(total).into());
    let (text, up) = delta(total, before);
    store.set_delta(text.into());
    store.set_delta_up(up);
}

pub(crate) fn wire(ui: &App, state: &Rc<RefCell<State>>) {
    let (weak, state) = (ui.as_weak(), state.clone());
    ui.global::<StatsStore>().on_refresh(move || {
        if let Some(ui) = weak.upgrade() {
            show(&ui, &state.borrow());
        }
    });
}
