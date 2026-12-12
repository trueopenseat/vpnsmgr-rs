//! Reading SoftEther's `hamcore.se2` resource archive, from which the official
//! manager takes the WinPcap installer it runs.
//!
//! Layout (big-endian): `HamCore`, file count, then per file the name length
//! (including a final NUL that is not stored), the name, the original size,
//! the compressed size and the offset; each file is zlib-compressed.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// The installer's name inside the archive (`|winpcap_installer.exe` in the
/// official manager).
pub const WINPCAP_INSTALLER: &str = "winpcap_installer.exe";

struct Entry {
    name: String,
    size: usize,
    packed: usize,
    offset: usize,
}

fn entries(data: &[u8]) -> Result<Vec<Entry>, String> {
    let bad = || "The file is not a SoftEther hamcore.se2 archive.".to_string();
    if data.get(..7) != Some(b"HamCore") {
        return Err(bad());
    }
    let mut p = 7;
    let u32_at = |p: &mut usize| -> Result<usize, String> {
        let b = data.get(*p..*p + 4).ok_or_else(bad)?;
        *p += 4;
        Ok(u32::from_be_bytes(b.try_into().unwrap()) as usize)
    };
    let n = u32_at(&mut p)?;
    let mut out = Vec::with_capacity(n.min(10_000));
    for _ in 0..n {
        let len = u32_at(&mut p)?.saturating_sub(1);
        let name = data.get(p..p + len).ok_or_else(bad)?;
        p += len;
        let name = String::from_utf8_lossy(name).into_owned();
        let size = u32_at(&mut p)?;
        let packed = u32_at(&mut p)?;
        let offset = u32_at(&mut p)?;
        out.push(Entry {
            name,
            size,
            packed,
            offset,
        });
    }
    Ok(out)
}

/// The file `name` (compared without case) from the archive bytes `data`.
pub fn read(data: &[u8], name: &str) -> Result<Option<Vec<u8>>, String> {
    let name = name.trim_start_matches('|');
    let Some(e) = entries(data)?
        .into_iter()
        .find(|e| e.name.eq_ignore_ascii_case(name))
    else {
        return Ok(None);
    };
    let packed = data
        .get(e.offset..e.offset + e.packed)
        .ok_or("The archive is cut short.")?;
    let mut out = Vec::with_capacity(e.size);
    flate2::read::ZlibDecoder::new(packed)
        .read_to_end(&mut out)
        .map_err(|e| format!("The archive is damaged: {e}"))?;
    if out.len() != e.size {
        return Err("The archive is damaged: wrong size.".into());
    }
    Ok(Some(out))
}

/// Where SoftEther programs keep their `hamcore.se2` on this computer: the
/// installation folders of the server, bridge and official manager.
pub fn candidates() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Some(pf) = std::env::var_os(var) {
                let pf = PathBuf::from(pf);
                for d in [
                    "SoftEther VPN Server",
                    "SoftEther VPN Server Manager",
                    "SoftEther VPN Bridge",
                    "SoftEther VPN Server Developer Edition",
                    "SoftEther VPN Server Manager Developer Edition",
                    "SoftEther VPN Bridge Developer Edition",
                    "PacketiX VPN Server 4.0",
                    "PacketiX VPN Server Manager 4.0",
                    "PacketiX VPN Bridge 4.0",
                ] {
                    dirs.push(pf.join(d));
                }
            }
        }
    }
    if let Some(d) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        dirs.push(d);
    }
    let mut out: Vec<PathBuf> = dirs.into_iter().map(|d| d.join("hamcore.se2")).collect();
    out.dedup();
    out
}

/// The WinPcap installer from the first installed `hamcore.se2` that has it.
pub fn find_winpcap_installer(paths: &[PathBuf]) -> Option<(PathBuf, Vec<u8>)> {
    paths.iter().find_map(|p| {
        let data = std::fs::read(p).ok()?;
        let exe = read(&data, WINPCAP_INSTALLER).ok()??;
        Some((p.clone(), exe))
    })
}

/// Writes `files` as a `hamcore.se2` archive, as SoftEther's
/// `hamcorebuilder` does (the format [`read`] reads).
pub fn write(files: &[(&str, &[u8])]) -> Vec<u8> {
    let packed: Vec<Vec<u8>> = files
        .iter()
        .map(|(_, d)| {
            let mut z = flate2::write::ZlibEncoder::new(Vec::new(), Default::default());
            z.write_all(d).expect("writing to memory");
            z.finish().expect("writing to memory")
        })
        .collect();
    let header: usize = 11 + files.iter().map(|(n, _)| 16 + n.len()).sum::<usize>();
    let mut out = b"HamCore".to_vec();
    out.extend((files.len() as u32).to_be_bytes());
    let mut offset = header;
    for ((name, data), z) in files.iter().zip(&packed) {
        out.extend((name.len() as u32 + 1).to_be_bytes());
        out.extend(name.as_bytes());
        out.extend((data.len() as u32).to_be_bytes());
        out.extend((z.len() as u32).to_be_bytes());
        out.extend((offset as u32).to_be_bytes());
        offset += z.len();
    }
    for z in packed {
        out.extend(z);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build(files: &[(&str, &[u8])]) -> Vec<u8> {
        write(files)
    }

    #[test]
    fn files_come_out_of_the_archive() {
        let a = build(&[
            ("strtable_en.stb", b"HELLO\tWorld"),
            ("winpcap_installer.exe", b"MZ\x90\x00installer"),
        ]);
        assert_eq!(
            read(&a, "|WinPcap_Installer.exe").unwrap().unwrap(),
            b"MZ\x90\x00installer"
        );
        assert_eq!(read(&a, "missing.txt").unwrap(), None);
        assert!(read(b"NotHamCore", "x").is_err());
        assert!(read(&a[..a.len() - 3], "winpcap_installer.exe").is_err());
    }

    #[test]
    fn the_installer_is_found_in_the_first_archive_that_has_it() {
        let dir = tempfile::tempdir().unwrap();
        let without = dir.path().join("a.se2");
        let with = dir.path().join("b.se2");
        std::fs::write(&without, build(&[("x.txt", b"x")])).unwrap();
        std::fs::write(&with, build(&[(WINPCAP_INSTALLER, b"MZ")])).unwrap();
        let missing = dir.path().join("none.se2");
        let (p, exe) = find_winpcap_installer(&[missing, without, with.clone()]).unwrap();
        assert_eq!((p, exe), (with, b"MZ".to_vec()));
    }

    /// A real archive, from an official SoftEther download or SoftEther's
    /// `hamcorebuilder` over `src/bin/hamcore`: `VPNSMGR_TEST_HAMCORE=<hamcore.se2>`,
    /// and optionally `VPNSMGR_TEST_WINPCAP=<the .exe from src/bin/hamcore>` to
    /// compare byte for byte.
    #[test]
    #[ignore]
    fn the_real_archive_gives_the_shipped_installer() {
        let ham = std::env::var("VPNSMGR_TEST_HAMCORE").unwrap();
        let (_, got) = find_winpcap_installer(&[ham.into()]).unwrap();
        match std::env::var("VPNSMGR_TEST_WINPCAP") {
            Ok(exe) => assert_eq!(got, std::fs::read(exe).unwrap()),
            Err(_) => assert!(got.starts_with(b"MZ") && got.len() > 100_000),
        }
    }
}
