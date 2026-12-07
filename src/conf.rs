// SPDX-License-Identifier: GPL-3.0-or-later
//! Parser/renderer for sysctl.conf-style files and sysctl.d directories.
//!
//! Format: `key = value` or `key=value`; `#` and `;` start comments;
//! blank lines ignored. Later files override earlier keys.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

/// Parse error with 1-based line number.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SysctlConfError {
    /// 1-based line number.
    pub line: usize,
    /// What was wrong.
    pub message: String,
}

impl fmt::Display for SysctlConfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for SysctlConfError {}

/// Parse one sysctl.conf-format file into ordered (key, value) pairs.
/// Comment lines and blanks are skipped; inline comments after a value
/// are NOT stripped (sysctl treats `#` mid-line literally).
pub fn parse_conf(text: &str) -> Result<Vec<(String, String)>, SysctlConfError> {
    let mut out = Vec::new();
    for (idx, raw) in text.lines().enumerate() {
        let line_no = idx + 1;
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        let (key, value) = line.split_once('=').ok_or_else(|| SysctlConfError {
            line: line_no,
            message: format!("expected 'key = value', got {line:?}"),
        })?;
        let key = key.trim().to_string();
        if key.is_empty() || key.chars().any(char::is_whitespace) {
            return Err(SysctlConfError {
                line: line_no,
                message: format!("bad parameter name {key:?}"),
            });
        }
        out.push((key, value.trim().to_string()));
    }
    Ok(out)
}

/// Render entries back to sysctl.conf format.
pub fn render_conf(entries: &[(String, String)]) -> String {
    let mut out = String::new();
    for (k, v) in entries {
        out.push_str(&format!("{k} = {v}\n"));
    }
    out
}

/// Load all `*.conf` files from a sysctl.d-style directory in
/// lexicographic order, then the main conf file if given.
/// Returns merged key->value (later files win) plus per-file provenance.
pub fn load_merged(
    dropin_dir: &Path,
    main_conf: &Path,
) -> std::io::Result<BTreeMap<String, String>> {
    let mut merged = BTreeMap::new();
    let mut files: Vec<PathBuf> = Vec::new();
    if dropin_dir.is_dir() {
        for entry in fs::read_dir(dropin_dir)? {
            let p = entry?.path();
            if p.extension().is_some_and(|e| e == "conf") {
                files.push(p);
            }
        }
    }
    files.sort();
    if main_conf.is_file() {
        files.push(main_conf.to_path_buf());
    }
    for f in files {
        let text = fs::read_to_string(&f)?;
        let entries = parse_conf(&text).map_err(|e| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("{}: {e}", f.display()),
            )
        })?;
        for (k, v) in entries {
            merged.insert(k, v);
        }
    }
    Ok(merged)
}

/// `/proc/sys/` path for a dotted sysctl name.
pub fn proc_path(name: &str) -> PathBuf {
    let mut p = PathBuf::from("/proc/sys");
    for part in name.split('.') {
        p.push(part);
    }
    p
}

/// Read a live kernel parameter from /proc/sys.
pub fn read_proc(name: &str) -> std::io::Result<String> {
    Ok(fs::read_to_string(proc_path(name))?.trim_end().to_string())
}

/// Write a live kernel parameter to /proc/sys.
pub fn write_proc(name: &str, value: &str) -> std::io::Result<()> {
    fs::write(proc_path(name), format!("{value}\n"))
}

/// List all parameters under /proc/sys (recursive).
pub fn list_proc() -> std::io::Result<Vec<String>> {
    let mut out = Vec::new();
    walk(&PathBuf::from("/proc/sys"), &mut String::new(), &mut out)?;
    Ok(out)
}

fn walk(dir: &Path, prefix: &mut String, out: &mut Vec<String>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "kernel" && prefix.is_empty() {
            // still descend — kernel.* params are real
        }
        let is_dir = entry.file_type()?.is_dir();
        let dotted = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        if is_dir {
            walk(&entry.path(), &mut dotted.clone(), out)?;
        } else {
            out.push(dotted);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_value() {
        let entries =
            parse_conf("# c\nnet.ipv4.ip_forward = 1\nvm.swappiness=10\n; semi\n").unwrap();
        assert_eq!(
            entries,
            vec![
                ("net.ipv4.ip_forward".into(), "1".into()),
                ("vm.swappiness".into(), "10".into()),
            ]
        );
    }

    #[test]
    fn rejects_bad_line() {
        assert!(parse_conf("noequals\n").is_err());
    }

    #[test]
    fn merged_later_wins() {
        let dir = std::env::temp_dir().join(format!("sysctl-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("00-base.conf"), "a.b = 1\nc.d = 3\n").unwrap();
        fs::write(dir.join("99-override.conf"), "a.b = 2\n").unwrap();
        fs::write(dir.join("ignored.txt"), "x = 9\n").unwrap();
        let merged = load_merged(&dir, Path::new("/nonexistent")).unwrap();
        assert_eq!(merged.get("a.b").unwrap(), "2");
        assert_eq!(merged.get("c.d").unwrap(), "3");
        assert!(!merged.contains_key("x"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn proc_path_dots_to_dirs() {
        assert_eq!(
            proc_path("net.ipv4.ip_forward"),
            PathBuf::from("/proc/sys/net/ipv4/ip_forward")
        );
    }
}
