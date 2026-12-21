use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const BACKUP_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileBackup {
    pub schema_version: u32,
    pub profile_name: String,
    pub created_unix_sec: u64,
    pub basic_ini_raw: String,
    pub had_stream_encoder_json: bool,
    pub stream_encoder_raw: String,
    pub had_record_encoder_json: bool,
    pub record_encoder_raw: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupStatus {
    pub exists: bool,
    pub profile_name: String,
    pub created_unix_sec: u64,
}

fn sanitize_profile_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    for c in name.chars() {
        if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
            out.push(c);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "default".to_string()
    } else {
        trimmed.chars().take(64).collect()
    }
}

fn backup_file_path(backup_dir: &Path, profile_name: &str) -> PathBuf {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in profile_name.as_bytes() {
        hash ^= b as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    let safe = sanitize_profile_filename(profile_name);
    backup_dir.join(format!("{safe}_{hash:08x}.json"))
}

pub fn save_backup(backup_dir: &Path, mut backup: ProfileBackup) -> Result<PathBuf, String> {
    if backup.profile_name.trim().is_empty() {
        return Err("Profile name is empty.".to_string());
    }
    fs::create_dir_all(backup_dir).map_err(|e| format!("Failed to create backup dir: {e}"))?;
    backup.schema_version = BACKUP_SCHEMA_VERSION;
    let path = backup_file_path(backup_dir, &backup.profile_name);
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(&backup)
        .map_err(|e| format!("Failed to serialize backup: {e}"))?;
    fs::write(&tmp, json.as_bytes()).map_err(|e| format!("Failed to write backup tmp: {e}"))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&tmp, &path).map_err(|e| format!("Failed to commit backup atomically: {e}"))?;
    Ok(path)
}

pub fn load_backup(backup_dir: &Path, profile_name: &str) -> Result<ProfileBackup, String> {
    let path = backup_file_path(backup_dir, profile_name);
    if !path.exists() {
        return Err(format!("No backup found for profile '{profile_name}'."));
    }
    let raw = fs::read_to_string(&path).map_err(|e| format!("Failed to read backup: {e}"))?;
    let parsed: ProfileBackup =
        serde_json::from_str(&raw).map_err(|e| format!("Backup file is invalid: {e}"))?;
    Ok(parsed)
}

pub fn backup_status(backup_dir: &Path, profile_name: &str) -> BackupStatus {
    match load_backup(backup_dir, profile_name) {
        Ok(b) => BackupStatus {
            exists: true,
            profile_name: b.profile_name,
            created_unix_sec: b.created_unix_sec,
        },
        Err(_) => BackupStatus {
            exists: false,
            profile_name: profile_name.to_string(),
            created_unix_sec: 0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn saves_checks_status_and_loads_backup_atomically() {
        let dir = std::env::temp_dir().join(format!(
            "obs_autoconfig_bak_test_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let b = ProfileBackup {
            schema_version: 1,
            profile_name: "My Main / Profile".into(),
            created_unix_sec: 1_797_812_000,
            basic_ini_raw: "[Output]\nMode=Simple\n".into(),
            had_stream_encoder_json: false,
            stream_encoder_raw: String::new(),
            had_record_encoder_json: true,
            record_encoder_raw: r#"{"rate_control":"CQP","cqp":20}"#.into(),
        };
        save_backup(&dir, b).unwrap();
        let st = backup_status(&dir, "My Main / Profile");
        assert!(st.exists);
        assert_eq!(st.created_unix_sec, 1_797_812_000);
        let loaded = load_backup(&dir, "My Main / Profile").unwrap();
        assert!(loaded.basic_ini_raw.contains("Mode=Simple"));
        assert!(!loaded.had_stream_encoder_json);
        assert!(loaded.had_record_encoder_json);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reports_error_for_empty_profile_missing_backup_and_corrupt_json() {
        let dir = std::env::temp_dir().join(format!(
            "obs_autoconfig_bak_err_{}",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let empty = ProfileBackup {
            schema_version: 1,
            profile_name: "   ".into(),
            created_unix_sec: 1,
            basic_ini_raw: String::new(),
            had_stream_encoder_json: false,
            stream_encoder_raw: String::new(),
            had_record_encoder_json: false,
            record_encoder_raw: String::new(),
        };
        assert!(save_backup(&dir, empty).is_err());
        assert!(load_backup(&dir, "DoesNotExist").is_err());
        assert!(!backup_status(&dir, "DoesNotExist").exists);

        fs::create_dir_all(&dir).unwrap();
        let bad_path = backup_file_path(&dir, "Corrupt");
        fs::write(&bad_path, "{ not valid json").unwrap();
        assert!(load_backup(&dir, "Corrupt").is_err());
        assert!(!backup_status(&dir, "Corrupt").exists);
        let _ = fs::remove_dir_all(&dir);
    }
}
