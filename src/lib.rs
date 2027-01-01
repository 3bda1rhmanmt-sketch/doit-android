slint::include_modules!();

pub mod clock;
pub mod database;
pub mod error;
pub mod geometry;
pub mod lang;
pub mod settings;
pub mod tasks;
pub mod timer;
mod app;

pub use app::run;
pub use error::{Error, Result};

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    use slint::android::android_activity::WindowManagerFlags;
    let data = app.internal_data_path().expect("Android gives every app a data folder");
    slint::android::init(app.clone()).expect("cannot start the Android backend");
    let keep_awake = move |on: bool| {
        let flag = WindowManagerFlags::KEEP_SCREEN_ON;
        let (add, remove) = if on { (flag, WindowManagerFlags::empty()) } else { (WindowManagerFlags::empty(), flag) };
        app.set_window_flags(add, remove);
    };
    if let Err(e) = run(&data.join("doit.db"), keep_awake) {
        eprintln!("DOIT could not start: {e}");
    }
}
