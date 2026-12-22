//! Rule #1, statically: the repository only ever contains small text files
//! that we wrote. See docs/asset-policy.md.
//!
//! This is an allowlist, not a blocklist: a file passes only if its name is
//! on the list, it is not too big, it is text, and it does not smuggle data
//! inside text (long hex/base64 runs).

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

// (The translator's one file is 570 KiB of source.)
const MAX_FILE_SIZE: usize = 640 * 1024;
const MAX_ENCODED_RUN: usize = 512;

const ALLOWED_EXTENSIONS: &[&str] = &[
    "rs", "toml", "md", "txt", "lock", "yml", "yaml", "json", "hlsl", "hlsli", "ps1", "cmd", "sh", "cs", "csproj",
    // Text diffs we wrote against the NVIDIA runner's source (scripts/), applied at build time.
    "patch",
    // The launcher's page (tools/omega-launcher/ui), drawn by WebView2.
    "html", "css", "js",
    // Pictures we draw as text, such as the README's progress card (docs/images).
    "svg",
];
const ALLOWED_NAMES: &[&str] = &[
    ".gitignore",
    ".gitattributes",
    ".editorconfig",
    ".omega-root",
    ".portwatch",
    "pre-commit",
    "LICENSE",
    "LICENSE-MIT",
    "LICENSE-APACHE",
];

/// Paths explicitly exempted, with a reason. Keep this empty if at all possible.
const EXCEPTIONS: &[(&str, &str)] = &[
    (
        "third_party/runner/crates/darner-formats/src/bcpack-tables.bin",
        "the BCPack format's constant tables in the vendored runner source: nothing decodes without them (owner's decisions, 2026-11-23 and 2026-12-05; docs/asset-policy.md)",
    ),
    (
        "saves/sandbox-default/7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a/SARC0015~f3ad35e1a05a7da0/v69/0",
        "the default Sandbox save (a Building a Life autosave) that Sandbox starts from on a fresh install (owner's decisions, 2026-12-15 and 2026-12-16; docs/asset-policy.md)",
    ),
    (
        "saves/sandbox-default/7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a/SARC0015~f3ad35e1a05a7da0/v69/1",
        "the default Sandbox save (a Building a Life autosave) that Sandbox starts from on a fresh install (owner's decisions, 2026-12-15 and 2026-12-16; docs/asset-policy.md)",
    ),
    (
        "saves/sandbox-default/7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a/SARC0015~f3ad35e1a05a7da0/v69/blobs",
        "the default Sandbox save (a Building a Life autosave) that Sandbox starts from on a fresh install (owner's decisions, 2026-12-15 and 2026-12-16; docs/asset-policy.md)",
    ),
    (
        "saves/sandbox-default/7952987A/saves/0009000000000001/00000000-0000-0000-0000-00007952987a/SARC0015~f3ad35e1a05a7da0/v69/manifest",
        "the default Sandbox save (a Building a Life autosave) that Sandbox starts from on a fresh install (owner's decisions, 2026-12-15 and 2026-12-16; docs/asset-policy.md)",
    ),
];

/// The runner's upstream source, vendored as it was released (docs/runner.md): its own
/// rule #1 is ours, so it holds no game files either, but its upstream layout keeps a few file
/// types and sizes our own code does not use.
const VENDORED_RUNNER: &str = "third_party/runner/";
/// File types of the vendored runner source on top of [`ALLOWED_EXTENSIONS`]: its Python
/// tools, one C++ bridge and its key bindings file.
const VENDORED_EXTENSIONS: &[&str] = &["py", "cpp", "ini"];
/// Names of the vendored runner source on top of [`ALLOWED_NAMES`].
const VENDORED_NAMES: &[&str] = &[".darner-root"];
/// The vendored runner source's largest file (`crates/darner-gpu/src/host.rs`) is 1.1 MB.
const VENDORED_MAX_FILE_SIZE: usize = 2 * 1024 * 1024;
/// Vendored runner files whose long hex runs are allowed: per-build offsets and BLAKE3 tags of
/// the title's code, which docs/asset-policy.md allows (no bytes of the title).
const VENDORED_HEX_TABLES: &[&str] = &["third_party/runner/crates/darner-loader/src/heap_sites/frame_users.rs"];

