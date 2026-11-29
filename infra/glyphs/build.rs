use std::env;
use std::fs;
use std::path::{Path, PathBuf};

fn is_commit(value: &str) -> bool {
    matches!(value.len(), 40 | 64) && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

fn read_tracked(path: &Path) -> Option<String> {
    let text = fs::read_to_string(path).ok()?;
    println!("cargo:rerun-if-changed={}", path.display());
    Some(text.trim().to_owned())
}

fn git_dir(root: &Path) -> Option<PathBuf> {
    let dot_git = root.join(".git");
    if dot_git.is_dir() {
        return Some(dot_git);
    }
    let pointer = read_tracked(&dot_git)?;
    Some(root.join(pointer.strip_prefix("gitdir:")?.trim()))
}

fn checkout_commit(root: &Path) -> Option<String> {
    let git_dir = git_dir(root)?;
    let head = read_tracked(&git_dir.join("HEAD"))?;
    let Some(reference) = head.strip_prefix("ref:").map(str::trim) else {
        return Some(head);
    };
    let common = read_tracked(&git_dir.join("commondir"))
        .map_or_else(|| git_dir.clone(), |relative| git_dir.join(relative));
    println!("cargo:rerun-if-changed={}", common.join("refs").display());
    read_tracked(&common.join(reference)).or_else(|| {
        read_tracked(&common.join("packed-refs"))?
            .lines()
            .filter_map(|line| line.split_once(' '))
            .find_map(|(commit, name)| (name == reference).then(|| commit.to_owned()))
    })
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=GLYPHS_COMMIT");
    let commit = env::var("GLYPHS_COMMIT")
        .ok()
        .filter(|value| !value.is_empty())
        .or_else(|| {
            let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR")?);
            checkout_commit(&manifest.join("../.."))
        })
        .filter(|value| is_commit(value))
        .unwrap_or_else(|| "unknown".to_owned());
    println!("cargo:rustc-env=GLYPHS_BUILD_COMMIT={commit}");
}
