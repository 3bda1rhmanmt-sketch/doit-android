//! Tasks: storage, views, search, ordering and reminders.
use crate::database::{date_text, parse_date, parse_stamp, stamp_text};
use crate::{Error, Result};
use chrono::{Days, NaiveDate, NaiveDateTime, NaiveTime};
use rusqlite::{Connection, Row, params};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    All,
    Today,
    Week,
    Upcoming,
    Done,
}

impl View {
    pub fn from_index(i: i32) -> Self {
        match i {
            1 => Self::Today,
            2 => Self::Week,
            3 => Self::Upcoming,
            4 => Self::Done,
            _ => Self::All,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Task {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub due: Option<NaiveDate>,
    pub reminder: Option<NaiveDateTime>,
    /// 0 = low, 1 = medium, 2 = high.
    pub priority: u8,
    pub category: String,
    pub tags: String,
    pub completed_at: Option<NaiveDateTime>,
}

impl Task {
    pub fn done(&self) -> bool {
        self.completed_at.is_some()
    }

    pub fn in_view(&self, view: View, today: NaiveDate) -> bool {
        match view {
            View::All => true,
            View::Done => self.done(),
            // Overdue work stays on "Today" until it is finished.
            View::Today => self.due.is_some_and(|d| d == today || (d < today && !self.done())),
            View::Week => self.due.is_some_and(|d| {
                (d >= today && d < today + Days::new(7)) || (d < today && !self.done())
            }),
            View::Upcoming => !self.done() && self.due.is_some_and(|d| d > today),
        }
    }

    /// Case-insensitive match over title, description, category and tags.
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().trim_start_matches('#').to_lowercase();
        q.is_empty()
            || [&self.title, &self.description, &self.category, &self.tags]
                .iter()
                .any(|f| f.to_lowercase().contains(&q))
    }
}

/// Normalises "work,  #Deep , work" to "work, Deep".
pub fn clean_tags(raw: &str) -> String {
    let mut seen: Vec<&str> = Vec::new();
    for tag in raw.split([',', '،']) {
        let tag = tag.trim().trim_start_matches('#').trim();
        if !tag.is_empty() && !seen.iter().any(|s| s.eq_ignore_ascii_case(tag)) {
            seen.push(tag);
        }
    }
    seen.join(", ")
}

pub fn reminder_at(day: NaiveDate, hour: u32, minute: u32) -> Option<NaiveDateTime> {
    NaiveTime::from_hms_opt(hour, minute, 0).map(|t| day.and_time(t))
}

const COLUMNS: &str =
    "id,title,description,due,reminder,priority,category,tags,completed_at";

fn from_row(r: &Row) -> rusqlite::Result<Task> {
    Ok(Task {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        due: r.get::<_, Option<String>>(3)?.and_then(|s| parse_date(&s)),
        reminder: r.get::<_, Option<String>>(4)?.and_then(|s| parse_stamp(&s)),
        priority: r.get(5)?,
        category: r.get(6)?,
        tags: r.get(7)?,
        completed_at: r.get::<_, Option<String>>(8)?.and_then(|s| parse_stamp(&s)),
    })
}

/// Open tasks in the user's own order, followed by completed ones, newest first.
pub fn all(conn: &Connection) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM tasks ORDER BY completed_at IS NOT NULL,
         CASE WHEN completed_at IS NULL THEN position END, completed_at DESC"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<Task> {
    Ok(conn.query_row(&format!("SELECT {COLUMNS} FROM tasks WHERE id=?1"), [id], from_row)?)
}

/// Inserts when `task.id == 0`, otherwise updates. Returns the row id.
pub fn save(conn: &Connection, task: &Task, now: NaiveDateTime) -> Result<i64> {
    let title = task.title.trim();
    if title.is_empty() {
        return Err(Error::Invalid(crate::lang::tr("A task needs a title", "المهمة محتاجة عنوان")));
    }
    let due = task.due.map(date_text);
    let reminder = task.reminder.map(stamp_text);
    let tags = clean_tags(&task.tags);
    if task.id == 0 {
        conn.execute(
            "INSERT INTO tasks(title,description,due,reminder,priority,category,tags,position,created_at)
             VALUES(?1,?2,?3,?4,?5,?6,?7,(SELECT COALESCE(MIN(position),0)-1 FROM tasks),?8)",
            params![title, task.description, due, reminder, task.priority.min(2),
                    task.category.trim(), tags, stamp_text(now)],
        )?;
        Ok(conn.last_insert_rowid())
    } else {
        // Changing the reminder time re-arms it.
        conn.execute(
            "UPDATE tasks SET title=?2,description=?3,due=?4,
             reminded=CASE WHEN reminder IS ?5 THEN reminded ELSE 0 END,
             reminder=?5,priority=?6,category=?7,tags=?8 WHERE id=?1",
            params![task.id, title, task.description, due, reminder, task.priority.min(2),
                    task.category.trim(), tags],
        )?;
        Ok(task.id)
    }
}

/// Flips completion and returns the new state.
pub fn toggle(conn: &Connection, id: i64, now: NaiveDateTime) -> Result<bool> {
    conn.execute(
        "UPDATE tasks SET completed_at = CASE WHEN completed_at IS NULL THEN ?2 END WHERE id=?1",
        params![id, stamp_text(now)],
    )?;
    Ok(get(conn, id)?.done())
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM tasks WHERE id=?1", [id])?;
    Ok(())
}

/// Puts a deleted task back (used by "Undo").
pub fn restore(conn: &Connection, task: &Task, now: NaiveDateTime) -> Result<()> {
    let id = save(conn, &Task { id: 0, ..task.clone() }, now)?;
    if let Some(at) = task.completed_at {
        conn.execute("UPDATE tasks SET completed_at=?2 WHERE id=?1", params![id, stamp_text(at)])?;
    }
    Ok(())
}

/// Moves `id` so that it takes the place of `target` in the manual order.
pub fn reorder(conn: &mut Connection, id: i64, target: i64) -> Result<()> {
    let tx = conn.transaction()?;
    let mut ids: Vec<i64> = tx
        .prepare("SELECT id FROM tasks ORDER BY position")?
        .query_map([], |r| r.get(0))?
        .collect::<rusqlite::Result<_>>()?;
    let (Some(from), Some(to)) =
        (ids.iter().position(|x| *x == id), ids.iter().position(|x| *x == target))
    else {
        return Ok(());
    };
    let moved = ids.remove(from);
    ids.insert(to, moved);
    for (position, id) in ids.iter().enumerate() {
        tx.execute("UPDATE tasks SET position=?2 WHERE id=?1", params![id, position as i64])?;
    }
    tx.commit()?;
    Ok(())
}

/// Returns reminders that are due and marks them as delivered.
pub fn take_due_reminders(conn: &Connection, now: NaiveDateTime) -> Result<Vec<Task>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM tasks WHERE reminded=0 AND completed_at IS NULL
         AND reminder IS NOT NULL AND reminder<=?1"
    ))?;
    let due: Vec<Task> =
        stmt.query_map([stamp_text(now)], from_row)?.collect::<rusqlite::Result<_>>()?;
    for task in &due {
        conn.execute("UPDATE tasks SET reminded=1 WHERE id=?1", [task.id])?;
    }
    Ok(due)
}

