//! SigmaOS sysctl — kernel runtime parameter management.
//!
//! Manages sysctl-style key/value parameters (`net.ipv4.ip_forward`,
//! `kernel.hostname`, ...) with validation, persistence, and apply semantics.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
pub mod conf;

use std::path::PathBuf;
use thiserror::Error;

/// Errors that can occur in sysctl operations.
#[derive(Debug, Error)]
pub enum SysctlError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    #[error("Parameter not found: {0}")]
    ParamNotFound(String),
    #[error("Invalid parameter name: {0}")]
    InvalidName(String),
    #[error("Invalid value for {0}: {1}")]
    InvalidValue(String, String),
}

/// Value type of a sysctl parameter.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub enum ParamType {
    /// Arbitrary string value.
    String,
    /// Signed integer.
    Integer,
    /// Boolean (0/1).
    Boolean,
}

/// A managed sysctl parameter.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysctlParam {
    /// Dotted parameter name, e.g. `net.ipv4.ip_forward`.
    pub name: String,
    /// Current value.
    pub value: String,
    /// Value type used for validation.
    #[serde(default = "default_param_type")]
    pub param_type: ParamType,
    /// Minimum allowed integer value (if applicable).
    pub min: Option<i64>,
    /// Maximum allowed integer value (if applicable).
    pub max: Option<i64>,
    /// Human-readable description.
    pub description: Option<String>,
    /// Whether the parameter is applied at boot.
    pub persistent: bool,
    /// When the parameter was last set.
    pub updated_at: Option<String>,
}

fn default_param_type() -> ParamType {
    ParamType::String
}

impl SysctlParam {
    /// Creates a new parameter entry.
    pub fn new(name: String, value: String) -> Result<Self, SysctlError> {
        Self::validate_name(&name)?;
        let param_type = infer_type(&value);
        let mut p = Self {
            name,
            value,
            param_type,
            min: None,
            max: None,
            description: None,
            persistent: true,
            updated_at: None,
        };
        p.set_value(p.value.clone())?;
        Ok(p)
    }

    /// Validates a dotted parameter name.
    pub fn validate_name(name: &str) -> Result<(), SysctlError> {
        if name.is_empty()
            || !name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_' || c == '-')
            || name.starts_with('.')
            || name.ends_with('.')
        {
            return Err(SysctlError::InvalidName(name.to_string()));
        }
        Ok(())
    }

    /// Sets the value with type validation.
    pub fn set_value(&mut self, value: String) -> Result<(), SysctlError> {
        match self.param_type {
            ParamType::Integer => {
                let v: i64 = value
                    .parse()
                    .map_err(|_| SysctlError::InvalidValue(self.name.clone(), value.clone()))?;
                if let Some(min) = self.min {
                    if v < min {
                        return Err(SysctlError::InvalidValue(self.name.clone(), value));
                    }
                }
                if let Some(max) = self.max {
                    if v > max {
                        return Err(SysctlError::InvalidValue(self.name.clone(), value));
                    }
                }
            }
            ParamType::Boolean => {
                if value != "0" && value != "1" {
                    return Err(SysctlError::InvalidValue(self.name.clone(), value));
                }
            }
            ParamType::String => {}
        }
        self.value = value;
        self.updated_at = Some(chrono::Utc::now().to_rfc3339());
        Ok(())
    }

    /// Sets integer bounds.
    pub fn set_bounds(&mut self, min: Option<i64>, max: Option<i64>) {
        self.min = min;
        self.max = max;
        self.param_type = ParamType::Integer;
    }

    /// Marks the parameter as non-persistent.
    pub fn set_transient(&mut self) {
        self.persistent = false;
    }
}

/// Infers a parameter type from its initial value.
fn infer_type(value: &str) -> ParamType {
    if value == "0" || value == "1" {
        ParamType::Boolean
    } else if value.parse::<i64>().is_ok() {
        ParamType::Integer
    } else {
        ParamType::String
    }
}

/// Sysctl configuration: the full managed parameter set.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SysctlConfig {
    /// Managed parameters keyed by name.
    pub params: BTreeMap<String, SysctlParam>,
    /// Whether the manager is enabled.
    pub enabled: bool,
}

impl SysctlConfig {
    /// Creates an empty configuration.
    pub fn new() -> Self {
        Self {
            params: BTreeMap::new(),
            enabled: true,
        }
    }

    /// Sets or updates a parameter.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), SysctlError> {
        SysctlParam::validate_name(name)?;
        if let Some(param) = self.params.get_mut(name) {
            param.set_value(value.to_string())
        } else {
            let param = SysctlParam::new(name.to_string(), value.to_string())?;
            self.params.insert(name.to_string(), param);
            Ok(())
        }
    }

    /// Gets a parameter value.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(|p| p.value.as_str())
    }

    /// Removes a parameter.
    pub fn remove(&mut self, name: &str) -> bool {
        self.params.remove(name).is_some()
    }

    /// Lists parameters, optionally filtered by prefix.
    pub fn list(&self, prefix: Option<&str>) -> Vec<&SysctlParam> {
        self.params
            .values()
            .filter(|p| prefix.is_none_or(|pre| p.name.starts_with(pre)))
            .collect()
    }

    /// Lists only persistent parameters (applied at boot).
    pub fn persistent_params(&self) -> Vec<&SysctlParam> {
        self.params.values().filter(|p| p.persistent).collect()
    }
}

