//! Downloaded release files: the private work folder, checksums and unpacking.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::catalog::{AppInfo, Platform};
use crate::release::Asset;

/// Most bytes an archive may unpack to.
const MAX_UNPACKED: u64 = 8 << 30;

/// Why a release file cannot be used.
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    /// The release file is not where the app's releases are.
    #[error("the release names an unexpected download address")]
    Address,
    /// The checksum does not match.
    #[error("the download is damaged (wrong checksum); please try again")]
    Checksum,
    /// The archive is damaged or holds unsafe names.
    #[error("the downloaded archive cannot be unpacked")]
    Archive,
    /// The program is not in the archive.
    #[error("the downloaded archive does not hold {0}")]
    NoProgram(String),
    /// Someone put a link in place of the work folder.
    #[error("the folder for downloads is not safe: {0}")]
    WorkDir(PathBuf),
    /// Reading or writing failed.
    #[error("files could not be written: {0}")]
    Io(#[from] io::Error),
}

/// Checks that `asset` is a plain file name in the releases of `app`.
pub fn check_address(app: &AppInfo, asset: &Asset) -> Result<(), PackageError> {
    let releases = format!("https://github.com/{}/releases/download/", app.repo);
    let plain = !asset.name.is_empty()
        && !asset.name.starts_with('.')
        && !asset.name.contains(['/', '\\', ':'])
        && !asset.name.chars().any(char::is_control);
    if plain && asset.url.starts_with(&releases) && !asset.url.contains("/../") {
        Ok(())
    } else {
        Err(PackageError::Address)
    }
}

/// The folder for downloads: `%TEMP%\creative-hub-update` on Windows, which belongs to the
/// user, and `~/.cache/creative-hub-update` on Linux, never the shared `/tmp` (`None` if the
/// base folder is unknown).
pub fn work_dir() -> Option<PathBuf> {
    let dir = |var: &str| {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
    };
    let base = match Platform::current() {
        Platform::Windows => dir("TEMP")?,
        Platform::Linux => dir("XDG_CACHE_HOME").or_else(|| Some(dir("HOME")?.join(".cache")))?,
    };
    Some(base.join("creative-hub-update"))
}

/// Creates `dir` so that only this user can use it (mode 700 on Linux).
pub fn make_private_dir(dir: &Path) -> Result<(), PackageError> {
    if let Some(parent) = dir.parent() {
        std::fs::create_dir_all(parent)?;
    }
    #[cfg(unix)]
    let created = {
        use std::os::unix::fs::DirBuilderExt;
        std::fs::DirBuilder::new().mode(0o700).create(dir)
    };
    #[cfg(not(unix))]
    let created = std::fs::create_dir(dir);
    match created {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e.into()),
        _ => {}
    }
    if !std::fs::symlink_metadata(dir)?.is_dir() {
        return Err(PackageError::WorkDir(dir.to_path_buf()));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Checks `file` against its SHA-256 (lowercase hex); a wrong file is deleted.
pub fn verify(file: &Path, sha256: &str) -> Result<(), PackageError> {
    let mut reader = File::open(file)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        match reader.read(&mut buffer)? {
            0 => break,
            n => hasher.update(&buffer[..n]),
        }
    }
    let got: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if got == sha256 {
        return Ok(());
    }
    drop(reader);
    std::fs::remove_file(file)?;
    Err(PackageError::Checksum)
}

