//! Connects the interface to the timer, the tasks and the database.
use crate::clock::Instant;
use crate::settings::Settings;
use crate::tasks::{self, Task};
use crate::timer::{self, Phase, Record, Timer};
use crate::{App, FocusStore, L, NoteStore, Prefs, Result, Shell, TaskItem, TaskStore, Theme, database, geometry, lang};
use chrono::Local;
use rusqlite::Connection;
use slint::{ComponentHandle, ModelRc, SharedString, Timer as UiTimer, TimerMode, VecModel};
use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

/// What the app needs from the device around it.
pub trait Phone {
    /// The language for whatever the phone writes by itself (notifications).
    fn set_language(&self, arabic: bool);
    fn keep_awake(&self, on: bool);
    /// The running session changed: arrange its end alarm and notification, or remove them.
    fn announce(&self, session: &Session);
    /// Runs a command of the music player and answers with its state (see `music_ui`).
    fn music(&self, command: &str, value: i32) -> String;
    /// Changes whenever the songs or what is playing do.
    fn music_stamp(&self) -> i32;
    /// Asks the user for songs to add.
    fn pick_songs(&self);
}

/// A running session in wall-clock milliseconds; both times are zero when nothing runs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    pub end_at: i64,
    pub started_at: i64,
    pub mode: String,
}

pub(crate) struct State {
    pub(crate) conn: Connection,
    settings: Settings,
    timer: Timer,
    /// The task removed last, while "undo" is still offered.
    removed: Option<Task>,
    awake: bool,
    /// What the phone was last told.
    announced: Session,
}

fn wall_ms() -> i64 {
    Local::now().timestamp_millis()
}

impl State {
    pub(crate) fn goal_min(&self) -> u32 {
        self.settings.goal_min
    }

    fn store_timer(&self) {
        report(timer::store_state(&self.conn, &self.timer.save_state(Instant::now(), wall_ms())));
    }

    /// Records a session that ended `ago`.
    fn log(&self, record: Option<Record>, ago: Duration) {
        if let Some(record) = record {
            let at = Local::now().naive_local() - chrono::Duration::from_std(ago).unwrap_or_default();
            report(timer::log(&self.conn, &record, at));
        }
    }
}

impl State {
    fn session(&self) -> Session {
        let t = &self.timer;
        if !t.running() {
            return Session::default();
        }
        let now = Instant::now();
        let mode = t.phase.name(&self.settings);
        if t.phase == Phase::Open {
            Session { started_at: wall_ms() - t.clock_secs(now) as i64 * 1000, mode, ..Session::default() }
        } else {
            Session { end_at: wall_ms() + t.remaining(now).as_millis() as i64, mode, ..Session::default() }
        }
    }

    /// Tells the phone about a change made by the user. The two clocks read a few milliseconds
    /// apart each time, so only a real difference counts.
    fn announce(&mut self, phone: &dyn Phone) {
        let session = self.session();
        let old = &self.announced;
        let same = old.mode == session.mode
            && (old.end_at - session.end_at).abs() < 1500
            && (old.started_at - session.started_at).abs() < 1500;
        if !same {
            phone.announce(&session);
            self.announced = session;
        }
    }
}

pub(crate) fn report<T>(result: Result<T>) -> Option<T> {
    result.map_err(|e| eprintln!("DOIT: {e}")).ok()
}

fn words(seconds: i64) -> String {
    let minutes = seconds / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} {}", lang::tr("min", "د")),
        (h, m) => format!("{h} {} {m} {}", lang::tr("h", "س"), lang::tr("min", "د")),
    }
}

fn show_timer(ui: &App, state: &mut State, phone: &dyn Phone) {
    let now = Instant::now();
    let t = &state.timer;
    let store = ui.global::<FocusStore>();
    let clock = t.clock_secs(now);
    store.set_minutes((clock / 60) as i32);
    store.set_seconds((clock % 60) as i32);
    store.set_progress(t.progress(now));
    store.set_arc(geometry::arc(t.progress(now)).into());
    store.set_phase(t.phase.index());
    store.set_running(t.running());
    store.set_paused(t.paused());
    store.set_open(t.phase == Phase::Open);
    store.set_can_extend(t.can_extend(now));
    let s = &state.settings;
    let names: Vec<SharedString> = (0..4).map(|i| Phase::from_index(i).name(s).into()).collect();
    store.set_phase_label(names[t.phase.index() as usize].clone());
    store.set_mode_names(ModelRc::new(VecModel::from(names)));
    store.set_length((t.phase.duration(s).as_secs() / 60) as i32);

    if state.awake != t.running() {
        state.awake = t.running();
        phone.keep_awake(state.awake);
    }
}

