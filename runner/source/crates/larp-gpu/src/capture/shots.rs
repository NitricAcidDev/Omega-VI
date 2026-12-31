//! Bursts of consecutive presented frames for A/B tests (`bench/README.md` in the repository).
//!
//! With `OMEGA_SHOTS_FILE` set, a thread looks at that file ten times a second. Each new complete
//! line `NAME COUNT` saves the next COUNT presented frames as `NAME/0001.png` ... beside the file,
//! and `NAME/frames.txt` with each frame's presenter number and microseconds after the first, so a
//! gap shows. The frames are read back as the photo export reads them: the title's picture before
//! Omega's overlays. Frame generation presents without them, so a burst needs it off.
//!
//! Nothing happens without the variable. The frames are held until the burst ends and only then
//! converted, so the burst itself costs a read-back a frame and no more.

use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Result, ensure};

const LOOK_EVERY: Duration = Duration::from_millis(100);
/// Read-back buffers held at once: about 8 MiB each at 1080p.
const MOST: usize = 48;

pub fn start() {
    let Some(file) = std::env::var_os("OMEGA_SHOTS_FILE").filter(|v| !v.is_empty()).map(PathBuf::from) else {
        return;
    };
    tracing::info!(file = %file.display(), "shots: watching");
    let spawned = std::thread::Builder::new().name("omega-shots".into()).spawn(move || watch(&file));
    if let Err(error) = spawned {
        tracing::warn!(%error, "shots: not watched");
    }
}

fn watch(file: &Path) {
    let folder = file.parent().unwrap_or(Path::new(".")).to_path_buf();
    let mut done = 0;
    loop {
        std::thread::sleep(LOOK_EVERY);
        let Ok(text) = std::fs::read_to_string(file) else { continue };
        let asked = complete_lines(&text);
        for line in asked.iter().skip(done) {
            match parse(line) {
                Some((name, count)) => match burst(&folder.join(name), count) {
                    Ok(()) => tracing::info!(name, count, "shots: saved"),
                    Err(error) => tracing::warn!(name, %error, "shots: not saved"),
                },
                None => tracing::warn!(line, "shots: line not understood"),
            }
        }
        done = done.max(asked.len());
    }
}

/// The lines that say something, leaving out a last one still being written.
fn complete_lines(text: &str) -> Vec<&str> {
    let whole = text.rfind('\n').map_or("", |end| &text[..end]);
    whole.lines().map(str::trim).filter(|line| !line.is_empty() && !line.starts_with('#')).collect()
}

fn parse(line: &str) -> Option<(&str, usize)> {
    let (name, count) = line.split_once(char::is_whitespace)?;
    let fine = (1..=64).contains(&name.len()) && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let count = count.trim().parse().ok().filter(|n| (1..=MOST).contains(n))?;
    fine.then_some((name, count))
}

fn burst(folder: &Path, count: usize) -> Result<()> {
    ensure!(!folder.exists(), "{} is there already", folder.display());
    let mut frames = Vec::with_capacity(count);
    for _ in 0..count {
        frames.push(super::photo::next_frame()?);
    }
    std::fs::create_dir_all(folder)?;
    let first = frames[0].at;
    let mut list = String::from("# n presented_frame microseconds_after_first\n");
    for (n, frame) in frames.iter().enumerate() {
        std::fs::write(folder.join(format!("{:04}.png", n + 1)), frame.png()?)?;
        list += &format!("{} {} {}\n", n + 1, frame.presented, frame.at.duration_since(first).as_micros());
    }
    std::fs::write(folder.join("frames.txt"), list)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shots_lines_name_a_folder_and_a_count() {
        assert_eq!(parse("water_still 16"), Some(("water_still", 16)));
        assert_eq!(parse("a-b  3"), Some(("a-b", 3)));
        assert_eq!(parse("../up 3"), None);
        assert_eq!(parse("x 0"), None);
        assert_eq!(parse("x 999"), None);
        assert_eq!(parse("x"), None);
    }

    #[test]
    fn shots_a_line_still_being_written_waits() {
        assert_eq!(complete_lines("# note\na 1\n\nb 2"), ["a 1"]);
        assert_eq!(complete_lines("a 1\r\nb 2\r\n"), ["a 1", "b 2"]);
        assert!(complete_lines("a 1").is_empty());
    }
}
