#![forbid(unsafe_code)]
#![allow(non_snake_case)]

//! SigmaOS R language support component
//!
//! Provides R toolchain management and package integration for SigmaOS.

use std::path::PathBuf;

/// R installation configuration
#[derive(Debug, Clone)]
pub struct RConfig {
    pub r_version: String,
    pub cran_mirror: String,
    pub library_path: PathBuf,
}

impl Default for RConfig {
    fn default() -> Self {
        Self {
            r_version: "latest".to_string(),
            cran_mirror: "https://cloud.r-project.org".to_string(),
            library_path: PathBuf::from("/usr/lib/R/library"),
        }
    }
}

impl RConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_version(mut self, version: impl Into<String>) -> Self {
        self.r_version = version.into();
        self
    }

    pub fn with_cran_mirror(mut self, mirror: impl Into<String>) -> Self {
        self.cran_mirror = mirror.into();
        self
    }

    pub fn with_library_path(mut self, path: impl Into<PathBuf>) -> Self {
        self.library_path = path.into();
        self
    }
}

/// Check if R is installed
pub fn is_r_installed() -> bool {
    std::process::Command::new("R")
        .arg("--version")
        .output()
        .is_ok()
}

/// Get R version
pub fn get_r_version() -> Result<String, String> {
    let output = std::process::Command::new("R")
        .arg("--version")
        .output()
        .map_err(|e| format!("Failed to execute R: {}", e))?;

    let version_str = String::from_utf8_lossy(&output.stdout);
    Ok(version_str.lines().next().unwrap_or("unknown").to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_r_config_default() {
        let config = RConfig::new();
        assert_eq!(config.r_version, "latest");
        assert_eq!(config.cran_mirror, "https://cloud.r-project.org");
    }

    #[test]
    fn test_r_config_builder() {
        let config = RConfig::new()
            .with_version("4.3.0")
            .with_cran_mirror("https://cran.rstudio.com")
            .with_library_path("/custom/library");

        assert_eq!(config.r_version, "4.3.0");
        assert_eq!(config.cran_mirror, "https://cran.rstudio.com");
        assert_eq!(config.library_path, PathBuf::from("/custom/library"));
    }
}