pub fn categories(tasks: &[Task]) -> Vec<String> {
    let mut list: Vec<String> =
        tasks.iter().map(|t| t.category.clone()).filter(|c| !c.is_empty()).collect();
    list.sort();
    list.dedup();
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::open_in_memory;

    fn at(s: &str) -> NaiveDateTime {
        parse_stamp(s).unwrap()
    }

    fn add(c: &Connection, title: &str, due: Option<&str>) -> i64 {
        let task = Task { title: title.into(), due: due.and_then(parse_date), ..Default::default() };
        save(c, &task, at("2026-01-10 09:00:00")).unwrap()
    }

    #[test]
    fn views_keep_overdue_work_visible() {
        let c = open_in_memory().unwrap();
        add(&c, "late", Some("2026-01-08"));
        add(&c, "now", Some("2026-01-10"));
        add(&c, "later", Some("2026-01-30"));
        let today = parse_date("2026-01-10").unwrap();
        let tasks = all(&c).unwrap();
        let count = |v| tasks.iter().filter(|t| t.in_view(v, today)).count();
        assert_eq!((count(View::Today), count(View::Week), count(View::Upcoming)), (2, 2, 1));
    }

    #[test]
    fn reorder_toggle_and_search() {
        let mut c = open_in_memory().unwrap();
        let a = add(&c, "alpha", None);
        let b = add(&c, "beta", None);
        let order = |c: &Connection| all(c).unwrap().iter().map(|t| t.id).collect::<Vec<_>>();
        assert_eq!(order(&c), [b, a]);
        reorder(&mut c, a, b).unwrap();
        assert_eq!(order(&c), [a, b]);
        assert!(toggle(&c, a, at("2026-01-10 10:00:00")).unwrap());
        assert_eq!(order(&c), [b, a]);
        assert!(get(&c, b).unwrap().matches("BET"));
        assert_eq!(clean_tags(" #a, b ,A,"), "a, b");
    }

    #[test]
    fn reminders_fire_once() {
        let c = open_in_memory().unwrap();
        let task = Task {
            title: "call".into(),
            reminder: Some(at("2026-01-10 10:00:00")),
            ..Default::default()
        };
        save(&c, &task, at("2026-01-10 09:00:00")).unwrap();
        assert!(take_due_reminders(&c, at("2026-01-10 09:59:00")).unwrap().is_empty());
        assert_eq!(take_due_reminders(&c, at("2026-01-10 10:00:00")).unwrap().len(), 1);
        assert!(take_due_reminders(&c, at("2026-01-10 10:01:00")).unwrap().is_empty());
    }
}
