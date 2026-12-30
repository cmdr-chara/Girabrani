//! Per-user desktop installer shared by Setup and in-app upgrades.
use crate::updates::Package;
use sha2::{Digest, Sha256};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::Command,
    time::Duration,
};

#[cfg(target_os = "macos")]
const PROGRAM: &str = "Contents/MacOS/Girabrani";
#[cfg(windows)]
const PROGRAM: &str = "Girabrani.exe";
#[cfg(target_os = "linux")]
const PROGRAM: &str = "girabrani";

#[cfg(target_os = "macos")]
const APP: &str = "Girabrani.app";
#[cfg(not(target_os = "macos"))]
const APP: &str = "Girabrani";

pub fn default_folder() -> io::Result<PathBuf> {
    #[cfg(windows)]
    let path = env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("Programs"));
    #[cfg(target_os = "macos")]
    let path = env::home_dir().map(|p| p.join("Applications"));
    #[cfg(target_os = "linux")]
    let path = env::home_dir().map(|p| p.join(".local/opt"));
    path.filter(|p| p.is_absolute())
        .ok_or_else(|| io::ErrorKind::NotFound.into())
}

pub fn is_setup() -> bool {
    let Ok(exe) = env::current_exe() else {
        return false;
    };
    #[cfg(target_os = "macos")]
    let file = exe.ancestors().nth(3).and_then(Path::file_name);
    #[cfg(not(target_os = "macos"))]
    let file = exe.file_name();
    file.and_then(|s| s.to_str())
        .is_some_and(|s| s.starts_with("Girabrani-Setup"))
}

pub fn destination(folder: &Path) -> PathBuf {
    folder.join(APP)
}

