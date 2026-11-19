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
    // Keep instrumentation at the generated command boundary, including commands
    // whose return values do not pass through read_command. Both export and drift
    // checks apply the same transformation.
    let generated = std::fs::read_to_string(&output)?;
    let import = "import { invoke as __TAURI_INVOKE, Channel } from \"@tauri-apps/api/core\";";
    if !generated.contains(import) {
        return Err("generated invoke import changed; update the diagnostics boundary".into());
    }
    let generated = generated.replace(import,
        "import { Channel } from \"@tauri-apps/api/core\";\nimport { measuredInvoke as __TAURI_INVOKE } from \"../invoke\";");
    std::fs::write(&output, generated)?;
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