/// Runner NG's source, edited in place (docs/runner-build.md): the upstream project as released
/// plus Omega's changes. It has its own file types, a few large files and the binary files listed
/// below; the signatures in [`FORBIDDEN_MAGIC`] still apply.
const RUNNER_SOURCE: &str = "runner/source/";
const SOURCE_EXTENSIONS: &[&str] = &[
    "c", "h", "cpp", "mk", "py", "ts", "mjs", "cjs", "psm1", "nsi", "views", "interface", "cbvs", "srvs", "tsrvs",
    "tuavs", "digests",
];
const SOURCE_NAMES: &[&str] = &[".larp-root", "AUTHORS", "COPYING"];
const SOURCE_MAX_FILE_SIZE: usize = 4 * 1024 * 1024;
/// The runner's own fonts, icons, logo and format tables.
const SOURCE_BINARIES: &[&str] = &[
    "crates/larp-formats/src/bcpack/bcpack-tables.bin",
    "crates/larp-gpu/src/overlay/omega_logo.rgba",
    "crates/larp-overlay/assets/Bold.ttf",
    "crates/larp-overlay/assets/Heading.ttf",
    "crates/larp-overlay/assets/ItalicBlack.ttf",
    "crates/larp-overlay/assets/ItalicBold.ttf",
    "crates/larp-overlay/assets/Regular.ttf",
    "crates/larp-overlay/assets/SemiBold.ttf",
    "launcher/src-tauri/icons/icon.ico",
    "launcher/src-tauri/icons/icon.png",
    "launcher/src/assets/virage-icon.png",
    "launcher/src/fonts/archivo-italic-latin.woff2",
    "launcher/src/fonts/archivo-latin.woff2",
];
/// Runner source files whose long hex or base64 runs are tables of their own (checksums, codec
/// constants, synthesised sounds, translator digests).
const SOURCE_DATA_TABLES: &[&str] = &[
    "crates/larp-gpu/src/overlay/ui_sounds.rs",
    "crates/larp-shader/translation/manifest.txt",
    "third-party/libdeflate-1.27/lib/crc32_tables.h",
    "third-party/opus-1.5.2/celt/entcode.c",
];

/// Signatures of formats that must never be committed.
const FORBIDDEN_MAGIC: &[(&[u8], &str)] = &[
    (b"MZ", "PE executable"),
    (b"DXBC", "shader container"),
    (b"DDS ", "DDS texture"),
    (b"RIFF", "RIFF (audio/video)"),
    (b"BC\xC0\xDE", "LLVM bitcode"),
    (b"Microsoft C/C++ MSF", "PDB"),
    (b"!<arch>", "library archive"),
    (b"PK\x03\x04", "zip"),
    (b"7z\xBC\xAF", "7-zip"),
    (b"MSCF", "cabinet"),
    (b"\xD0\xCF\x11\xE0", "MSI/OLE"),
];

pub fn run(root: &Path, staged: bool) -> Result<()> {
    let files = list_files(root, staged)?;
    let mut violations = Vec::new();
    for path in &files {
        if EXCEPTIONS.iter().any(|(p, _)| p == path) {
            continue;
        }
        let content = if staged {
            let out = Command::new("git")
                .args(["show", &format!(":{path}")])
                .current_dir(root)
                .output()?;
            if !out.status.success() {
                continue; // deleted in the index
            }
            out.stdout
        } else {
            match std::fs::read(root.join(path)) {
                Ok(c) => c,
                Err(_) => continue,
            }
        };
        for problem in check(path, &content) {
            violations.push(format!("{path}: {problem}"));
        }
    }
    if violations.is_empty() {
        println!("asset policy: {} files ok", files.len());
        return Ok(());
    }
    for v in &violations {
        eprintln!("POLICY: {v}");
    }
    bail!(
        "{} asset-policy violation(s). Nothing from the game may be committed; \
         see docs/asset-policy.md",
        violations.len()
    )
}

