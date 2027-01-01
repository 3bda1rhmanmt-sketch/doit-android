//! User preferences, stored as key/value pairs.
use crate::Result;
use rusqlite::{Connection, params};
use std::collections::HashMap;

const MODE_KEYS: [&str; 4] = ["name_short", "name_long", "name_custom", "name_open"];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub name: String,
    pub dark: bool,
    pub short_min: u32,
    pub long_min: u32,
    pub custom_min: u32,
    pub goal_min: u32,
    pub volume: u32,
    pub chime: bool,
    pub ambient_motion: bool,
    /// Whether the liquid in the dial moves with the music.
    pub viz_on: bool,
    pub arabic: bool,
    /// Closing the window keeps DOIT running so reminders still arrive.
    pub close_to_tray: bool,
    /// Background music plays only while a focus timer runs.
    pub music_with_timer: bool,
    /// A soft tick when a control is pressed.
    pub click_sounds: bool,
    /// Replays the same song instead of moving on to the next one.
    pub repeat_one: bool,
    /// The user's names for the short, long, custom and open modes; empty means the usual one.
    pub mode_names: [String; 4],
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            name: String::new(),
            dark: true,
            short_min: 25,
            long_min: 50,
            custom_min: 45,
            goal_min: 120,
            volume: 50,
            chime: true,
            ambient_motion: true,
            viz_on: false,
            arabic: true,
            close_to_tray: true,
            music_with_timer: false,
            click_sounds: true,
            repeat_one: false,
            mode_names: Default::default(),
        }
    }
}

impl Settings {
    /// Keeps every value inside the range the interface offers.
    pub fn clamped(mut self) -> Self {
        self.short_min = self.short_min.clamp(1, 180);
        self.long_min = self.long_min.clamp(1, 180);
        self.custom_min = self.custom_min.clamp(1, 600);
        self.goal_min = self.goal_min.clamp(30, 720);
        self.volume = self.volume.min(100);
        for name in &mut self.mode_names {
            *name = name.trim().chars().take(20).collect();
        }
        self
    }

    pub fn load(conn: &Connection) -> Result<Self> {
        let map: HashMap<String, String> = conn
            .prepare("SELECT key,value FROM settings")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?;
        let d = Self::default();
        let num = |k: &str, d: u32| map.get(k).and_then(|v| v.parse().ok()).unwrap_or(d);
        let flag = |k: &str, d: bool| map.get(k).map_or(d, |v| v == "1");
        Ok(Self {
            name: map.get("name").cloned().unwrap_or_default(),
            dark: flag("dark", d.dark),
            short_min: num("short_focus_min", d.short_min),
            long_min: num("long_focus_min", d.long_min),
            custom_min: num("custom_min", d.custom_min),
            goal_min: num("goal_min", d.goal_min),
            volume: num("volume", d.volume),
            chime: flag("chime", d.chime),
            ambient_motion: flag("ambient_motion", d.ambient_motion),
            viz_on: flag("viz_on", d.viz_on),
            arabic: map.get("language").map_or(d.arabic, |v| v == "ar"),
            close_to_tray: flag("close_to_tray", d.close_to_tray),
            music_with_timer: flag("music_with_timer", d.music_with_timer),
            click_sounds: flag("click_sounds", d.click_sounds),
            repeat_one: flag("repeat_one", d.repeat_one),
            mode_names: MODE_KEYS.map(|k| map.get(k).cloned().unwrap_or_default()),
        }
        .clamped())
    }

    pub fn save(&self, conn: &Connection) -> Result<()> {
        let b = |v: bool| if v { "1" } else { "0" }.to_string();
        let pairs = [
            ("name", self.name.clone()),
            ("dark", b(self.dark)),
            ("short_focus_min", self.short_min.to_string()),
            ("long_focus_min", self.long_min.to_string()),
            ("custom_min", self.custom_min.to_string()),
            ("goal_min", self.goal_min.to_string()),
            ("volume", self.volume.to_string()),
            ("chime", b(self.chime)),
            ("ambient_motion", b(self.ambient_motion)),
            ("viz_on", b(self.viz_on)),
            ("language", if self.arabic { "ar" } else { "en" }.to_string()),
            ("close_to_tray", b(self.close_to_tray)),
            ("music_with_timer", b(self.music_with_timer)),
            ("click_sounds", b(self.click_sounds)),
            ("repeat_one", b(self.repeat_one)),
            (MODE_KEYS[0], self.mode_names[0].clone()),
            (MODE_KEYS[1], self.mode_names[1].clone()),
            (MODE_KEYS[2], self.mode_names[2].clone()),
            (MODE_KEYS[3], self.mode_names[3].clone()),
        ];
        let mut stmt = conn.prepare_cached(
            "INSERT INTO settings(key,value) VALUES(?1,?2) ON CONFLICT(key) DO UPDATE SET value=?2",
        )?;
        for (key, value) in pairs {
            stmt.execute(params![key, value])?;
        }
        Ok(())
    }
}
