//! Rollback-safe preparation of the permanent macOS application-data root.

use crate::payloads::{sha256_hex, BlobStore, DEFAULT_MAX_PAYLOAD_BYTES};
use chrono::Utc;
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::Serialize;
use std::fmt;
use std::fs;
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;

pub const LEGACY_IDENTIFIER: &str = "com.debrix.app";
pub const PERMANENT_IDENTIFIER: &str = "io.debrix.app";
const DATABASE_FILE: &str = "debrix.db";
const PAYLOADS_DIR: &str = "payloads";
const SETTINGS_FILE: &str = "settings.json";
const MIGRATION_MARKER: &str = ".debrix-data-root-migration.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataRootPreparation {
    Created,
    Existing,
    Migrated,
}

#[derive(Debug)]
pub struct DataRootError {
    code: &'static str,
    detail: String,
}

impl DataRootError {
    fn new(code: &'static str, detail: impl Into<String>) -> Self {
        Self {
            code,
            detail: detail.into(),
        }
    }

    /// A stable, actionable diagnostic that is safe to surface during startup.
    pub fn recovery_diagnostic(&self) -> String {
        format!(
            "Desktop data migration stopped safely ({}). The legacy workspace was left untouched. \
             Do not delete either Debrix data folder; retry launch or contact support with this code. {}",
            self.code, self.detail
        )
    }
}

impl fmt::Display for DataRootError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.recovery_diagnostic())
    }
}

impl std::error::Error for DataRootError {}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MigrationMarker {
    version: u32,
    completed_at: String,
    source_identifier: &'static str,
    destination_identifier: &'static str,
    payload_count: usize,
}

pub fn prepare_data_root(destination: &Path) -> Result<DataRootPreparation, DataRootError> {
    if destination.exists() {
        if destination.is_dir() {
            return Ok(DataRootPreparation::Existing);
        }
        return Err(DataRootError::new(
            "DESTINATION_NOT_DIRECTORY",
            "The permanent data-root path is not a directory.",
        ));
    }

    let parent = destination.parent().ok_or_else(|| {
        DataRootError::new(
            "INVALID_DESTINATION",
            "The permanent data root has no parent directory.",
        )
    })?;
    fs::create_dir_all(parent).map_err(|error| {
        DataRootError::new(
            "CREATE_PARENT_FAILED",
            format!("Could not prepare the parent directory: {error}"),
        )
    })?;

    let legacy = parent.join(LEGACY_IDENTIFIER);
    if !legacy.exists() {
        fs::create_dir(destination).map_err(|error| {
            DataRootError::new(
                "CREATE_DESTINATION_FAILED",
                format!("Could not create the permanent data root: {error}"),
            )
        })?;
        return Ok(DataRootPreparation::Created);
    }
    if !legacy.is_dir() {
        return Err(DataRootError::new(
            "LEGACY_NOT_DIRECTORY",
            "The legacy data-root path is not a directory.",
        ));
    }

    migrate_legacy_root(&legacy, destination, parent)
}

fn migrate_legacy_root(
    legacy: &Path,
    destination: &Path,
    parent: &Path,
) -> Result<DataRootPreparation, DataRootError> {
    let temp = parent.join(format!(
        ".{PERMANENT_IDENTIFIER}.migration-{}",
        Uuid::new_v4()
    ));
    fs::create_dir(&temp).map_err(|error| {
        DataRootError::new(
            "CREATE_TEMP_FAILED",
            format!("Could not create the migration workspace: {error}"),
        )
    })?;

    let result = perform_migration(legacy, destination, &temp);
    if let Err(error) = result {
        // This directory was created by this invocation and the authoritative
        // legacy root remains untouched. A crash may leave an older temporary
        // directory, which future attempts deliberately ignore.
        let _ = fs::remove_dir_all(&temp);
        return Err(error);
    }

    fs::rename(&temp, destination).map_err(|error| {
        DataRootError::new(
            "ATOMIC_PROMOTION_FAILED",
            format!("Could not promote the verified migration: {error}"),
        )
    })?;
    Ok(DataRootPreparation::Migrated)
}

