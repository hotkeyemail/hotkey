use std::{error::Error, path::PathBuf};

fn export() -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let destination = root.join("../src/lib/tauri/generated/bindings.ts");
    let check = std::env::args().any(|arg| arg == "--check");
    let output = if check {
        root.join("../../../target/bindings.check.ts")
    } else {
        destination.clone()
    };
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    hotkey_desktop::bindings().export(specta_typescript::Typescript::default(), &output)?;
    if check {
        let generated = std::fs::read(&output)?;
        std::fs::remove_file(output)?;
        if generated != std::fs::read(destination)? {
            return Err("bindings are stale; run bun run bindings in apps/desktop".into());
        }
    }
    Ok(())
}

fn main() {
    if export().is_err() {
        eprintln!("binding export failed or bindings are stale; regenerate and retry");
        std::process::exit(1);
    }
}
