//! Recovery-only startup and verified local database backup handling.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use chrono::Utc;
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;

use crate::db::verify_database_file;

const DATABASE_FILE: &str = "debrix.db";
const BACKUP_DIRECTORY: &str = "recovery";
const LATEST_BACKUP_FILE: &str = "debrix-latest.db";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StartupRecoveryStatus {
    Healthy,
    Degraded,
    RecoveryRequired,
    RestartRequired,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupRecoverySnapshot {
    pub status: StartupRecoveryStatus,
    pub code: Option<String>,
    pub message: String,
    pub backup_available: bool,
    pub backup_age_seconds: Option<u64>,
    pub backup_bytes: Option<u64>,
    pub source_preserved: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryBackupInspection {
    pub status: &'static str,
    pub age_seconds: u64,
    pub bytes: u64,
}

#[derive(Clone)]
pub struct StartupRecoveryState {
    data_dir: PathBuf,
    snapshot: Arc<Mutex<StartupRecoverySnapshot>>,
}

impl StartupRecoveryState {
    pub fn healthy(data_dir: PathBuf) -> Self {
        let metadata = backup_metadata(&backup_path_for(&data_dir));
        Self::from_snapshot(
            data_dir,
            StartupRecoverySnapshot {
                status: StartupRecoveryStatus::Healthy,
                code: None,
                message: "Local evidence storage passed startup checks.".to_string(),
                backup_available: metadata.is_some(),
                backup_age_seconds: metadata.map(|(age, _)| age),
                backup_bytes: metadata.map(|(_, bytes)| bytes),
                source_preserved: true,
            },
        )
    }

    pub fn degraded(data_dir: PathBuf, code: &str, message: &str) -> Self {
        Self::from_snapshot(
            data_dir.clone(),
            snapshot_for(
                &data_dir,
                StartupRecoveryStatus::Degraded,
                Some(code),
                message,
            ),
        )
    }

    pub fn recovery_required(data_dir: PathBuf, code: &str, message: &str) -> Self {
        Self::from_snapshot(
            data_dir.clone(),
            snapshot_for(
                &data_dir,
                StartupRecoveryStatus::RecoveryRequired,
                Some(code),
                message,
            ),
        )
    }

    fn from_snapshot(data_dir: PathBuf, snapshot: StartupRecoverySnapshot) -> Self {
        Self {
            data_dir,
            snapshot: Arc::new(Mutex::new(snapshot)),
        }
    }

    pub fn snapshot(&self) -> StartupRecoverySnapshot {
        let mut snapshot = self.snapshot.lock().expect("recovery snapshot").clone();
        let metadata = backup_metadata(&backup_path_for(&self.data_dir));
        snapshot.backup_available = metadata.is_some();
        snapshot.backup_age_seconds = metadata.map(|(age, _)| age);
        snapshot.backup_bytes = metadata.map(|(_, bytes)| bytes);
        snapshot
    }

    pub fn restore_latest_backup(&self) -> Result<StartupRecoverySnapshot, String> {
        let current = self.snapshot();
        if current.status != StartupRecoveryStatus::RecoveryRequired {
            return Err("RECOVERY_RESTORE_NOT_ALLOWED".to_string());
        }
        let backup_path = backup_path_for(&self.data_dir);
        verify_database_file(&backup_path).map_err(|_| "RECOVERY_BACKUP_INVALID".to_string())?;

        let restore_temp = self.data_dir.join("debrix.restore.tmp");
        if restore_temp.exists() {
            fs::remove_file(&restore_temp)
                .map_err(|_| "RECOVERY_INTERRUPTED_TEMP_UNAVAILABLE".to_string())?;
        }
        backup_database(&backup_path, &restore_temp)?;
        verify_database_file(&restore_temp)
            .map_err(|_| "RECOVERY_RESTORED_COPY_INVALID".to_string())?;

        let quarantine = self.data_dir.join(BACKUP_DIRECTORY).join(format!(
            "quarantine-{}",
            Utc::now().format("%Y%m%dT%H%M%SZ")
        ));
        fs::create_dir_all(&quarantine)
            .map_err(|_| "RECOVERY_QUARANTINE_CREATE_FAILED".to_string())?;

        let database_path = self.data_dir.join(DATABASE_FILE);
        let mut moved = Vec::new();
        for suffix in ["", "-wal", "-shm"] {
            let source = self.data_dir.join(format!("{DATABASE_FILE}{suffix}"));
            if !source.exists() {
                continue;
            }
            let destination = quarantine.join(format!("{DATABASE_FILE}{suffix}"));
            if let Err(_error) = fs::rename(&source, &destination) {
                restore_moved_files(&moved);
                let _ = fs::remove_file(&restore_temp);
                return Err("RECOVERY_SOURCE_QUARANTINE_FAILED".to_string());
            }
            moved.push((destination, source));
        }

        if let Err(_error) = fs::rename(&restore_temp, &database_path) {
            restore_moved_files(&moved);
            let _ = fs::remove_file(&restore_temp);
            return Err("RECOVERY_RESTORE_PROMOTION_FAILED".to_string());
        }

        let next = snapshot_for(
            &self.data_dir,
            StartupRecoveryStatus::RestartRequired,
            Some("RECOVERY_RESTART_REQUIRED"),
            "The verified backup was restored. Restart Debrix to reopen local evidence.",
        );
        *self.snapshot.lock().expect("recovery snapshot") = next.clone();
        Ok(next)
    }

    pub fn inspect_latest_backup(&self) -> Result<RecoveryBackupInspection, String> {
        let path = backup_path_for(&self.data_dir);
        verify_database_file(&path).map_err(|_| {
            if path.is_file() {
                "RECOVERY_BACKUP_INVALID".to_string()
            } else {
                "RECOVERY_BACKUP_UNAVAILABLE".to_string()
            }
        })?;
        let (age_seconds, bytes) =
            backup_metadata(&path).ok_or_else(|| "RECOVERY_BACKUP_UNAVAILABLE".to_string())?;
        Ok(RecoveryBackupInspection {
            status: "VERIFIED",
            age_seconds,
            bytes,
        })
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}

pub fn backup_path_for(data_dir: &Path) -> PathBuf {
    data_dir.join(BACKUP_DIRECTORY).join(LATEST_BACKUP_FILE)
}

fn snapshot_for(
    data_dir: &Path,
    status: StartupRecoveryStatus,
    code: Option<&str>,
    message: &str,
) -> StartupRecoverySnapshot {
    let metadata = backup_metadata(&backup_path_for(data_dir));
    StartupRecoverySnapshot {
        status,
        code: code.map(str::to_string),
        message: message.to_string(),
        backup_available: metadata.is_some(),
        backup_age_seconds: metadata.map(|(age, _)| age),
        backup_bytes: metadata.map(|(_, bytes)| bytes),
        source_preserved: true,
    }
}

fn backup_metadata(path: &Path) -> Option<(u64, u64)> {
    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() {
        return None;
    }
    let modified = metadata.modified().ok()?;
    let age = SystemTime::now()
        .duration_since(modified)
        .unwrap_or(Duration::ZERO)
        .as_secs();
    Some((age, metadata.len()))
}

fn backup_database(source_path: &Path, destination_path: &Path) -> Result<(), String> {
    let source = Connection::open_with_flags(source_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|_| "RECOVERY_BACKUP_OPEN_FAILED".to_string())?;
    let mut destination = Connection::open(destination_path)
        .map_err(|_| "RECOVERY_DESTINATION_CREATE_FAILED".to_string())?;
    let backup = Backup::new(&source, &mut destination)
        .map_err(|_| "RECOVERY_BACKUP_INIT_FAILED".to_string())?;
    backup
        .run_to_completion(128, Duration::from_millis(5), None)
        .map_err(|_| "RECOVERY_BACKUP_COPY_FAILED".to_string())
}

fn restore_moved_files(moved: &[(PathBuf, PathBuf)]) {
    for (quarantined, original) in moved.iter().rev() {
        if quarantined.exists() && !original.exists() {
            let _ = fs::rename(quarantined, original);
        }
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;
    use tempfile::tempdir;

    use super::*;
    use crate::db::Db;

    #[test]
    fn restore_preserves_the_failed_source_and_requires_restart() {
        let root = tempdir().unwrap();
        let data_dir = root.path().to_path_buf();
        let healthy_path = data_dir.join(DATABASE_FILE);
        let healthy = Db::open(&healthy_path).unwrap();
        healthy
            .create_verified_backup(&backup_path_for(&data_dir))
            .unwrap();
        drop(healthy);

        fs::write(&healthy_path, b"not sqlite").unwrap();
        let state = StartupRecoveryState::recovery_required(
            data_dir.clone(),
            "DATABASE_INTEGRITY_FAILED",
            "Local evidence could not be verified.",
        );
        let restored = state.restore_latest_backup().unwrap();

        assert_eq!(restored.status, StartupRecoveryStatus::RestartRequired);
        assert!(verify_database_file(&healthy_path).is_ok());
        let quarantine = data_dir.join(BACKUP_DIRECTORY);
        let preserved = fs::read_dir(quarantine)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .any(|entry| entry.path().join(DATABASE_FILE).exists());
        assert!(preserved);
    }

    #[test]
    fn invalid_backup_never_moves_the_failed_database() {
        let root = tempdir().unwrap();
        let data_dir = root.path().to_path_buf();
        let database_path = data_dir.join(DATABASE_FILE);
        fs::write(&database_path, b"failed source").unwrap();
        fs::create_dir_all(data_dir.join(BACKUP_DIRECTORY)).unwrap();
        fs::write(backup_path_for(&data_dir), b"invalid backup").unwrap();
        let state = StartupRecoveryState::recovery_required(
            data_dir,
            "DATABASE_INTEGRITY_FAILED",
            "Local evidence could not be verified.",
        );

        assert_eq!(
            state.restore_latest_backup().unwrap_err(),
            "RECOVERY_BACKUP_INVALID"
        );
        assert_eq!(fs::read(&database_path).unwrap(), b"failed source");
    }

    #[test]
    fn healthy_snapshot_reports_only_bounded_backup_metadata() {
        let root = tempdir().unwrap();
        let data_dir = root.path().to_path_buf();
        let db = Db::open(&data_dir.join(DATABASE_FILE)).unwrap();
        db.create_verified_backup(&backup_path_for(&data_dir))
            .unwrap();

        let snapshot = StartupRecoveryState::healthy(data_dir).snapshot();
        assert_eq!(snapshot.status, StartupRecoveryStatus::Healthy);
        assert!(snapshot.backup_available);
        assert!(snapshot.backup_bytes.is_some_and(|bytes| bytes > 0));
        let serialized = serde_json::to_string(&snapshot).unwrap();
        assert!(!serialized.contains(root.path().to_string_lossy().as_ref()));
    }

    #[test]
    fn snapshot_does_not_claim_a_backup_after_it_is_removed() {
        let root = tempdir().unwrap();
        let data_dir = root.path().to_path_buf();
        let db = Db::open(&data_dir.join(DATABASE_FILE)).unwrap();
        let backup = backup_path_for(&data_dir);
        db.create_verified_backup(&backup).unwrap();
        let state = StartupRecoveryState::healthy(data_dir);
        assert!(state.snapshot().backup_available);

        fs::remove_file(backup).unwrap();
        let snapshot = state.snapshot();
        assert!(!snapshot.backup_available);
        assert_eq!(snapshot.backup_age_seconds, None);
        assert_eq!(snapshot.backup_bytes, None);
    }

    #[test]
    fn backup_inspection_is_closed_bounded_and_rejects_tampering() {
        let root = tempdir().unwrap();
        let data_dir = root.path().to_path_buf();
        let db = Db::open(&data_dir.join(DATABASE_FILE)).unwrap();
        let backup = backup_path_for(&data_dir);
        db.create_verified_backup(&backup).unwrap();
        let state = StartupRecoveryState::healthy(data_dir);

        let inspection = state.inspect_latest_backup().unwrap();
        assert_eq!(inspection.status, "VERIFIED");
        assert!(inspection.bytes > 0);
        let serialized = serde_json::to_string(&inspection).unwrap();
        assert!(!serialized.contains(root.path().to_string_lossy().as_ref()));

        fs::write(backup, b"tampered").unwrap();
        assert_eq!(
            state.inspect_latest_backup().unwrap_err(),
            "RECOVERY_BACKUP_INVALID"
        );
    }

    #[test]
    fn interrupted_restore_temp_is_replaced_only_after_backup_verification() {
        let root = tempdir().unwrap();
        let data_dir = root.path().to_path_buf();
        let db = Db::open(&data_dir.join(DATABASE_FILE)).unwrap();
        db.create_verified_backup(&backup_path_for(&data_dir))
            .unwrap();
        drop(db);
        fs::write(data_dir.join(DATABASE_FILE), b"failed source").unwrap();
        fs::write(data_dir.join("debrix.restore.tmp"), b"interrupted").unwrap();

        let state = StartupRecoveryState::recovery_required(
            data_dir.clone(),
            "DATABASE_INTEGRITY_FAILED",
            "Local evidence could not be verified.",
        );
        state.restore_latest_backup().unwrap();
        let connection = Connection::open(data_dir.join(DATABASE_FILE)).unwrap();
        let quick_check: String = connection
            .query_row("PRAGMA quick_check", [], |row| row.get(0))
            .unwrap();
        assert_eq!(quick_check, "ok");
    }
}
