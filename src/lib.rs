slint::include_modules!();

pub mod clock;
pub mod database;
pub mod error;
pub mod geometry;
pub mod lang;
pub mod notes;
pub mod settings;
pub mod statistics;
pub mod tasks;
pub mod timer;
mod app;
mod notes_ui;
mod stats_ui;
mod music_ui;
#[cfg(target_os = "android")]
mod phone;

pub use app::{Phone, Session, run};
pub use error::{Error, Result};

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    let data = app.internal_data_path().expect("Android gives every app a data folder");
    slint::android::init(app.clone()).expect("cannot start the Android backend");
    if let Err(e) = run(&data.join("doit.db"), phone::Android(app)) {
        eprintln!("DOIT could not start: {e}");
    }
}