fn show_today(ui: &App, state: &State) {
    let seconds = report(timer::seconds_on(&state.conn, Local::now().naive_local())).unwrap_or(0);
    ui.global::<FocusStore>().set_today(words(seconds).into());
}

/// Puts the saved preferences on screen.
fn show_prefs(ui: &App, state: &State) {
    let s = &state.settings;
    let prefs = ui.global::<Prefs>();
    prefs.set_language(if s.arabic { 0 } else { 1 });
    prefs.set_dark(s.dark);
    prefs.set_goal_min(s.goal_min as i32);
    prefs.set_name_short(s.mode_names[0].as_str().into());
    prefs.set_name_long(s.mode_names[1].as_str().into());
    prefs.set_name_custom(s.mode_names[2].as_str().into());
    prefs.set_name_open(s.mode_names[3].as_str().into());
}

fn show_tasks(ui: &App, state: &State) {
    let list = report(tasks::all(&state.conn)).unwrap_or_default();
    let rows: Vec<TaskItem> = list
        .iter()
        .map(|t| TaskItem { id: t.id as i32, title: t.title.as_str().into(), done: t.done() })
        .collect();
    let store = ui.global::<TaskStore>();
    store.set_left(list.iter().filter(|t| !t.done()).count() as i32);
    store.set_items(ModelRc::new(VecModel::from(rows)));
}

