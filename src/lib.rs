slint::include_modules!();

pub fn run() -> Result<(), slint::PlatformError> {
    AppWindow::new()?.run()
}

#[cfg(target_os = "android")]
#[unsafe(no_mangle)]
fn android_main(app: slint::android::AndroidApp) {
    slint::android::init(app).expect("the Android backend starts once");
    run().expect("the window runs");
}