// Resolve updates from the running copy, including installations on other volumes.
fn installed_at(exe: &Path) -> io::Result<&Path> {
    let root = exe
        .ancestors()
        .nth(Path::new(PROGRAM).components().count())
        .filter(|p| p.file_name().is_some_and(|name| name == APP) && p.join(PROGRAM) == exe)
        .ok_or(io::ErrorKind::PermissionDenied)?;
    if fs::read_to_string(marker(root))?.trim() != env!("CARGO_PKG_VERSION") {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(root)
}

pub fn installed() -> bool {
    env::current_exe().is_ok_and(|exe| installed_at(&exe).is_ok())
}

#[derive(Clone, Copy)]
pub enum InstallStep {
    Prepare,
    Copy,
    Register,
}

pub fn install_in(folder: &Path, mut progress: impl FnMut(InstallStep)) -> io::Result<()> {
    progress(InstallStep::Prepare);
    if !folder.is_absolute() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let source = env::current_exe()?;
    #[cfg(target_os = "macos")]
    let source = source
        .ancestors()
        .nth(3)
        .ok_or(io::ErrorKind::InvalidData)?;
    let target = destination(folder);
    fs::create_dir_all(folder)?;
    #[cfg(target_os = "macos")]
    if folder.canonicalize()?.starts_with(source.canonicalize()?) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let staging = tempfile::tempdir_in(folder)?;
    let next = staging.path().join("Girabrani.app");
    progress(InstallStep::Copy);
    #[cfg(target_os = "macos")]
    run(Command::new("/usr/bin/ditto").arg(source).arg(&next))?;
    #[cfg(not(target_os = "macos"))]
    {
        fs::create_dir(&next)?;
        fs::copy(source, next.join(PROGRAM))?;
    }
    progress(InstallStep::Register);
    replace(&next, &target, env!("CARGO_PKG_VERSION"), register)
}

pub fn install() -> io::Result<()> {
    install_in(&default_folder()?, |_| {})
}

pub fn launch_in(folder: &Path) -> io::Result<()> {
    let program = destination(folder).join(PROGRAM);
    installed_at(&program)?;
    Command::new(program).spawn().map(|_| ())
}

#[cfg(target_os = "macos")]
fn register(_: &Path) -> io::Result<()> {
    Ok(())
}

#[cfg(windows)]
fn register(target: &Path) -> io::Result<()> {
    use std::os::windows::process::CommandExt;
    let system = PathBuf::from(env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?);
    run(Command::new(system.join(r"System32\WindowsPowerShell\v1.0\powershell.exe"))
        .creation_flags(0x08000000)
        .env("GIRABRANI_PROGRAM", target.join(PROGRAM))
        .args(["-NoProfile","-NonInteractive","-Command",r#"
            $ErrorActionPreference = 'Stop'
            $shell = New-Object -ComObject WScript.Shell
            $link = $shell.CreateShortcut((Join-Path ([Environment]::GetFolderPath('Programs')) 'Girabrani.lnk'))
            $link.TargetPath = $env:GIRABRANI_PROGRAM
            $link.Save()
        "#]))
}

#[cfg(target_os = "linux")]
fn register(target: &Path) -> io::Result<()> {
    let data = env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| env::home_dir().unwrap().join(".local/share"));
    let apps = data.join("applications");
    fs::create_dir_all(&apps)?;
    let path = target.join(PROGRAM);
    let path = path.to_str().ok_or(io::ErrorKind::InvalidData)?;
    if path.contains(['\n', '\r']) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let escaped = path
        .replace('\\', r"\\\\")
        .replace('"', r#"\""#)
        .replace('$', r"\\$")
        .replace('`', r"\\`")
        .replace('%', "%%");
    let mut entry = tempfile::NamedTempFile::new_in(&apps)?;
    writeln!(
        entry,
        "[Desktop Entry]\nType=Application\nName=Girabrani\nExec=\"{escaped}\"\nCategories=AudioVideo;Audio;Player;"
    )?;
    entry.persist(apps.join("dev.cmdrchara.girabrani.desktop"))?;
    Ok(())
}

#[cfg(any(windows, target_os = "macos"))]
fn run(command: &mut Command) -> io::Result<()> {
    if command.status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("Setup failed"))
    }
}

pub fn upgrade(package: Package, version: &str, progress: impl FnMut(u8)) -> io::Result<()> {
    let exe = env::current_exe()?;
    let target = installed_at(&exe)?;
    let staging = tempfile::tempdir_in(target.parent().unwrap())?;
    let next = staging.path().join("Girabrani-Setup.app");
    #[cfg(target_os = "macos")]
    let download = staging.path().join("package.zip");
    #[cfg(not(target_os = "macos"))]
    let download = {
        fs::create_dir(&next)?;
        next.join(PROGRAM)
    };
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .https_only(true)
        .max_redirects(3)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_global(Some(Duration::from_secs(300)))
        .build()
        .into();
    let mut response = agent.get(&package.url).call().map_err(io::Error::other)?;
    verify(
        response.body_mut().as_reader(),
        &package,
        &download,
        progress,
    )?;
    #[cfg(target_os = "macos")]
    run(Command::new("/usr/bin/ditto")
        .args(["-x", "-k"])
        .arg(download)
        .arg(staging.path()))?;
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(download, fs::Permissions::from_mode(0o755))?;
    }
    replace(&next, target, version, |_| Ok(()))
}

fn verify(
    mut reader: impl Read,
    package: &Package,
    path: &Path,
    mut progress: impl FnMut(u8),
) -> io::Result<()> {
    let mut output = fs::File::create_new(path)?;
    let mut hash = Sha256::new();
    let mut buffer = [0u8; 65536];
    let mut total = 0;
    let mut shown = 0;
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > package.size {
            return Err(io::ErrorKind::InvalidData.into());
        }
        output.write_all(&buffer[..n])?;
        hash.update(&buffer[..n]);
        let percent = (total * 100 / package.size) as u8;
        if percent != shown {
            shown = percent;
            progress(shown);
        }
    }
    let digest: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if total != package.size || digest != package.digest {
        return Err(io::ErrorKind::InvalidData.into());
    }
    output.sync_all()
}

fn marker(folder: &Path) -> PathBuf {
    #[cfg(target_os = "macos")]
    return folder.join("Contents/Resources/Girabrani.version");
    #[cfg(not(target_os = "macos"))]
    folder.join("Girabrani.version")
}

