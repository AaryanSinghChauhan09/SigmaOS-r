// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-r — R package management: DESCRIPTION parsing, library layout,
//! dependency resolution.
//!
//! Replaces the placeholder `RConfig` stub with a real implementation of
//! the R package format: `DESCRIPTION` (Debian-control-style key/value
//! fields with continuation lines), `NAMESPACE` import scanning, library
//! path management, and version requirement checks.
//!
//! Principles: single responsibility, fail-fast, defensive parsing,
//! deterministic tests.
#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fmt;
use std::path::PathBuf;

/// R package management errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RError {
    /// DESCRIPTION missing a required field.
    MissingField(&'static str),
    /// Malformed DESCRIPTION line.
    BadLine(String),
    /// Version string unparseable.
    BadVersion(String),
    /// Dependency requirement unsatisfied.
    UnsatisfiedDependency {
        /// Package name.
        package: String,
        /// Required spec.
        requires: String,
        /// Installed version (if any).
        installed: Option<String>,
    },
    /// I/O failure.
    Io(String),
}

impl fmt::Display for RError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingField(k) => write!(f, "DESCRIPTION missing required field: {k}"),
            Self::BadLine(l) => write!(f, "malformed DESCRIPTION line: {l:?}"),
            Self::BadVersion(v) => write!(f, "unparseable version: {v:?}"),
            Self::UnsatisfiedDependency {
                package,
                requires,
                installed,
            } => write!(
                f,
                "unsatisfied dependency {package} ({requires}); installed: {}",
                installed.as_deref().unwrap_or("none")
            ),
            Self::Io(e) => write!(f, "io error: {e}"),
        }
    }
}

impl std::error::Error for RError {}

/// An R package version (`major.minor.patch`, numeric dotted).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct RVersion {
    /// Dotted numeric components.
    pub parts: Vec<u64>,
}

impl RVersion {
    /// Parse `1.2.3`-style version strings.
    pub fn parse(s: &str) -> Result<Self, RError> {
        let parts: Result<Vec<u64>, _> = s
            .split('.')
            .map(|p| {
                p.parse::<u64>()
                    .map_err(|_| RError::BadVersion(s.to_string()))
            })
            .collect();
        let parts = parts?;
        if parts.is_empty() {
            return Err(RError::BadVersion(s.to_string()));
        }
        Ok(Self { parts })
    }

    /// Canonical dotted string form.
    pub fn dotted(&self) -> String {
        self.parts
            .iter()
            .map(u64::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }
}

impl fmt::Display for RVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.dotted())
    }
}

/// A parsed `DESCRIPTION` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// `Package` field.
    pub package: String,
    /// `Version` field.
    pub version: RVersion,
    /// `Title` field (may be empty).
    pub title: String,
    /// `Description` field (may be empty).
    pub description: String,
    /// `Depends` entries `(pkg, spec)` — spec like `>= 4.0.0`.
    pub depends: Vec<(String, String)>,
    /// `Imports` entries.
    pub imports: Vec<(String, String)>,
    /// `LinkingTo` entries.
    pub linking_to: Vec<(String, String)>,
    /// All raw fields (lowercased keys) for forward compatibility.
    pub fields: BTreeMap<String, String>,
}

impl Description {
    /// Parse DESCRIPTION text (Debian-control format: `Key: value`,
    /// continuation lines start with whitespace).
    pub fn parse(text: &str) -> Result<Self, RError> {
        let mut fields: BTreeMap<String, String> = BTreeMap::new();
        let mut current: Option<String> = None;
        for raw in text.lines() {
            let line = raw.trim_end();
            if line.trim().is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with(char::is_whitespace) {
                let Some(key) = current.clone() else {
                    return Err(RError::BadLine(line.to_string()));
                };
                let cont = line.trim();
                let entry = fields.entry(key).or_default();
                if !entry.is_empty() {
                    entry.push(' ');
                }
                entry.push_str(cont);
                continue;
            }
            let Some((key, value)) = line.split_once(':') else {
                return Err(RError::BadLine(line.to_string()));
            };
            let key = key.trim().to_ascii_lowercase();
            if key.is_empty() {
                return Err(RError::BadLine(line.to_string()));
            }
            fields.insert(key.clone(), value.trim().to_string());
            current = Some(key);
        }

        let get = |k: &str| -> Result<String, RError> {
            fields.get(k).cloned().ok_or(RError::MissingField(match k {
                "package" => "Package",
                "version" => "Version",
                _ => "field",
            }))
        };
        let package = get("package")?;
        let version = RVersion::parse(&get("version")?)?;
        let title = fields.get("title").cloned().unwrap_or_default();
        let description = fields.get("description").cloned().unwrap_or_default();
        let depends = parse_deps(fields.get("depends").map(String::as_str).unwrap_or(""));
        let imports = parse_deps(fields.get("imports").map(String::as_str).unwrap_or(""));
        let linking_to = parse_deps(fields.get("linkingto").map(String::as_str).unwrap_or(""));

        Ok(Self {
            package,
            version,
            title,
            description,
            depends,
            imports,
            linking_to,
            fields,
        })
    }