impl Default for SysctlConfig {
    fn default() -> Self {
        Self::new()
    }
}

/// Sysctl manager with JSON persistence.
pub struct SysctlManager {
    pub config: SysctlConfig,
    pub config_path: PathBuf,
}

impl SysctlManager {
    /// Creates a new manager, loading state from disk if present.
    pub fn new(config_path: PathBuf) -> Result<Self, SysctlError> {
        let config = if config_path.exists() {
            let content = fs::read_to_string(&config_path)?;
            serde_json::from_str(&content)?
        } else {
            SysctlConfig::new()
        };
        Ok(Self {
            config,
            config_path,
        })
    }

    /// Persists configuration to disk.
    pub fn save(&self) -> Result<(), SysctlError> {
        if let Some(parent) = self.config_path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(&self.config)?;
        fs::write(&self.config_path, json)?;
        Ok(())
    }

    /// Sets a parameter value.
    pub fn set(&mut self, name: &str, value: &str) -> Result<(), SysctlError> {
        self.config.set(name, value)
    }

    /// Gets a parameter value.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.config.get(name)
    }

    /// Removes a parameter.
    pub fn remove(&mut self, name: &str) -> bool {
        self.config.remove(name)
    }

    /// Lists parameters with optional prefix filter.
    pub fn list(&self, prefix: Option<&str>) -> Vec<&SysctlParam> {
        self.config.list(prefix)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn test_valid_names() {
        assert!(SysctlParam::validate_name("net.ipv4.ip_forward").is_ok());
        assert!(SysctlParam::validate_name("kernel.hostname").is_ok());
        assert!(SysctlParam::validate_name("vm.swappiness").is_ok());
    }

    #[test]
    fn test_invalid_names() {
        assert!(SysctlParam::validate_name("").is_err());
        assert!(SysctlParam::validate_name(".foo").is_err());
        assert!(SysctlParam::validate_name("foo.").is_err());
        assert!(SysctlParam::validate_name("foo bar").is_err());
        assert!(SysctlParam::validate_name("foo/bar").is_err());
    }

    #[test]
    fn test_param_creation() {
        let p = SysctlParam::new("net.ipv4.ip_forward".to_string(), "0".to_string()).unwrap();
        assert_eq!(p.name, "net.ipv4.ip_forward");
        assert_eq!(p.param_type, ParamType::Boolean);
        assert!(p.persistent);
    }

    #[test]
    fn test_boolean_validation() {
        let mut p = SysctlParam::new("kernel.printk".to_string(), "1".to_string()).unwrap();
        p.param_type = ParamType::Boolean;
        assert!(p.set_value("0".to_string()).is_ok());
        assert!(p.set_value("1".to_string()).is_ok());
        assert!(p.set_value("2".to_string()).is_err());
    }

    #[test]
    fn test_integer_bounds() {
        let mut p = SysctlParam::new("vm.swappiness".to_string(), "60".to_string()).unwrap();
        p.set_bounds(Some(0), Some(200));
        assert!(p.set_value("100".to_string()).is_ok());
        assert!(p.set_value("-1".to_string()).is_err());
        assert!(p.set_value("300".to_string()).is_err());
    }

    #[test]
    fn test_config_set_get() {
        let mut config = SysctlConfig::new();
        config.set("kernel.hostname", "sigmaos").unwrap();
        config.set("net.ipv4.ip_forward", "1").unwrap();

        assert_eq!(config.get("kernel.hostname"), Some("sigmaos"));
        assert_eq!(config.get("net.ipv4.ip_forward"), Some("1"));
        assert_eq!(config.get("missing"), None);
    }

    #[test]
    fn test_config_list_prefix() {
        let mut config = SysctlConfig::new();
        config.set("net.ipv4.ip_forward", "1").unwrap();
        config.set("net.ipv4.tcp_syncookies", "1").unwrap();
        config.set("kernel.hostname", "x").unwrap();

        let net = config.list(Some("net."));
        assert_eq!(net.len(), 2);
        let all = config.list(None);
        assert_eq!(all.len(), 3);
    }

    #[test]
    fn test_persistent_params() {
        let mut config = SysctlConfig::new();
        config.set("a.b", "1").unwrap();
        config.set("c.d", "2").unwrap();
        if let Some(p) = config.params.get_mut("c.d") {
            p.set_transient();
        }

        assert_eq!(config.persistent_params().len(), 1);
    }

    #[test]
    fn test_manager_persistence() {
        let temp_dir = tempdir().unwrap();
        let path = temp_dir.path().join("sysctl.json");
        let mut manager = SysctlManager::new(path.clone()).unwrap();
        manager.set("kernel.hostname", "sigmaos").unwrap();
        manager.save().unwrap();

        let loaded = SysctlManager::new(path).unwrap();
        assert_eq!(loaded.get("kernel.hostname"), Some("sigmaos"));
    }

    #[test]
    fn test_remove_param() {
        let mut manager =
            SysctlManager::new(PathBuf::from("/tmp/nonexistent-sysctl-test.json")).unwrap();
        manager.set("x.y", "1").unwrap();
        assert!(manager.remove("x.y"));
        assert!(!manager.remove("x.y"));
    }
}
