//! All calls to the core crate that are different in old releases.
//!
//! - Feature `api-v0-7`: v0.7.0 to v0.9.0
//! - Feature `api-v0-10`: v0.10.0 and v0.10.1
//! - No feature: v0.11.0 and later
//!
//! `scripts/benchmark-lib.mjs` selects the feature for a version.

use mini_diarium_core::backup::{create_snapshot, BackupContext, SnapshotTrigger};
use mini_diarium_core::db::DatabaseConnection;
use std::path::Path;

/// Saves one entry in the same way as the automatic save of the editor.
pub fn save_entry(db: &DatabaseConnection, id: i64, title: &str, text: &str) {
    #[cfg(feature = "api-v0-7")]
    mini_diarium_core::db::update_entry_with_images(db, id, title, text, None).unwrap();
    #[cfg(not(feature = "api-v0-7"))]
    mini_diarium_core::db::save_editor_entry(db, id, title, text, None).unwrap();
}

/// Makes a manual user backup of `journal` in `folder`.
pub fn back_up(db: &DatabaseConnection, journal: &Path, folder: &Path) {
    #[cfg(any(feature = "api-v0-7", feature = "api-v0-10"))]
    let context = BackupContext {
        db_path: journal,
        backups_dir: folder,
        app_version: Some("bench"),
    };
    #[cfg(not(any(feature = "api-v0-7", feature = "api-v0-10")))]
    let user_folder = mini_diarium_core::backup::UserBackupsDir(folder.to_path_buf());
    #[cfg(not(any(feature = "api-v0-7", feature = "api-v0-10")))]
    let context = BackupContext::user(journal, &user_folder, Some("bench"), true);

    // `Manual` has no minimum interval, so each call writes a backup.
    let outcome = create_snapshot(db, &context, SnapshotTrigger::Manual).unwrap();
    assert!(outcome.created().is_some(), "no backup was written");
}

/// The JSON export to a file. Releases before v0.11.0 have no export that writes in parts.
#[cfg(not(any(feature = "api-v0-7", feature = "api-v0-10")))]
pub mod export {
    use mini_diarium_core::db::DatabaseConnection;
    use mini_diarium_core::export::{run_export, ExportJournal, ExportRequest};
    use mini_diarium_core::job::JobControl;
    use mini_diarium_core::plugin::{register_all, ExportPlugin, PluginRegistry};
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    struct OpenJournal(Mutex<DatabaseConnection>);

    impl ExportJournal for OpenJournal {
        fn with_journal(
            &self,
            step: &mut dyn FnMut(&DatabaseConnection) -> Result<(), String>,
        ) -> Result<(), String> {
            step(&self.0.lock().unwrap())
        }

        fn check_destination(&self, _path: &Path) -> Result<(), String> {
            Ok(())
        }
    }

    pub struct JsonExport {
        journal: Arc<OpenJournal>,
        plugin: Arc<dyn ExportPlugin>,
    }

    impl JsonExport {
        pub fn new(db: DatabaseConnection) -> Self {
            let mut registry = PluginRegistry::new();
            register_all(&mut registry);
            Self {
                journal: Arc::new(OpenJournal(Mutex::new(db))),
                plugin: registry.find_exporter("builtin:json").unwrap(),
            }
        }

        /// Returns the number of exported entries.
        pub fn run(&self, file: &Path) -> usize {
            let request = ExportRequest {
                file,
                date_from: None,
                date_to: None,
            };
            let journal = Arc::clone(&self.journal) as Arc<dyn ExportJournal>;
            let job = Arc::new(JobControl::default());
            run_export(self.plugin.as_ref(), &request, journal, job).unwrap()
        }
    }
}
