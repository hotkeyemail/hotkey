use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

const MINIMUM_DEPLOYMENT_MAJOR: u32 = 12;

fn main() {
    println!("cargo:rustc-check-cfg=cfg(apple_native)");
    println!("cargo:rerun-if-changed=swift/Bridge.swift");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=SDKROOT");
    println!("cargo:rerun-if-env-changed=DEVELOPER_DIR");
    println!("cargo:rerun-if-env-changed=MACOSX_DEPLOYMENT_TARGET");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("macos") {
        return;
    }
    let Some(sdk) = sdk_path() else {
        println!("cargo:warning=hotkey-ai-apple: no macOS SDK found, building the stub");
        return;
    };
    if !sdk
        .join("System/Library/Frameworks/FoundationModels.framework")
        .exists()
    {
        println!(
            "cargo:warning=hotkey-ai-apple: the SDK has no FoundationModels, building the stub"
        );
        return;
    }
    compile_swift(&sdk);
    println!("cargo:rustc-cfg=apple_native");
}

fn sdk_path() -> Option<PathBuf> {
    if let Ok(root) = env::var("SDKROOT")
        && !root.is_empty()
    {
        return Some(PathBuf::from(root));
    }
    let output = Command::new("xcrun")
        .args(["--sdk", "macosx", "--show-sdk-path"])
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| PathBuf::from(String::from_utf8_lossy(&output.stdout).trim()))
}

fn swift_triple() -> String {
    let arch = match env::var("CARGO_CFG_TARGET_ARCH").as_deref() {
        Ok("aarch64") => "arm64",
        Ok("x86_64") => "x86_64",
        other => panic!("unsupported macOS architecture: {other:?}"),
    };
    let requested = env::var("MACOSX_DEPLOYMENT_TARGET").unwrap_or_default();
    let major = requested
        .split('.')
        .next()
        .and_then(|major| major.parse::<u32>().ok())
        .unwrap_or(0);
    let target = if major >= MINIMUM_DEPLOYMENT_MAJOR {
        requested
    } else {
        format!("{MINIMUM_DEPLOYMENT_MAJOR}.0")
    };
    format!("{arch}-apple-macosx{target}")
}

fn compile_swift(sdk: &Path) {
    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    let library = out_dir.join("libhotkey_ai_apple.a");
    let status = Command::new("xcrun")
        .args(["--sdk", "macosx", "swiftc"])
        .args(["-emit-library", "-static", "-parse-as-library", "-O"])
        .args(["-module-name", "HotkeyAiApple"])
        .args(["-target", &swift_triple()])
        .arg("-sdk")
        .arg(sdk)
        .arg("-o")
        .arg(&library)
        .arg("swift/Bridge.swift")
        .status()
        .expect("xcrun swiftc could not be started");
    assert!(
        status.success(),
        "swiftc failed to compile swift/Bridge.swift"
    );

    println!("cargo:rustc-link-search=native={}", out_dir.display());
    println!("cargo:rustc-link-lib=static=hotkey_ai_apple");
    println!(
        "cargo:rustc-link-search=native={}",
        sdk.join("usr/lib/swift").display()
    );
    if let Some(toolchain) = toolchain_library() {
        println!("cargo:rustc-link-search=native={}", toolchain.display());
    }
}

fn toolchain_library() -> Option<PathBuf> {
    let output = Command::new("xcrun")
        .args(["--find", "swiftc"])
        .output()
        .ok()?;
    let swiftc = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    let usr = swiftc.parent()?.parent()?;
    Some(usr.join("lib/swift/macosx"))
}