pub fn run(path: &Path, phone: impl Phone + 'static) -> std::result::Result<(), Box<dyn std::error::Error>> {
    let conn = database::open(path)?;
    let settings = Settings::load(&conn)?;
    lang::set_arabic(settings.arabic);
    let (timer, finished) = match timer::load_state(&conn) {
        Some(stored) => Timer::restore(&stored, &settings, Instant::now(), wall_ms()),
        None => (Timer::new(&settings), None),
    };
    let ui = App::new()?;
    let state = Rc::new(RefCell::new(State { conn, settings, timer, removed: None, awake: false, announced: Session::default() }));
    let phone: Rc<dyn Phone> = Rc::new(phone);
    ui.global::<L>().set_rtl(lang::arabic());
    phone.set_language(lang::arabic());
    ui.global::<Shell>().on_liquid(|level, wave| geometry::liquid(level, wave, [0.0; 3]).into());
    ui.global::<Theme>().set_mix(if state.borrow().settings.dark { 1.0 } else { 0.0 });
    if let Some((record, ago)) = finished {
        let s = state.borrow();
        s.log(Some(record), ago);
        s.store_timer();
        ui.global::<FocusStore>().set_finished(true);
    }

    // Every callback borrows the shared state, then redraws what it changed.
    macro_rules! on {
        ($global:ident, $callback:ident, |$ui:ident, $s:ident $(, $arg:ident)*| $body:block) => {{
            let (weak, state, phone) = (ui.as_weak(), state.clone(), phone.clone());
            ui.global::<$global>().$callback(move |$($arg),*| {
                let Some($ui) = weak.upgrade() else { return };
                let mut $s = state.borrow_mut();
                $body
                $s.announce(phone.as_ref());
                show_timer(&$ui, &mut $s, phone.as_ref());
            });
        }};
    }

    on!(FocusStore, on_toggle, |ui, s| {
        s.timer.toggle(Instant::now());
        ui.global::<FocusStore>().set_finished(false);
        s.store_timer();
    });
    on!(FocusStore, on_reset, |ui, s| {
        let st = &mut *s;
        let record = st.timer.reset(&st.settings, Instant::now());
        st.log(record, Duration::ZERO);
        st.store_timer();
        show_today(&ui, st);
    });
    on!(FocusStore, on_select, |ui, s, index| {
        let st = &mut *s;
        let record = st.timer.select(Phase::from_index(index), &st.settings, Instant::now());
        st.log(record, Duration::ZERO);
        st.store_timer();
        ui.global::<FocusStore>().set_finished(false);
        show_today(&ui, st);
    });
    on!(FocusStore, on_extend, |ui, s| {
        let _ = &ui;
        s.timer.extend(Instant::now());
        s.store_timer();
    });
    on!(FocusStore, on_adjust, |ui, s, delta| {
        let _ = &ui;
        let st = &mut *s;
        let field = match st.timer.phase {
            Phase::Long => &mut st.settings.long_min,
            Phase::Custom => &mut st.settings.custom_min,
            Phase::Open => return,
            _ => &mut st.settings.short_min,
        };
        // Single minutes at the bottom, fives from there up.
        let step = if *field <= 5 && delta < 0 || *field < 5 { 1 } else { 5 };
        *field = field.saturating_add_signed(delta * step).max(1);
        st.settings = st.settings.clone().clamped();
        st.timer.apply_settings(&st.settings);
        report(st.settings.save(&st.conn));
        st.store_timer();
    });
    on!(TaskStore, on_add, |ui, s, title| {
        let task = Task { title: title.into(), priority: 1, ..Task::default() };
        if !task.title.trim().is_empty() {
            report(tasks::save(&s.conn, &task, Local::now().naive_local()));
            show_tasks(&ui, &s);
        }
    });
    on!(TaskStore, on_toggle, |ui, s, id| {
        report(tasks::toggle(&s.conn, id.into(), Local::now().naive_local()));
        show_tasks(&ui, &s);
    });
    on!(TaskStore, on_remove, |ui, s, id| {
        s.removed = report(tasks::get(&s.conn, id.into()));
        report(tasks::delete(&s.conn, id.into()));
        ui.global::<TaskStore>().set_can_undo(s.removed.is_some());
        show_tasks(&ui, &s);
    });
    on!(TaskStore, on_undo, |ui, s| {
        if let Some(task) = s.removed.take() {
            report(tasks::restore(&s.conn, &task, Local::now().naive_local()));
        }
        ui.global::<TaskStore>().set_can_undo(false);
        show_tasks(&ui, &s);
    });
    on!(TaskStore, on_forget, |ui, s| {
        s.removed = None;
        ui.global::<TaskStore>().set_can_undo(false);
    });
    on!(Prefs, on_toggle_theme, |ui, s| {
        s.settings.dark = !s.settings.dark;
        report(s.settings.save(&s.conn));
        ui.global::<Theme>().set_mix(if s.settings.dark { 1.0 } else { 0.0 });
        show_prefs(&ui, &s);
    });
    let words_for = phone.clone();
    on!(Prefs, on_set_language, |ui, s, index| {
        s.settings.arabic = index == 0;
        report(s.settings.save(&s.conn));
        lang::set_arabic(s.settings.arabic);
        ui.global::<L>().set_rtl(s.settings.arabic);
        words_for.set_language(s.settings.arabic);
        // forget what the phone was told, so the notification is written again
        s.announced = Session::default();
        show_prefs(&ui, &s);
        show_today(&ui, &s);
        // the list of notes carries words of its own; it reads the state, so ask for it later
        let weak = ui.as_weak();
        UiTimer::single_shot(Duration::ZERO, move || {
            if let Some(ui) = weak.upgrade() {
                ui.global::<NoteStore>().invoke_search();
            }
        });
    });
    on!(Prefs, on_goal_step, |ui, s, delta| {
        s.settings.goal_min = s.settings.goal_min.saturating_add_signed(delta * 15);
        s.settings = s.settings.clone().clamped();
        report(s.settings.save(&s.conn));
        show_prefs(&ui, &s);
    });
    on!(Prefs, on_rename, |ui, s, index, name| {
        let _ = &ui;
        // not shown back to the field being typed in: trimming would eat the space between words
        if let Some(slot) = usize::try_from(index).ok().and_then(|i| s.settings.mode_names.get_mut(i)) {
            *slot = name.as_str().into();
            s.settings = s.settings.clone().clamped();
            report(s.settings.save(&s.conn));
        }
    });
    on!(Prefs, on_clear_log, |ui, s| {
        report(timer::clear_history(&s.conn));
        show_today(&ui, &s);
    });

    // Whatever the phone remembers from last time is replaced by how things are now.
    {
        let mut s = state.borrow_mut();
        s.announced = s.session();
        phone.announce(&s.announced);
    }
    show_timer(&ui, &mut state.borrow_mut(), phone.as_ref());
    show_today(&ui, &state.borrow());
    show_tasks(&ui, &state.borrow());
    show_prefs(&ui, &state.borrow());

    crate::notes_ui::wire(&ui, &state);
    crate::stats_ui::wire(&ui, &state);
    let _music = crate::music_ui::wire(&ui, &phone);

    // Four looks a second keep the seconds honest without costing anything.
    let tick = UiTimer::default();
    let (weak, shared) = (ui.as_weak(), state.clone());
    let around = phone.clone();
    tick.start(TimerMode::Repeated, Duration::from_millis(250), move || {
        let Some(ui) = weak.upgrade() else { return };
        let mut s = shared.borrow_mut();
        if !s.timer.running() {
            return;
        }
        let now = Instant::now();
        let st = &mut *s;
        let ago = st.timer.overdue(now);
        if let Some(record) = st.timer.poll(&st.settings, now) {
            st.log(Some(record), ago);
            st.store_timer();
            // the alarm is ringing about now: leave it be rather than cancel it
            st.announced = Session::default();
            ui.global::<FocusStore>().set_finished(true);
            show_today(&ui, st);
            crate::stats_ui::show(&ui, st);
        }
        show_timer(&ui, st, around.as_ref());
    });

    ui.run()?;
    Ok(())
}
