fn main() {
    if let Err(error) = hotkey_desktop::run() {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
