/// The phone interface in a desktop window, for development.
fn main() {
    let path = std::env::var_os("DOIT_DB").map_or_else(|| std::env::temp_dir().join("doit-preview.db"), Into::into);
    if let Err(e) = doit::run(&path, |_| {}) {
        eprintln!("{e}");
    }
}