fn perform_migration(legacy: &Path, destination: &Path, temp: &Path) -> Result<(), DataRootError> {
    backup_database(&legacy.join(DATABASE_FILE), &temp.join(DATABASE_FILE))?;

    let legacy_settings = legacy.join(SETTINGS_FILE);
    if legacy_settings.exists() {
        copy_regular_file(&legacy_settings, &temp.join(SETTINGS_FILE))?;
    }

    let legacy_payloads = legacy.join(PAYLOADS_DIR);
    let temp_payloads = temp.join(PAYLOADS_DIR);
    if legacy_payloads.exists() {
        copy_payload_objects(&legacy_payloads, &temp_payloads)?;
    } else {
        fs::create_dir(&temp_payloads).map_err(|error| {
            DataRootError::new(
                "CREATE_PAYLOAD_DIR_FAILED",
                format!("Could not create the payload directory: {error}"),
            )
        })?;
    }

    let payload_count =
        verify_and_retarget_database(&temp.join(DATABASE_FILE), destination, &temp_payloads)?;
    let marker = MigrationMarker {
        version: 1,
        completed_at: Utc::now().to_rfc3339(),
        source_identifier: LEGACY_IDENTIFIER,
        destination_identifier: PERMANENT_IDENTIFIER,
        payload_count,
    };
    let marker_bytes = serde_json::to_vec_pretty(&marker).map_err(|error| {
        DataRootError::new(
            "MARKER_SERIALIZATION_FAILED",
            format!("Could not prepare the migration marker: {error}"),
        )
    })?;
    fs::write(temp.join(MIGRATION_MARKER), marker_bytes).map_err(|error| {
        DataRootError::new(
            "MARKER_WRITE_FAILED",
            format!("Could not persist the migration marker: {error}"),
        )
    })?;
    Ok(())
}

fn backup_database(source_path: &Path, destination_path: &Path) -> Result<(), DataRootError> {
    if !source_path.is_file() {
        return Err(DataRootError::new(
            "LEGACY_DATABASE_MISSING",
            "The legacy database is missing.",
        ));
    }
    let source = Connection::open_with_flags(source_path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|error| {
            DataRootError::new(
                "LEGACY_DATABASE_OPEN_FAILED",
                format!("Could not open the legacy database: {error}"),
            )
        })?;
    let mut destination = Connection::open(destination_path).map_err(|error| {
        DataRootError::new(
            "DESTINATION_DATABASE_OPEN_FAILED",
            format!("Could not create the destination database: {error}"),
        )
    })?;
    let backup = Backup::new(&source, &mut destination).map_err(|error| {
        DataRootError::new(
            "DATABASE_BACKUP_INIT_FAILED",
            format!("Could not initialize the SQLite backup: {error}"),
        )
    })?;
    backup
        .run_to_completion(128, Duration::from_millis(5), None)
        .map_err(|error| {
            DataRootError::new(
                "DATABASE_BACKUP_FAILED",
                format!("Could not transfer the SQLite database: {error}"),
            )
        })
}

fn copy_payload_objects(source: &Path, destination: &Path) -> Result<(), DataRootError> {
    if !source.is_dir() {
        return Err(DataRootError::new(
            "LEGACY_PAYLOADS_NOT_DIRECTORY",
            "The legacy payload path is not a directory.",
        ));
    }
    fs::create_dir(destination).map_err(|error| {
        DataRootError::new(
            "CREATE_PAYLOAD_DIR_FAILED",
            format!("Could not create the payload directory: {error}"),
        )
    })?;
    for entry in fs::read_dir(source).map_err(|error| {
        DataRootError::new(
            "READ_PAYLOAD_DIR_FAILED",
            format!("Could not enumerate legacy payloads: {error}"),
        )
    })? {
        let entry = entry.map_err(|error| {
            DataRootError::new(
                "READ_PAYLOAD_ENTRY_FAILED",
                format!("Could not inspect a legacy payload: {error}"),
            )
        })?;
        let file_type = entry.file_type().map_err(|error| {
            DataRootError::new(
                "READ_PAYLOAD_TYPE_FAILED",
                format!("Could not inspect a legacy payload type: {error}"),
            )
        })?;
        if !file_type.is_file() {
            return Err(DataRootError::new(
                "UNEXPECTED_PAYLOAD_OBJECT",
                "The legacy payload directory contains a non-file object.",
            ));
        }
        let name = entry.file_name();
        copy_regular_file(&entry.path(), &destination.join(name))?;
    }
    Ok(())
}

fn copy_regular_file(source: &Path, destination: &Path) -> Result<(), DataRootError> {
    let metadata = fs::symlink_metadata(source).map_err(|error| {
        DataRootError::new(
            "SOURCE_FILE_INSPECTION_FAILED",
            format!("Could not inspect a source file: {error}"),
        )
    })?;
    if !metadata.file_type().is_file() {
        return Err(DataRootError::new(
            "SOURCE_NOT_REGULAR_FILE",
            "A migration source is not a regular file.",
        ));
    }
    fs::copy(source, destination).map_err(|error| {
        DataRootError::new(
            "FILE_COPY_FAILED",
            format!("Could not copy a migration file: {error}"),
        )
    })?;
    Ok(())
}

