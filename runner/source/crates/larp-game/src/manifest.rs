//! Package lookup shared with the native launcher on case-sensitive filesystems.
use std::fs;
use std::path::{Path, PathBuf};

/// This title's executable. The launcher and warm-up keep looking for this name first.
pub const TITLE_EXE: &str = "game_scarlett_master.exe";
/// This title's package id. An unknown build of this title keeps that id.
pub const TITLE_ID: u32 = 0x7952_987A;

pub fn find_title_manifest(title_dir: &Path) -> Option<PathBuf> {
    const CONFIG: &str = "MicrosoftGame.config";
    const TEXT: &str = "MicrosoftGame.Config.txt";
    let primary = title_dir.join(CONFIG);
    if primary.is_file() {
        return Some(primary);
    }
    // A mixed-case config must also win over an exact .txt match.
    let text = title_dir.join(TEXT);
    let mut fallback = text.is_file().then_some(text);
    if let Ok(entries) = fs::read_dir(title_dir) {
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if name.eq_ignore_ascii_case(CONFIG) && entry.path().is_file() {
                return Some(entry.path());
            }
            if fallback.is_none() && name.eq_ignore_ascii_case(TEXT) && entry.path().is_file() {
                fallback = Some(entry.path());
            }
        }
    }
    fallback
}

fn manifest_text(title_dir: &Path) -> Option<String> {
    fs::read_to_string(find_title_manifest(title_dir)?).ok()
}

/// `TitleId` from the package manifest, when it is hex.
pub fn title_id(title_dir: &Path) -> Option<u32> {
    title_id_from_manifest(&manifest_text(title_dir)?)
}

pub fn title_id_from_manifest(text: &str) -> Option<u32> {
    let key = "<TitleId>";
    let start = text.find(key)? + key.len();
    let end = text[start..].find("</TitleId>")?;
    let id = text[start..start + end].trim();
    (id.bytes().all(|b| b.is_ascii_hexdigit()) && !id.is_empty())
        .then(|| u32::from_str_radix(id, 16).ok())
        .flatten()
}

/// The executable `MicrosoftGame.config` names, as a file name.
pub fn executable_from_manifest(text: &str) -> Option<String> {
    let mut rest = text;
    while let Some(at) = rest.find("<Executable") {
        rest = &rest[at + "<Executable".len()..];
        let tag_end = rest.find('>')?;
        let tag = &rest[..tag_end];
        rest = &rest[tag_end + 1..];
        if let Some(name) = attribute(tag, "Name") {
            let file = Path::new(&name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .trim();
            if !file.is_empty() && !file.contains(['/', '\\']) {
                return Some(file.to_owned());
            }
        }
    }
    None
}

fn attribute(tag: &str, key: &str) -> Option<String> {
    let mut rest = tag;
    while let Some(at) = rest.find(key) {
        let before = rest[..at].chars().last();
        rest = &rest[at + key.len()..];
        if before.is_some_and(|c| !c.is_whitespace()) {
            continue;
        }
        let rest_trim = rest.trim_start();
        let Some(value) = rest_trim.strip_prefix('=') else {
            continue;
        };
        let value = value.trim_start();
        let quote = value.chars().next()?;
        if quote != '"' && quote != '\'' {
            continue;
        }
        let inner = &value[quote.len_utf8()..];
        let end = inner.find(quote)?;
        return Some(inner[..end].to_owned());
    }
    None
}

/// This title: its executable name, or its TitleId. An unknown hash of this
/// title stays on this path.
pub fn this_title_folder(title_dir: &Path) -> bool {
    title_dir.join(TITLE_EXE).is_file() || title_id(title_dir) == Some(TITLE_ID)
}

pub fn this_title_exe(exe: &Path) -> bool {
    exe.file_name().is_some_and(|name| name.eq_ignore_ascii_case(TITLE_EXE))
        || exe.parent().and_then(title_id) == Some(TITLE_ID)
}

/// Another GDK folder: MicrosoftGame.config names an executable that exists,
/// and the folder is not this title.
pub fn fallback_executable(title_dir: &Path) -> Option<PathBuf> {
    if this_title_folder(title_dir) {
        return None;
    }
    let name = executable_from_manifest(&manifest_text(title_dir)?)?;
    let exe = title_dir.join(name);
    exe.is_file().then_some(exe)
}

/// The executable warm-up hashes: this title's name when it is there, else
/// the fallback executable.
pub fn warmup_executable(title_dir: &Path) -> Option<PathBuf> {
    let tuned = title_dir.join(TITLE_EXE);
    if tuned.is_file() {
        return Some(tuned);
    }
    fallback_executable(title_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            use std::sync::atomic::{AtomicUsize, Ordering};
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let dir = std::env::temp_dir().join(format!(
                "omega-manifest-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }

        fn write(&self, name: &str, value: &str) {
            fs::write(self.0.join(name), value).unwrap();
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn executable_name_comes_from_the_config_attribute() {
        let xml = r#"<Game><ExecutableList><Executable Name="OtherGame.exe" Id="Game"/></ExecutableList><TitleId>1234ABCD</TitleId></Game>"#;
        assert_eq!(executable_from_manifest(xml).as_deref(), Some("OtherGame.exe"));
        assert_eq!(title_id_from_manifest(xml), Some(0x1234_ABCD));
    }

    #[test]
    fn this_title_folder_is_not_the_fallback() {
        let f = Fixture::new();
        f.write(TITLE_EXE, "exe");
        f.write(
            "MicrosoftGame.config",
            r#"<Game><TitleId>7952987A</TitleId><ExecutableList><Executable Name="game_scarlett_master.exe"/></ExecutableList></Game>"#,
        );
        assert!(this_title_folder(&f.0));
        assert_eq!(fallback_executable(&f.0), None);
        assert_eq!(warmup_executable(&f.0), Some(f.0.join(TITLE_EXE)));
    }

    #[test]
    fn unknown_build_of_this_title_stays_off_the_fallback() {
        let f = Fixture::new();
        f.write(TITLE_EXE, "new-build");
        f.write(
            "MicrosoftGame.config",
            r#"<Game><TitleId>7952987A</TitleId><ExecutableList><Executable Name="game_scarlett_master.exe"/></ExecutableList></Game>"#,
        );
        assert!(this_title_exe(&f.0.join(TITLE_EXE)));
        assert_eq!(fallback_executable(&f.0), None);
    }

    #[test]
    fn another_gdk_folder_uses_the_named_executable() {
        let f = Fixture::new();
        f.write("OtherGame.exe", "exe");
        f.write(
            "MicrosoftGame.config",
            r#"<Game><TitleId>00AB4321</TitleId><ExecutableList><Executable Name="OtherGame.exe" Id="Game"/></ExecutableList></Game>"#,
        );
        assert!(!this_title_folder(&f.0));
        assert_eq!(fallback_executable(&f.0), Some(f.0.join("OtherGame.exe")));
        assert_eq!(warmup_executable(&f.0), Some(f.0.join("OtherGame.exe")));
        assert!(!this_title_exe(&f.0.join("OtherGame.exe")));
    }
}
