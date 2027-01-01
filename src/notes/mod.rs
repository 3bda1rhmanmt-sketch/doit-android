//! Notes: storage, search and Markdown helpers.
use crate::Result;
use crate::database::{parse_stamp, stamp_text};
use chrono::NaiveDateTime;
use rusqlite::{Connection, Row, params};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Note {
    pub id: i64,
    pub title: String,
    pub description: String,
    pub body: String,
    pub category: String,
    pub tags: String,
    pub pinned: bool,
    pub created_at: Option<NaiveDateTime>,
    pub updated_at: Option<NaiveDateTime>,
}

impl Note {
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().trim_start_matches('#').to_lowercase();
        q.is_empty()
            || [&self.title, &self.description, &self.body, &self.category, &self.tags]
                .iter()
                .any(|f| f.to_lowercase().contains(&q))
    }

    /// First meaningful line, used in lists.
    pub fn excerpt(&self) -> String {
        let source = if self.description.trim().is_empty() { &self.body } else { &self.description };
        source
            .lines()
            .map(|l| l.trim_start_matches(['#', '>', '-', '*', ' ', '[', ']']).replace(['*', '`'], ""))
            .find(|l| !l.is_empty())
            .map(|l| l.chars().take(90).collect())
            .unwrap_or_default()
    }
}

const COLUMNS: &str = "id,title,description,body,category,tags,pinned,created_at,updated_at";

fn from_row(r: &Row) -> rusqlite::Result<Note> {
    Ok(Note {
        id: r.get(0)?,
        title: r.get(1)?,
        description: r.get(2)?,
        body: r.get(3)?,
        category: r.get(4)?,
        tags: r.get(5)?,
        pinned: r.get(6)?,
        created_at: parse_stamp(&r.get::<_, String>(7)?),
        updated_at: parse_stamp(&r.get::<_, String>(8)?),
    })
}

/// Pinned notes first, then the most recently edited.
pub fn all(conn: &Connection) -> Result<Vec<Note>> {
    let mut stmt = conn.prepare_cached(&format!(
        "SELECT {COLUMNS} FROM notes ORDER BY pinned DESC, updated_at DESC, id DESC"
    ))?;
    let rows = stmt.query_map([], from_row)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn get(conn: &Connection, id: i64) -> Result<Note> {
    Ok(conn.query_row(&format!("SELECT {COLUMNS} FROM notes WHERE id=?1"), [id], from_row)?)
}

pub fn create(conn: &Connection, now: NaiveDateTime) -> Result<i64> {
    let now = stamp_text(now);
    conn.execute("INSERT INTO notes(created_at,updated_at) VALUES(?1,?1)", [now])?;
    Ok(conn.last_insert_rowid())
}

/// Saves the editable fields. The modification time only moves when something changed.
pub fn save(conn: &Connection, note: &Note, now: NaiveDateTime) -> Result<()> {
    conn.execute(
        "UPDATE notes SET title=?2,description=?3,body=?4,category=?5,tags=?6,updated_at=?7
         WHERE id=?1 AND (title,description,body,category,tags) IS NOT (?2,?3,?4,?5,?6)",
        params![note.id, note.title, note.description, note.body, note.category.trim(),
                crate::tasks::clean_tags(&note.tags), stamp_text(now)],
    )?;
    Ok(())
}

pub fn toggle_pin(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("UPDATE notes SET pinned = 1 - pinned WHERE id=?1", [id])?;
    Ok(())
}

pub fn delete(conn: &Connection, id: i64) -> Result<()> {
    conn.execute("DELETE FROM notes WHERE id=?1", [id])?;
    Ok(())
}

/// The preview renderer supports a CommonMark subset (no headings, quotes, rules or task
/// boxes), so those are rewritten into forms it can show. One entry per source line:
/// `(heading level, markdown)`.
pub fn preview_lines(body: &str) -> Vec<(u8, String)> {
    let mut in_code = false;
    body.lines()
        .filter_map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with("```") {
                in_code = !in_code;
                return None;
            }
            if in_code {
                return Some((0, format!("`{}`", line.replace('`', "'"))));
            }
            let level = trimmed.chars().take_while(|c| *c == '#').count();
            if (1..=6).contains(&level) && trimmed[level..].starts_with(' ') {
                return Some((level.min(3) as u8, trimmed[level..].trim().to_string()));
            }
            if matches!(trimmed, "---" | "***" | "___") {
                return Some((0, "———————".into()));
            }
            for (prefix, mark) in [("- [ ] ", "[   ]  "), ("- [x] ", "[x]  "), ("- [X] ", "[x]  "), ("> ", "|  ")] {
                if let Some(rest) = trimmed.strip_prefix(prefix) {
                    return Some((0, format!("{mark}{rest}")));
                }
            }
            Some((0, line.to_string()))
        })
        .collect()
}

/// Applies a toolbar action to the selection `[start, end)` (byte offsets).
/// Returns the new text and the new selection.
pub fn format_selection(text: &str, a: usize, b: usize, action: &str) -> (String, usize, usize) {
    let clamp = |mut i: usize| {
        i = i.min(text.len());
        while !text.is_char_boundary(i) {
            i -= 1;
        }
        i
    };
    let (start, end) = (clamp(a.min(b)), clamp(a.max(b)));
    let wrap = match action {
        "bold" => Some("**"),
        "italic" => Some("*"),
        "code" => Some("`"),
        "strike" => Some("~~"),
        _ => None,
    };
    let mut out = text.to_string();
    if let Some(mark) = wrap {
        out.insert_str(end, mark);
        out.insert_str(start, mark);
        return (out, start + mark.len(), end + mark.len());
    }
    let prefix = match action {
        "heading" => "## ",
        "list" => "- ",
        "check" => "- [ ] ",
        "quote" => "> ",
        _ => return (out, start, end),
    };
    let line = text[..start].rfind('\n').map_or(0, |i| i + 1);
    out.insert_str(line, prefix);
    (out, start + prefix.len(), end + prefix.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::open_in_memory;

    #[test]
    fn save_only_touches_timestamp_on_change() {
        let c = open_in_memory().unwrap();
        let t = |s| parse_stamp(s).unwrap();
        let id = create(&c, t("2026-01-01 08:00:00")).unwrap();
        let mut note = get(&c, id).unwrap();
        save(&c, &note, t("2026-01-02 08:00:00")).unwrap();
        assert_eq!(get(&c, id).unwrap().updated_at, note.updated_at);
        note.title = "Idea".into();
        save(&c, &note, t("2026-01-02 08:00:00")).unwrap();
        assert_eq!(get(&c, id).unwrap().updated_at, Some(t("2026-01-02 08:00:00")));
    }

    #[test]
    fn markdown_helpers_respect_utf8() {
        let (s, a, b) = format_selection("مرحبا", 0, "مرحبا".len(), "bold");
        assert_eq!(&s[a..b], "مرحبا");
        assert_eq!(s, "**مرحبا**");
        // An offset inside a character is clamped instead of panicking.
        format_selection("é", 1, 1, "italic");
        assert_eq!(preview_lines("# T\n- [ ] x")[0], (1, "T".to_string()));
    }
}
