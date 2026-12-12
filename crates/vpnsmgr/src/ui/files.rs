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
    write(&path, data).map_err(|e| format!("Couldn't save {}: {e}", path.display()))?;
    Ok(Some(path))
}

/// Whether a file holds a private key, judged by its extension.
fn is_private(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["key", "p12", "pfx", "pem"].contains(&e.to_ascii_lowercase().as_str()))
}

/// Writes `data`; private keys are readable by the owner only.
pub fn write(path: &Path, data: &[u8]) -> std::io::Result<()> {
    #[cfg(unix)]
    if is_private(path) {
        use std::io::Write;
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(path)?;
        // `mode` only applies to new files.
        f.set_permissions(std::fs::Permissions::from_mode(0o600))?;
        return f.write_all(data);
    }
    #[cfg(not(unix))]
    let _ = is_private(path);
    std::fs::write(path, data)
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

    #[cfg(unix)]
    #[std::prelude::v1::test]
    fn private_keys_are_written_for_the_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        for (name, mode) in [("server.key", 0o600), ("a.p12", 0o600), ("a.cer", 0o644)] {
            let p = d.path().join(name);
            write(&p, b"x").unwrap();
            let got = std::fs::metadata(&p).unwrap().permissions().mode() & 0o777;
            assert_eq!(got & !0o022, mode & !0o022, "{name}: {got:o}");
            if mode == 0o600 {
                assert_eq!(got, 0o600, "{name}");
            }
        }
        // Overwriting an existing, readable file also narrows it.
        let p = d.path().join("old.key");
        std::fs::write(&p, "x").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        write(&p, b"y").unwrap();
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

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
