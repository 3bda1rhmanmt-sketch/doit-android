/// The phone interface in a desktop window, for development.
fn main() {
    let path = std::env::var_os("DOIT_DB").map_or_else(|| std::env::temp_dir().join("doit-preview.db"), Into::into);
    if let Err(e) = doit::run(&path, Desktop) {
        eprintln!("{e}");
    }
}

/// A computer has nothing to keep awake or wake up.
struct Desktop;

impl doit::Phone for Desktop {
    fn keep_awake(&self, _: bool) {}
    fn show_keyboard(&self) {}
    fn announce(&self, _: &doit::Session) {}
}
