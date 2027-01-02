//! The notes page: the list, the editor and saving while typing.
use crate::app::{State, report};
use crate::notes::{self, Note};
use crate::{App, NoteRow, NoteStore, PreviewLine, Range, lang};
use chrono::Local;
use slint::{ComponentHandle, ModelRc, StyledText, Timer, TimerMode, VecModel, Weak};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

struct Notes {
    ui: Weak<App>,
    state: Rc<RefCell<State>>,
    /// The open note has edits that are not on disk yet.
    dirty: Cell<bool>,
    autosave: Timer,
    confirm: Timer,
}

fn row(n: &Note) -> NoteRow {
    let mut meta = n.updated_at.map(|t| format!("{}{} {}", lang::day_month(t.date()), lang::tr(",", "،"), t.format("%H:%M"))).unwrap_or_default();
    if !n.category.is_empty() {
        meta = format!("{}  ·  {meta}", n.category);
    }
    let title = if n.title.trim().is_empty() { lang::tr("Untitled", "بدون عنوان").into() } else { n.title.as_str().into() };
    NoteRow { id: n.id as i32, title, excerpt: n.excerpt().into(), meta: meta.into(), pinned: n.pinned }
}

impl Notes {
    fn refresh(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<NoteStore>();
        let all = report(notes::all(&self.state.borrow().conn)).unwrap_or_default();
        let query = store.get_query();
        let rows: Vec<NoteRow> = all.iter().filter(|n| n.matches(&query)).map(row).collect();
        store.set_rows(ModelRc::new(VecModel::from(rows)));
    }

    fn render(&self) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<NoteStore>();
        if !store.get_previewing() {
            return;
        }
        let lines: Vec<PreviewLine> = notes::preview_lines(&store.get_body())
            .into_iter()
            .map(|(level, text)| PreviewLine {
                level: level.into(),
                text: StyledText::from_markdown(&text).unwrap_or_else(|_| StyledText::from_plain_text(&text)),
            })
            .collect();
        store.set_preview(ModelRc::new(VecModel::from(lines)));
    }

    /// Writes pending edits of the open note to disk.
    fn flush(&self) {
        if !self.dirty.replace(false) {
            return;
        }
        self.autosave.stop();
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<NoteStore>();
        let note = Note {
            id: store.get_selected().into(),
            title: store.get_title().into(),
            description: store.get_description().into(),
            body: store.get_body().into(),
            category: store.get_category().into(),
            tags: store.get_tags().into(),
            ..Note::default()
        };
        if report(notes::save(&self.state.borrow().conn, &note, Local::now().naive_local())).is_none() {
            self.dirty.set(true);
            store.set_status(lang::tr("Not saved", "ما اتحفظتش").into());
            return;
        }
        store.set_status(lang::tr("Saved", "اتحفظت").into());
        self.refresh();
    }

    fn open(&self, id: i32) {
        self.flush();
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<NoteStore>();
        let Some(note) = report(notes::get(&self.state.borrow().conn, id.into())) else { return };
        store.set_title(note.title.as_str().into());
        store.set_description(note.description.as_str().into());
        store.set_body(note.body.as_str().into());
        store.set_category(note.category.as_str().into());
        store.set_tags(note.tags.as_str().into());
        store.set_pinned(note.pinned);
        store.set_status("".into());
        store.set_confirm_delete(false);
        store.set_previewing(false);
        store.set_selected(id);
    }

    /// Back to the list. A note left completely empty is not worth keeping.
    fn close(&self) {
        self.flush();
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<NoteStore>();
        let empty = [store.get_title(), store.get_description(), store.get_body(), store.get_category(), store.get_tags()]
            .iter()
            .all(|field| field.trim().is_empty());
        if empty {
            report(notes::delete(&self.state.borrow().conn, store.get_selected().into()));
        }
        store.set_selected(0);
        self.refresh();
    }

    fn edited(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        self.dirty.set(true);
        ui.global::<NoteStore>().set_status(lang::tr("Saving…", "بيحفظ…").into());
        self.render();
        let notes = self.clone();
        self.autosave.start(TimerMode::SingleShot, Duration::from_millis(600), move || notes.flush());
    }

    fn remove(self: &Rc<Self>) {
        let Some(ui) = self.ui.upgrade() else { return };
        let store = ui.global::<NoteStore>();
        if !store.get_confirm_delete() {
            store.set_confirm_delete(true);
            let weak = self.ui.clone();
            self.confirm.start(TimerMode::SingleShot, Duration::from_secs(3), move || {
                if let Some(ui) = weak.upgrade() {
                    ui.global::<NoteStore>().set_confirm_delete(false);
                }
            });
            return;
        }
        self.dirty.set(false);
        self.autosave.stop();
        if report(notes::delete(&self.state.borrow().conn, store.get_selected().into())).is_some() {
            store.set_selected(0);
            store.set_confirm_delete(false);
            self.refresh();
        }
    }
}

pub fn wire(ui: &App, state: &Rc<RefCell<State>>) {
    let notes = Rc::new(Notes {
        ui: ui.as_weak(),
        state: state.clone(),
        dirty: Cell::new(false),
        autosave: Timer::default(),
        confirm: Timer::default(),
    });
    let store = ui.global::<NoteStore>();
    macro_rules! on {
        ($callback:ident, |$n:ident $(, $arg:ident)*| $body:expr) => {{
            let $n = notes.clone();
            store.$callback(move |$($arg),*| $body);
        }};
    }
    on!(on_search, |n| n.refresh());
    on!(on_open, |n, id| n.open(id));
    on!(on_close, |n| n.close());
    on!(on_edited, |n| n.edited());
    on!(on_render, |n| n.render());
    on!(on_remove, |n| n.remove());
    on!(on_create, |n| {
        n.flush();
        let created = notes::create(&n.state.borrow().conn, Local::now().naive_local());
        if let (Some(id), Some(ui)) = (report(created), n.ui.upgrade()) {
            ui.global::<NoteStore>().set_query("".into());
            n.refresh();
            n.open(id as i32);
        }
    });
    on!(on_pin, |n| {
        n.flush();
        let Some(ui) = n.ui.upgrade() else { return };
        let store = ui.global::<NoteStore>();
        let pinned = notes::toggle_pin(&n.state.borrow().conn, store.get_selected().into());
        if report(pinned).is_some() {
            store.set_pinned(!store.get_pinned());
            n.refresh();
        }
    });
    on!(on_format, |n, action, anchor, cursor| {
        let Some(ui) = n.ui.upgrade() else { return Range::default() };
        let store = ui.global::<NoteStore>();
        let (text, start, end) =
            notes::format_selection(&store.get_body(), anchor.max(0) as usize, cursor.max(0) as usize, &action);
        store.set_body(text.into());
        n.edited();
        Range { start: start as i32, end: end as i32 }
    });
    notes.refresh();
}