/// Unpacks the zip `archive` into the new folder `target` and returns the folder inside it
/// that holds `program`: `target` itself or the archive's only top folder.
pub fn unpack(archive: &Path, target: &Path, program: &str) -> Result<PathBuf, PackageError> {
    let bad = |_| PackageError::Archive;
    let mut zip = zip::ZipArchive::new(File::open(archive)?).map_err(bad)?;
    std::fs::create_dir(target)?;
    let mut left = MAX_UNPACKED;
    for i in 0..zip.len() {
        let entry = zip.by_index(i).map_err(bad)?;
        // `None` for names that lead out of the folder.
        let name = entry.enclosed_name().ok_or(PackageError::Archive)?;
        if entry.is_symlink() {
            return Err(PackageError::Archive);
        }
        let path = target.join(name);
        if entry.is_dir() {
            std::fs::create_dir_all(&path)?;
            continue;
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let written = io::copy(&mut entry.take(left + 1), &mut File::create_new(&path)?)?;
        left = left.checked_sub(written).ok_or(PackageError::Archive)?;
    }
    if target.join(program).is_file() {
        return Ok(target.to_path_buf());
    }
    let mut entries = std::fs::read_dir(target)?;
    if let (Some(Ok(only)), None) = (entries.next(), entries.next()) {
        if only.path().join(program).is_file() {
            return Ok(only.path());
        }
    }
    Err(PackageError::NoProgram(program.to_owned()))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::catalog::{app, AppId};
    use std::fs;
    use std::io::Write;

    /// A zip archive with these files.
    pub(crate) fn zip_of(path: &Path, files: &[(&str, &str)]) {
        let mut zip = zip::ZipWriter::new(File::create(path).unwrap());
        for (name, content) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(content.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
    }

    #[test]
    fn only_the_apps_own_releases_are_downloaded() {
        let musiton = app(AppId::Musiton).unwrap();
        let base = "https://github.com/spoerkfabian-oss/Musiton/releases/download/build-42";
        let check = |name: &str, url: String| {
            let asset = Asset {
                name: name.to_owned(),
                url,
                sha256: None,
                size: Some(43_000_000),
            };
            check_address(musiton, &asset).is_ok()
        };
        assert!(check(
            "Musiton-setup.exe",
            format!("{base}/Musiton-setup.exe")
        ));
        for name in ["", "..", "a/b", "a\\b", "C:x", "a\nb"] {
            assert!(!check(name, format!("{base}/x")), "{name:?}");
        }
        for url in [
            "http://github.com/spoerkfabian-oss/Musiton/releases/download/x",
            "https://github.com/other/Musiton/releases/download/x",
            "https://github.com/spoerkfabian-oss/Musiton/releases/download/../../x",
            "https://example.com/x",
        ] {
            assert!(!check("x", url.to_owned()), "{url}");
        }
    }

    #[test]
    fn a_wrong_checksum_deletes_the_file() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("f");
        fs::write(&file, "abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        verify(&file, abc).unwrap();
        assert!(matches!(
            verify(&file, &"0".repeat(64)),
            Err(PackageError::Checksum)
        ));
        assert!(!file.exists());
    }

    #[cfg(unix)]
    #[test]
    fn the_work_folder_is_private() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("cache").join("work");
        make_private_dir(&dir).unwrap();
        let mode = || fs::metadata(&dir).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(), 0o700);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        make_private_dir(&dir).unwrap();
        assert_eq!(mode(), 0o700);
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(matches!(
            make_private_dir(&link),
            Err(PackageError::WorkDir(_))
        ));
    }

    #[test]
    fn archives_with_and_without_a_top_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("a.zip");
        zip_of(&archive, &[("App.exe", "new"), ("data/x", "1")]);
        let flat = tmp.path().join("flat");
        assert_eq!(unpack(&archive, &flat, "App.exe").unwrap(), flat);
        assert_eq!(fs::read_to_string(flat.join("data/x")).unwrap(), "1");

        zip_of(&archive, &[("App-1/bin/App.exe", "new"), ("App-1/x", "1")]);
        let top = tmp.path().join("top");
        assert_eq!(
            unpack(&archive, &top, "bin/App.exe").unwrap(),
            top.join("App-1")
        );
    }

    #[test]
    fn bad_archives_are_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("a.zip");
        let target = tmp.path().join("t").join("files");
        let run = || {
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            let result = unpack(&archive, &target, "App.exe");
            let _ = fs::remove_dir_all(&target);
            result
        };
        zip_of(&archive, &[("other", "")]);
        assert!(matches!(run(), Err(PackageError::NoProgram(_))));
        zip_of(&archive, &[("App.exe", ""), ("../out", "x")]);
        assert!(matches!(run(), Err(PackageError::Archive)));
        assert!(!tmp.path().join("t").join("out").exists());
        fs::write(&archive, "no zip").unwrap();
        assert!(matches!(run(), Err(PackageError::Archive)));
        let mut zip = zip::ZipWriter::new(File::create(&archive).unwrap());
        zip.add_symlink(
            "App.exe",
            "/etc/passwd",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
        zip.finish().unwrap();
        assert!(matches!(run(), Err(PackageError::Archive)));
    }
}
