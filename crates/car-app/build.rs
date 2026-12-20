//! Offline builds can opt into a reviewed local profile. Never bundle an arbitrary file from the workspace.
use std::{env, fs, path::PathBuf};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-env-changed=CARINSIGHT_STARTER_PROFILE");
    let path = match env::var("CARINSIGHT_STARTER_PROFILE") {
        Ok(path) if !path.is_empty() => PathBuf::from(path),
        _ => PathBuf::from("../../profiles/starter.json"),
    }
    .canonicalize()?;
    if path.extension().and_then(|e| e.to_str()) != Some("json")
        || fs::metadata(&path)?.len() > 256 * 1024
    {
        return Err("expected a JSON profile up to 256 KiB".into());
    }
    let source = path
        .to_str()
        .filter(|v| !v.contains(['\n', '\r']))
        .ok_or("invalid starter path")?;
    println!("cargo:rerun-if-changed={source}");
    println!("cargo:rustc-env=CARINSIGHT_BUNDLED_PROFILE={source}");
    Ok(())
}