fn list_files(root: &Path, staged: bool) -> Result<Vec<String>> {
    let git = |args: &[&str]| -> Result<Option<Vec<String>>> {
        let out = Command::new("git")
            .args(args)
            .current_dir(root)
            .output()
            .context("running git")?;
        if !out.status.success() {
            return Ok(None);
        }
        Ok(Some(
            out.stdout
                .split(|&b| b == 0)
                .filter(|s| !s.is_empty())
                .map(|s| String::from_utf8_lossy(s).replace('\\', "/"))
                .collect(),
        ))
    };
    if staged {
        return git(&[
            "diff",
            "--cached",
            "--name-only",
            "--diff-filter=ACMR",
            "-z",
        ])?
        .context("--staged needs a git repository");
    }
    if let Some(mut tracked) = git(&[
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ])? {
        tracked.sort();
        tracked.dedup();
        return Ok(tracked);
    }
    // Not a git repository: walk everything except build output.
    Ok(walkdir::WalkDir::new(root)
        .into_iter()
        .filter_entry(|e| !matches!(e.file_name().to_str(), Some("target" | ".git")))
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file())
        .filter_map(|e| {
            e.path()
                .strip_prefix(root)
                .ok()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
        })
        .collect())
}

/// All problems with one file. Pure, for testing.
pub fn check(path: &str, content: &[u8]) -> Vec<String> {
    if path == "branding/omega.png" {
        const PNG_256: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\x01\0\0\0\x01\0";
        return if content.len() <= 64 * 1024 && content.starts_with(PNG_256) {
            Vec::new()
        } else {
            vec!["the Omega logo must be a 256×256 PNG no larger than 64 KiB".to_owned()]
        };
    }
    let mut problems = Vec::new();
    let name = path.rsplit('/').next().unwrap_or(path);
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    let vendored = path.starts_with(VENDORED_RUNNER);
    let source = path.strip_prefix(RUNNER_SOURCE);
    let binary = source.is_some_and(|p| SOURCE_BINARIES.contains(&p));
    let allowed = ALLOWED_NAMES.contains(&name)
        || binary
        || (source.is_some() && SOURCE_NAMES.contains(&name))
        || (source.is_some() && ext.as_deref().is_some_and(|e| SOURCE_EXTENSIONS.contains(&e)))
        || (vendored && VENDORED_NAMES.contains(&name))
        || ext.as_deref().is_some_and(|e| {
            ALLOWED_EXTENSIONS.contains(&e) || (vendored && VENDORED_EXTENSIONS.contains(&e))
        });
    if !allowed {
        problems.push("file type not on the allowlist".to_owned());
    }
    let max = if source.is_some() {
        SOURCE_MAX_FILE_SIZE
    } else if vendored {
        VENDORED_MAX_FILE_SIZE
    } else {
        MAX_FILE_SIZE
    };
    if content.len() > max {
        problems.push(format!("{} bytes exceeds the {max}-byte limit", content.len()));
    }
    for (magic, what) in FORBIDDEN_MAGIC {
        if content.starts_with(magic) {
            problems.push(format!("looks like a {what}"));
        }
    }
    if binary || source.is_some_and(|p| SOURCE_DATA_TABLES.contains(&p)) {
        return problems;
    }
    if content.contains(&0) {
        problems.push("binary content (NUL bytes)".to_owned());
    } else if let Some(run) = longest_encoded_run(content)
        && run > MAX_ENCODED_RUN
    {
        problems.push(format!("{run}-character hex/base64 run (embedded data?)"));
    } else if !VENDORED_HEX_TABLES.contains(&path) {
        let digits = longest_hex_literal_run(content);
        if digits > MAX_ENCODED_RUN {
            problems.push(format!(
                "{digits} hex digits in one run of \\x/0x literals (embedded data?)"
            ));
        }
    }
    problems
}

/// Longest run of characters that could be hex or base64 payload.
fn longest_encoded_run(content: &[u8]) -> Option<usize> {
    let is_payload = |b: &u8| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'=');
    content.split(|b| !is_payload(b)).map(<[u8]>::len).max()
}