fn check_version(old: &str, next: &str, windows: bool) -> io::Result<()> {
    // Windows preview installers used 1.1.0 before the 0.2.0 release.
    if windows && old.trim() == "1.1.0" && next == "0.2.0" {
        return Ok(());
    }
    let parse = |s: &str| semver::Version::parse(s.trim()).map_err(|_| io::ErrorKind::InvalidData);
    if parse(old)? > parse(next)? {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(())
}

// Keep a recoverable previous installation until the next one is usable.
fn replace(
    next: &Path,
    target: &Path,
    version: &str,
    finish: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let parent = target.parent().unwrap();
    let lock = fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(parent.join(".girabrani-install.lock"))?;
    lock.try_lock()?;
    let previous = parent.join(".Girabrani.previous");
    for path in [target, &previous] {
        if path.is_symlink() || (path.try_exists()? && !path.join(PROGRAM).is_file()) {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
    }
    if !next.join(PROGRAM).is_file() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(target_os = "macos")]
    if fs::read_to_string(marker(next))?.trim() != version {
        return Err(io::ErrorKind::InvalidData.into());
    }
    #[cfg(not(target_os = "macos"))]
    fs::write(marker(next), version)?;
    if previous.try_exists()? {
        if !marker(&previous).is_file() {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        if !target.try_exists()? {
            fs::rename(&previous, target)?;
        } else {
            fs::remove_dir_all(&previous)?;
        }
    }
    let replacing = target.try_exists()?;
    if replacing {
        let old = fs::read_to_string(marker(target))?;
        check_version(&old, version, cfg!(windows))?;
        fs::rename(target, &previous)?;
    }
    if let Err(error) = fs::rename(next, target) {
        if replacing {
            fs::rename(&previous, target)?;
        }
        return Err(error);
    }
    if let Err(error) = finish(target) {
        fs::rename(target, next)?;
        if replacing {
            fs::rename(&previous, target)?;
        }
        return Err(error);
    }
    if replacing {
        let _ = fs::remove_dir_all(previous);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn build(path: &Path, version: &str) {
        fs::create_dir_all(path.join(PROGRAM).parent().unwrap()).unwrap();
        fs::create_dir_all(marker(path).parent().unwrap()).unwrap();
        fs::write(marker(path), version).unwrap();
        fs::write(path.join(PROGRAM), version).unwrap();
    }

    #[test]
    fn custom_install_is_recognized_only_from_its_own_executable() {
        let tmp = tempfile::tempdir().unwrap();
        let folder = tmp.path().join("Musica e app");
        let target = destination(&folder);
        build(&target, env!("CARGO_PKG_VERSION"));
        let exe = target.join(PROGRAM);
        assert_eq!(installed_at(&exe).unwrap(), target);
        assert!(installed_at(&folder.join(PROGRAM)).is_err());
        fs::remove_file(marker(&target)).unwrap();
        assert!(installed_at(&exe).is_err());
        let next = tmp.path().join("next");
        build(&next, "0.2.0");
        assert!(replace(&next, &target, "0.2.0", |_| Ok(())).is_err());
        assert!(exe.exists());
    }

    #[test]
    fn only_windows_preview_can_move_to_020() {
        assert!(check_version("1.1.0\r\n", "0.2.0", true).is_ok());
        assert!(check_version("1.1.0", "0.2.0", false).is_err());
        assert!(check_version("1.1.1", "0.2.0", true).is_err());
        assert!(check_version("1.1.0", "0.1.0", true).is_err());
        assert!(check_version("invalid", "0.2.0", true).is_err());
    }

    #[test]
    fn install_upgrade_rollback_and_downgrade() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("installed");
        let next = tmp.path().join("staged");
        build(&next, "0.0.9");
        replace(&next, &target, "0.0.9", |_| Ok(())).unwrap();
        build(&next, "0.1.0");
        assert!(
            replace(&next, &target, "0.1.0", |_| Err(
                io::ErrorKind::PermissionDenied.into()
            ))
            .is_err()
        );
        assert_eq!(fs::read_to_string(target.join(PROGRAM)).unwrap(), "0.0.9");
        replace(&next, &target, "0.1.0", |_| Ok(())).unwrap();
        build(&next, "0.0.9");
        assert!(replace(&next, &target, "0.0.9", |_| Ok(())).is_err());
        assert_eq!(fs::read_to_string(target.join(PROGRAM)).unwrap(), "0.1.0");
    }

    #[test]
    fn rejects_truncation_extra_data_and_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let package = Package {
            url: String::new(),
            size: 3,
            digest: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        for input in ["ab", "abcd", "abd", "abc"] {
            assert_eq!(
                verify(input.as_bytes(), &package, &dir.path().join(input), |_| {}).is_ok(),
                input == "abc"
            );
        }
    }
}
