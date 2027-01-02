/// The phone interface in a desktop window, for development.
fn main() {
    let path = std::env::var_os("DOIT_DB").map_or_else(|| std::env::temp_dir().join("doit-preview.db"), Into::into);
    if let Err(e) = doit::run(&path, Desktop::default()) {
        eprintln!("{e}");
    }
}

/// A computer has nothing to keep awake or wake up.
#[derive(Default)]
struct Desktop {
    /// Stand-in player so the music page can be worked on: playing, current song.
    music: std::cell::Cell<(bool, i32)>,
}

impl doit::Phone for Desktop {
    fn set_language(&self, _: bool) {}
    fn keep_awake(&self, _: bool) {}
    fn announce(&self, _: &doit::Session) {}
    fn music(&self, command: &str, value: i32) -> String {
        let (mut playing, mut current) = self.music.get();
        match command {
            "play" => (playing, current) = (true, value),
            "toggle" => (playing, current) = (!playing, current.max(0)),
            _ => {}
        }
        self.music.set((playing, current));
        format!("{}\t{current}\t0\t60\nRain\t0\nTime to Think\t0\nأغنية من عندي باسم طويل جدا علشان نشوف القص\t1", i32::from(playing))
    }
    fn music_stamp(&self) -> i32 {
        0
    }
    fn pick_songs(&self) {}
}