fn verify_and_retarget_database(
    database_path: &Path,
    permanent_root: &Path,
    payloads_root: &Path,
) -> Result<usize, DataRootError> {
    let connection = Connection::open(database_path).map_err(|error| {
        DataRootError::new(
            "COPIED_DATABASE_OPEN_FAILED",
            format!("Could not open the copied database: {error}"),
        )
    })?;
    let quick_check: String = connection
        .query_row("PRAGMA quick_check", [], |row| row.get(0))
        .map_err(|error| {
            DataRootError::new(
                "DATABASE_QUICK_CHECK_FAILED",
                format!("Could not verify the copied database: {error}"),
            )
        })?;
    if quick_check != "ok" {
        return Err(DataRootError::new(
            "DATABASE_CORRUPT",
            "SQLite integrity verification did not return ok.",
        ));
    }

    let payload_table_exists: Option<i64> = connection
        .query_row(
            "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'payloads'",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| {
            DataRootError::new(
                "PAYLOAD_SCHEMA_CHECK_FAILED",
                format!("Could not inspect the copied payload schema: {error}"),
            )
        })?;
    if payload_table_exists.is_none() {
        return Ok(0);
    }

    let mut statement = connection
        .prepare("SELECT sha256 FROM payloads ORDER BY sha256")
        .map_err(|error| {
            DataRootError::new(
                "PAYLOAD_LIST_FAILED",
                format!("Could not enumerate referenced payloads: {error}"),
            )
        })?;
    let shas = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| {
            DataRootError::new(
                "PAYLOAD_LIST_FAILED",
                format!("Could not read referenced payloads: {error}"),
            )
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| {
            DataRootError::new(
                "PAYLOAD_LIST_FAILED",
                format!("Could not decode referenced payloads: {error}"),
            )
        })?;
    drop(statement);

    let store = BlobStore::open(payloads_root.to_path_buf(), DEFAULT_MAX_PAYLOAD_BYTES).map_err(
        |error| {
            DataRootError::new(
                "PAYLOAD_STORE_OPEN_FAILED",
                format!("Could not open the copied payload store: {error}"),
            )
        },
    )?;
    for sha in &shas {
        if sha.len() != 64
            || !sha
                .bytes()
                .all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
        {
            return Err(DataRootError::new(
                "INVALID_PAYLOAD_HASH",
                "The database contains an invalid payload hash.",
            ));
        }
        let bytes = store.read_uncompressed(sha).map_err(|_| {
            DataRootError::new(
                "PAYLOAD_MISSING_OR_UNREADABLE",
                "A database-referenced payload is missing or unreadable.",
            )
        })?;
        if sha256_hex(&bytes) != *sha {
            return Err(DataRootError::new(
                "PAYLOAD_HASH_MISMATCH",
                "A copied payload failed SHA-256 verification.",
            ));
        }
    }

    let permanent_payloads = permanent_root.join(PAYLOADS_DIR);
    let transaction = connection.unchecked_transaction().map_err(|error| {
        DataRootError::new(
            "PAYLOAD_PATH_TRANSACTION_FAILED",
            format!("Could not begin the payload path update: {error}"),
        )
    })?;
    for sha in &shas {
        let path = permanent_payloads
            .join(format!("{sha}.json.gz"))
            .to_string_lossy()
            .to_string();
        transaction
            .execute(
                "UPDATE payloads SET path = ?2 WHERE sha256 = ?1",
                (sha, path),
            )
            .map_err(|error| {
                DataRootError::new(
                    "PAYLOAD_PATH_UPDATE_FAILED",
                    format!("Could not retarget a copied payload: {error}"),
                )
            })?;
    }
    transaction.commit().map_err(|error| {
        DataRootError::new(
            "PAYLOAD_PATH_COMMIT_FAILED",
            format!("Could not commit copied payload paths: {error}"),
        )
    })?;
    Ok(shas.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::payloads::BlobStore;
    use rusqlite::params;
    use std::path::PathBuf;
    use tempfile::TempDir;

    fn roots() -> (TempDir, PathBuf, PathBuf) {
        let parent = TempDir::new().unwrap();
        let legacy = parent.path().join(LEGACY_IDENTIFIER);
        let destination = parent.path().join(PERMANENT_IDENTIFIER);
        (parent, legacy, destination)
    }

    fn create_legacy(legacy: &Path, payload: Option<&[u8]>) -> Option<String> {
        fs::create_dir_all(legacy).unwrap();
        let connection = Connection::open(legacy.join(DATABASE_FILE)).unwrap();
        connection
            .execute_batch(
                "CREATE TABLE payloads (
                    sha256 TEXT PRIMARY KEY,
                    path TEXT NOT NULL,
                    bytes INTEGER NOT NULL
                );",
            )
            .unwrap();
        let payload = payload?;
        let store = BlobStore::open(legacy.join(PAYLOADS_DIR), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let (sha, bytes) = store.put_uncompressed(payload).unwrap();
        let path = store.path_for_sha(&sha).to_string_lossy().to_string();
        connection
            .execute(
                "INSERT INTO payloads (sha256, path, bytes) VALUES (?1, ?2, ?3)",
                params![sha, path, bytes],
            )
            .unwrap();
        Some(sha)
    }

    #[test]
    fn creates_new_root_when_neither_root_exists() {
        let (_parent, _legacy, destination) = roots();
        assert_eq!(
            prepare_data_root(&destination).unwrap(),
            DataRootPreparation::Created
        );
        assert!(destination.is_dir());
    }

    #[test]
    fn existing_new_root_is_authoritative_even_when_legacy_exists() {
        let (_parent, legacy, destination) = roots();
        fs::create_dir_all(&legacy).unwrap();
        fs::create_dir_all(&destination).unwrap();
        fs::write(destination.join("authoritative"), b"new").unwrap();
        assert_eq!(
            prepare_data_root(&destination).unwrap(),
            DataRootPreparation::Existing
        );
        assert_eq!(fs::read(destination.join("authoritative")).unwrap(), b"new");
    }

    #[test]
    fn migrates_database_settings_and_verified_payloads() {
        let (_parent, legacy, destination) = roots();
        let sha = create_legacy(&legacy, Some(b"forensic payload")).unwrap();
        fs::write(legacy.join(SETTINGS_FILE), br#"{"mocksEnabled":false}"#).unwrap();

        assert_eq!(
            prepare_data_root(&destination).unwrap(),
            DataRootPreparation::Migrated
        );
        assert!(legacy.is_dir());
        assert!(destination.join(MIGRATION_MARKER).is_file());
        assert_eq!(
            fs::read(destination.join(SETTINGS_FILE)).unwrap(),
            br#"{"mocksEnabled":false}"#
        );
        let connection = Connection::open(destination.join(DATABASE_FILE)).unwrap();
        let stored_path: String = connection
            .query_row(
                "SELECT path FROM payloads WHERE sha256 = ?1",
                [&sha],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(
            PathBuf::from(stored_path),
            destination
                .join(PAYLOADS_DIR)
                .join(format!("{sha}.json.gz"))
        );
    }

    #[test]
    fn corrupt_database_fails_without_creating_destination() {
        let (_parent, legacy, destination) = roots();
        fs::create_dir_all(&legacy).unwrap();
        fs::write(legacy.join(DATABASE_FILE), b"not sqlite").unwrap();
        let error = prepare_data_root(&destination).unwrap_err();
        assert!(error.to_string().contains("DATABASE"));
        assert!(!destination.exists());
        assert!(legacy.join(DATABASE_FILE).is_file());
    }

    #[test]
    fn missing_payload_fails_without_creating_destination() {
        let (_parent, legacy, destination) = roots();
        let sha = create_legacy(&legacy, Some(b"must survive")).unwrap();
        fs::remove_file(legacy.join(PAYLOADS_DIR).join(format!("{sha}.json.gz"))).unwrap();
        let error = prepare_data_root(&destination).unwrap_err();
        assert!(error.to_string().contains("PAYLOAD_MISSING_OR_UNREADABLE"));
        assert!(!destination.exists());
        assert!(legacy.is_dir());
    }

    #[test]
    fn interrupted_temp_directory_does_not_block_migration() {
        let (parent, legacy, destination) = roots();
        create_legacy(&legacy, None);
        let stale = parent
            .path()
            .join(format!(".{PERMANENT_IDENTIFIER}.migration-interrupted"));
        fs::create_dir(&stale).unwrap();
        fs::write(stale.join("partial"), b"partial").unwrap();

        assert_eq!(
            prepare_data_root(&destination).unwrap(),
            DataRootPreparation::Migrated
        );
        assert!(stale.join("partial").is_file());
    }

    #[test]
    fn migration_can_retry_after_payload_is_restored() {
        let (_parent, legacy, destination) = roots();
        let contents = b"retry payload";
        let sha = create_legacy(&legacy, Some(contents)).unwrap();
        let payload_path = legacy.join(PAYLOADS_DIR).join(format!("{sha}.json.gz"));
        fs::remove_file(&payload_path).unwrap();
        assert!(prepare_data_root(&destination).is_err());

        let store = BlobStore::open(legacy.join(PAYLOADS_DIR), DEFAULT_MAX_PAYLOAD_BYTES).unwrap();
        let (restored_sha, _) = store.put_uncompressed(contents).unwrap();
        assert_eq!(restored_sha, sha);
        assert_eq!(
            prepare_data_root(&destination).unwrap(),
            DataRootPreparation::Migrated
        );
    }
}