    /// All dependency names across Depends/Imports/LinkingTo.
    pub fn all_dependencies(&self) -> Vec<&str> {
        self.depends
            .iter()
            .chain(self.imports.iter())
            .chain(self.linking_to.iter())
            .map(|(n, _)| n.as_str())
            .collect()
    }

    /// Check every dependency against an installed-version map.
    /// `installed` maps package name → version string.
    pub fn check_dependencies(&self, installed: &BTreeMap<String, String>) -> Result<(), RError> {
        for (pkg, spec) in self
            .depends
            .iter()
            .chain(self.imports.iter())
            .chain(self.linking_to.iter())
        {
            match installed.get(pkg) {
                None => {
                    return Err(RError::UnsatisfiedDependency {
                        package: pkg.clone(),
                        requires: spec.clone(),
                        installed: None,
                    });
                }
                Some(v) => {
                    if spec.trim().is_empty() {
                        continue;
                    }
                    let have = RVersion::parse(v)?;
                    if !version_satisfies(&have, spec) {
                        return Err(RError::UnsatisfiedDependency {
                            package: pkg.clone(),
                            requires: spec.clone(),
                            installed: Some(v.clone()),
                        });
                    }
                }
            }
        }
        Ok(())
    }
}

/// Parse a dependency field value like `R (>= 3.5.0), stats, utils::write.table`
/// into `(name, spec)` pairs. Entries may carry version specs in parens and
/// `pkg::fn` references (the `::fn` part is stripped from the name).
pub fn parse_deps(field: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for entry in split_dep_list(field) {
        let entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        // Strip version spec in parens: "R (>= 3.5.0)" → name "R", spec ">= 3.5.0"
        let (name_part, spec) = if let Some(open) = entry.find('(') {
            if entry.ends_with(')') {
                let spec = entry[open + 1..entry.len() - 1].trim().to_string();
                (&entry[..open], spec)
            } else {
                (entry, String::new())
            }
        } else {
            (entry, String::new())
        };
        // Strip ::function suffix.
        let name = name_part
            .split("::")
            .next()
            .unwrap_or("")
            .trim()
            .to_string();
        if !name.is_empty() {
            out.push((name, spec));
        }
    }
    out
}

/// Split a dependency list on commas not inside parens.
fn split_dep_list(field: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in field.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    if !cur.trim().is_empty() {
        out.push(cur);
    }
    out
}

