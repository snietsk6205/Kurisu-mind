//! Downloads with curl. It comes with every CachyOS install, shows its own progress and
//! carries on where it stopped if the connection drops.

use anyhow::{Result, bail};
use std::path::Path;
use std::process::Command;

/// One file, checked against its SHA-256 so a broken or swapped download is never used.
pub fn file(url: &str, to: &Path, sha: &str) -> Result<()> {
    if to.exists() {
        return Ok(());
    }
    std::fs::create_dir_all(to.parent().unwrap())?;
    let part = to.with_added_extension("part");
    let ok = Command::new("curl").args(["-fL", "-C", "-", "--retry", "5", "--progress-bar", "-o"]).arg(&part).arg(url).status()?.success();
    if !ok {
        bail!("the download stopped. Run the same command again to carry on where it left off");
    }
    let out = Command::new("sha256sum").arg(&part).output()?;
    if !String::from_utf8_lossy(&out.stdout).starts_with(sha) {
        std::fs::remove_file(&part)?;
        bail!("{} came down damaged and was deleted. Run the same command again", to.display());
    }
    Ok(std::fs::rename(part, to)?)
}

/// A small page or feed, or nothing if she's offline.
pub fn page(url: &str) -> Option<String> {
    let out = Command::new("curl").args(["-fsSL", "--max-time", "20", "-A", "curl", url]).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}
