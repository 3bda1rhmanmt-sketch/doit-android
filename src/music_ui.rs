//! The music page. The songs and the player live on the phone's side; this shows them.
use crate::{App, MusicStore, Phone, Track};
use slint::{ComponentHandle, ModelRc, Timer, TimerMode, VecModel};
use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

/// Shows the answer to a music command: a line of state, then a line per song.
fn show(ui: &App, answer: &str) {
    let mut lines = answer.lines();
    let head: Vec<i32> = lines.next().unwrap_or_default().split('\t').filter_map(|v| v.parse().ok()).collect();
    let [playing, current, repeat, volume] = head[..] else { return };
    let tracks: Vec<Track> = lines
        .filter_map(|line| line.split_once('\t'))
        .map(|(name, removable)| Track { name: name.into(), removable: removable == "1" })
        .collect();
    let store = ui.global::<MusicStore>();
    store.set_title(usize::try_from(current).ok().and_then(|i| tracks.get(i)).map_or_else(Default::default, |t| t.name.clone()));
    store.set_playing(playing == 1);
    store.set_current(current);
    store.set_repeat(repeat == 1);
    store.set_volume(volume);
    store.set_tracks(ModelRc::new(VecModel::from(tracks)));
}

/// The returned timer has to live as long as the window.
pub(crate) fn wire(ui: &App, phone: &Rc<dyn Phone>) -> Timer {
    let (weak, around) = (ui.as_weak(), phone.clone());
    ui.global::<MusicStore>().on_run(move |command, value| {
        if let Some(ui) = weak.upgrade() {
            show(&ui, &around.music(&command, value));
        }
    });
    let around = phone.clone();
    ui.global::<MusicStore>().on_add(move || around.pick_songs());
    show(ui, &phone.music("", 0));

    // Songs change by themselves and from the notification: look now and then.
    let seen = Cell::new(phone.music_stamp());
    let (weak, around) = (ui.as_weak(), phone.clone());
    let timer = Timer::default();
    timer.start(TimerMode::Repeated, Duration::from_millis(500), move || {
        let stamp = around.music_stamp();
        if stamp != seen.replace(stamp) {
            if let Some(ui) = weak.upgrade() {
                show(&ui, &around.music("", 0));
            }
        }
    });
    timer
}