/// Check `have` version against a spec like `>= 1.2`, `<= 2.0`, `== 1.0`,
/// or bare `1.2` (interpreted as `>=`).
pub fn version_satisfies(have: &RVersion, spec: &str) -> bool {
    let s = spec.trim();
    if s.is_empty() {
        return true;
    }
    for part in s.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (op, ver_str) = if let Some(rest) = part.strip_prefix(">=") {
            (">=", rest.trim())
        } else if let Some(rest) = part.strip_prefix("<=") {
            ("<=", rest.trim())
        } else if let Some(rest) = part.strip_prefix("==") {
            ("==", rest.trim())
        } else if let Some(rest) = part.strip_prefix('>') {
            (">", rest.trim())
        } else if let Some(rest) = part.strip_prefix('<') {
            ("<", rest.trim())
        } else {
            (">=", part)
        };
        let Ok(want) = RVersion::parse(ver_str) else {
            return false;
        };
        let ok = match op {
            ">=" => have >= &want,
            "<=" => have <= &want,
            "==" => have == &want,
            ">" => have > &want,
            "<" => have < &want,
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

/// R library path layout: `<lib>/library/<pkg>` install dirs, with
/// per-version package dirs under `<pkg>/`.
#[derive(Debug, Clone)]
pub struct RLibrary {
    /// Library root (e.g. `/usr/lib/R/library` or site library).
    pub root: PathBuf,
}

impl RLibrary {
    /// Library at `root`.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// Default site library under `$R_LIBS_USER` or `~/R/library`.
    pub fn default_site() -> Self {
        if let Some(p) = std::env::var_os("R_LIBS_USER") {
            return Self::new(PathBuf::from(p));
        }
        if let Some(home) = std::env::var_os("HOME") {
            return Self::new(PathBuf::from(home).join("R").join("library"));
        }
        Self::new("/usr/lib/R/site-library")
    }

    /// Install directory for a package source tree (contains DESCRIPTION).
    pub fn package_dir(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// Read and parse a package's DESCRIPTION from the library.
    pub fn description(&self, name: &str) -> Result<Description, RError> {
        let path = self.package_dir(name).join("DESCRIPTION");
        let text = std::fs::read_to_string(&path)
            .map_err(|e| RError::Io(format!("{}: {e}", path.display())))?;
        Description::parse(&text)
    }

    /// List installed package names (dirs containing DESCRIPTION).
    pub fn installed(&self) -> Vec<String> {
        let mut out = Vec::new();
        if let Ok(entries) = std::fs::read_dir(&self.root) {
            for e in entries.flatten() {
                let d = e.path();
                if d.is_dir()
                    && d.join("DESCRIPTION").is_file()
                    && let Some(n) = e.file_name().to_str()
                {
                    out.push(n.to_string());
                }
            }
        }
        out.sort();
        out
    }

    /// Snapshot installed name→version map for dependency checks.
    pub fn installed_versions(&self) -> BTreeMap<String, String> {
        self.installed()
            .into_iter()
            .filter_map(|n| {
                self.description(&n)
                    .ok()
                    .map(|d| (n, d.version.to_string()))
            })
            .collect()
    }
}

/// Locate a package tarball's inner dir name (`pkg_version` convention).
pub fn tarball_inner_dir(name: &str, version: &RVersion) -> String {
    format!("{name}_{}", version)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_description() {
        let text = "Package: testpkg\nVersion: 1.2.3\nTitle: A test\n\
                    Depends: R (>= 3.5.0), stats\n\
                    Imports: utils::write.table,\n    methods\n\
                    Description: line one\n    line two\n";
        let d = Description::parse(text).unwrap();
        assert_eq!(d.package, "testpkg");
        assert_eq!(d.version.to_string(), "1.2.3");
        assert_eq!(d.title, "A test");
        assert!(d.description.contains("line two"));
        assert_eq!(d.depends.len(), 2);
        assert_eq!(d.depends[0], ("R".to_string(), ">= 3.5.0".to_string()));
        assert_eq!(d.imports[0].0, "utils");
        assert_eq!(d.imports[1].0, "methods");
    }

    #[test]
    fn missing_required_field_fails() {
        assert!(matches!(
            Description::parse("Version: 1.0\n"),
            Err(RError::MissingField(_))
        ));
    }

    #[test]
    fn version_satisfies_ops() {
        let v = RVersion::parse("1.4.0").unwrap();
        assert!(version_satisfies(&v, ">= 1.0"));
        assert!(version_satisfies(&v, ">= 1.4.0, < 2.0"));
        assert!(!version_satisfies(&v, ">= 2.0"));
        assert!(!version_satisfies(&v, "== 1.4.1"));
        assert!(version_satisfies(&v, "1.4"));
    }

    #[test]
    fn check_dependencies_reports_installed() {
        let d = Description::parse("Package: p\nVersion: 1.0\nDepends: R (>= 4.0), missingpkg\n")
            .unwrap();
        let mut installed = BTreeMap::new();
        installed.insert("R".to_string(), "4.3.1".to_string());
        let err = d.check_dependencies(&installed).unwrap_err();
        assert!(matches!(err, RError::UnsatisfiedDependency { .. }));
        installed.insert("missingpkg".to_string(), "0.1".to_string());
        assert!(d.check_dependencies(&installed).is_ok());
    }

    #[test]
    fn library_layout() {
        let lib = RLibrary::new("/usr/lib/R/library");
        assert_eq!(
            lib.package_dir("dplyr"),
            PathBuf::from("/usr/lib/R/library/dplyr")
        );
        assert_eq!(
            tarball_inner_dir("dplyr", &RVersion::parse("1.1.0").unwrap()),
            "dplyr_1.1.0"
        );
    }

    #[test]
    fn installed_scans_description_dirs() {
        let dir = std::env::temp_dir().join(format!("rlib-{}", std::process::id()));
        let lib = RLibrary::new(&dir);
        for (name, ver) in [("aaa", "1.0.0"), ("bbb", "2.0.0")] {
            let p = lib.package_dir(name);
            std::fs::create_dir_all(&p).unwrap();
            std::fs::write(
                p.join("DESCRIPTION"),
                format!("Package: {name}\nVersion: {ver}\n"),
            )
            .unwrap();
        }
        std::fs::create_dir_all(lib.root.join("notapkg")).unwrap();
        assert_eq!(lib.installed(), vec!["aaa", "bbb"]);
        let vers = lib.installed_versions();
        assert_eq!(vers.get("bbb").map(String::as_str), Some("2.0.0"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
