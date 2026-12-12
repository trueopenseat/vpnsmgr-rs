//! Saving files the user asked for.

use gpui_kit::*;
use std::path::{Path, PathBuf};

/// Asks where to save `data` and writes it. `Ok(None)` when the user
/// cancels. Where no file chooser is available (a Linux desktop without
/// xdg-desktop-portal), saves into `dir` under a name not yet taken.
pub async fn save(
    cx: &mut AsyncApp,
    dir: &Path,
    name: &str,
    data: &[u8],
) -> Result<Option<PathBuf>, String> {
    let rx = cx.update(|cx| cx.prompt_for_new_path(dir, Some(name)));
    let path = match rx.await {
        Ok(Ok(Some(p))) => p,
        Ok(Ok(None)) => return Ok(None),
        _ => {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
            free_path(dir, name)
        }
    };
    std::fs::write(&path, data).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
    Ok(Some(path))
}

/// `dir/name`, or `dir/stem (n).ext` with the first `n` not taken.
pub fn free_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let p = Path::new(name);
    let stem = p.file_stem().map_or(name.into(), |s| s.to_string_lossy());
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (1..)
        .map(|n| dir.join(format!("{stem} ({n}){ext}")))
        .find(|p| !p.exists())
        .unwrap()
}

/// Where downloads go by default.
pub fn downloads_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|u| u.download_dir().map(Path::to_path_buf))
        .or_else(|| directories::UserDirs::new().map(|u| u.home_dir().to_path_buf()))
        .unwrap_or_else(std::env::temp_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[std::prelude::v1::test]
    fn free_path_skips_taken_names() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(free_path(d.path(), "a.cer"), d.path().join("a.cer"));
        std::fs::write(d.path().join("a.cer"), "").unwrap();
        std::fs::write(d.path().join("a (1).cer"), "").unwrap();
        assert_eq!(free_path(d.path(), "a.cer"), d.path().join("a (2).cer"));
        std::fs::write(d.path().join("log"), "").unwrap();
        assert_eq!(free_path(d.path(), "log"), d.path().join("log (1)"));
    }
}