/// Most hex digits in `\xNN` escapes or `0x` literals with only commas,
/// whitespace or backslashes between them: a byte string or `xxd -i` array,
/// which `longest_encoded_run` sees as many 3- or 4-character runs.
/// shortcut: decimal arrays (`[77, 90, ...]`) still pass, add a literal count if one shows up.
fn longest_hex_literal_run(content: &[u8]) -> usize {
    let (mut i, mut run, mut longest) = (0, 0, 0);
    while i < content.len() {
        match &content[i..] {
            [b'\\' | b'0', b'x' | b'X', rest @ ..] => {
                let len = rest
                    .iter()
                    .take_while(|b| b.is_ascii_hexdigit() || **b == b'_')
                    .count();
                run += rest[..len].iter().filter(|b| b.is_ascii_hexdigit()).count();
                longest = longest.max(run);
                // Skip a type suffix such as `u8` or `u32`.
                let suffix = rest[len..]
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric())
                    .count();
                i += 2 + len + suffix;
            }
            [b, ..] if matches!(b, b',' | b'\\') || b.is_ascii_whitespace() => i += 1,
            _ => {
                run = 0;
                i += 1;
            }
        }
    }
    longest
}

#[cfg(test)]
mod tests {
    use super::check;

    /// Enforces the policy wherever tests run, even in clones without the hook.
    #[test]
    fn repository_passes_policy() {
        super::run(&crate::workspace_root(), false).unwrap();
    }

    #[test]
    fn accepts_source() {
        assert!(check("crates/x/src/lib.rs", b"fn main() {}\n").is_empty());
        assert!(check(".gitignore", b"/target/\n").is_empty());
        assert!(check("docs/images/card.svg", b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>\n").is_empty());
        assert!(check(".githooks/pre-commit", b"#!/bin/sh\n").is_empty());
    }

    #[test]
    fn vendored_runner_has_its_own_types_and_size_only_in_its_folder() {
        assert!(check("third_party/runner/tools/gen.py", b"print(1)\n").is_empty());
        assert!(!check("tools/gen.py", b"print(1)\n").is_empty());
        let big: Vec<u8> = (0..700 * 1024).map(|i| if i % 64 == 63 { b'\n' } else { b'a' }).collect();
        assert!(check("third_party/runner/crates/x/src/host.rs", &big).is_empty());
        assert!(!check("crates/x/src/host.rs", &big).is_empty());
        assert!(!check("third_party/runner/logo.png", b"\x89PNG\0").is_empty());
    }

    #[test]
    fn rejects_game_like_files() {
        assert!(!check("assets/tex.dds", b"DDS \x7c\0\0\0").is_empty());
        assert!(
            !check("notes.txt", b"MZ\x90\0").is_empty(),
            "magic wins over extension"
        );
        assert!(
            !check("data.bin", b"hello").is_empty(),
            "extension not allowed"
        );
        assert!(
            !check("a.rs", &vec![b'a'; 600 * 1024]).is_empty(),
            "too big"
        );
    }

    #[test]
    fn rejects_data_smuggled_into_text() {
        let blob = format!("const DATA: &str = \"{}\";", "A1".repeat(400));
        assert!(!check("src/blob.rs", blob.as_bytes()).is_empty());
    }

    /// Synthetic bytes, never game data.
    fn synthetic(n: u32) -> impl Iterator<Item = u32> {
        (0..n).map(|i| (i * 37 + 11) % 256)
    }

    #[test]
    fn rejects_data_smuggled_as_an_escaped_byte_string() {
        // 4096 bytes as one unbroken `\xNN` hex run, the shape a byte-string
        // literal of copied data takes.
        let esc: String = synthetic(4096).map(|b| format!("\\x{b:02x}")).collect();
        let src = format!("pub const DATA: &[u8] = b\"{esc}\";\n");
        assert!(
            !check("src/data.rs", src.as_bytes()).is_empty(),
            "{} bytes of \\x-escaped hex passed",
            src.len()
        );
    }

    #[test]
    fn rejects_data_smuggled_as_a_hex_byte_array() {
        // `xxd -i` style: 4096 bytes as hex literals.
        let lits: Vec<String> = synthetic(4096).map(|b| format!("0x{b:02x}")).collect();
        let src = format!("pub const DATA: [u8; 4096] = [{}];\n", lits.join(", "));
        assert!(
            !check("src/data.rs", src.as_bytes()).is_empty(),
            "{} bytes of hex array passed",
            src.len()
        );
        // A short constant table, like the 16-entry ones in the tree, stays legal.
        let table: Vec<String> = synthetic(16).map(|w| format!("0x{w:08x}_u32")).collect();
        let src = format!(
            "const T: [u32; 16] = [\n    {},\n];\n",
            table.join(",\n    ")
        );
        assert!(check("src/table.rs", src.as_bytes()).is_empty());
    }
}
