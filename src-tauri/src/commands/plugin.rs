use crate::commands::auth::{with_same_session, DiaryState};
use crate::commands::destination::ensure_safe_destination;
use crate::commands::entries::EditorSession;
use crate::commands::platform::reveal_in_file_manager;
use crate::commands::run_blocking;
use crate::db::{DatabaseConnection, EntryFilter, ERR_NO_ENTRIES_MATCH};
use crate::plugin::rhai_loader::{self, ScriptPreview};
use crate::plugin::{PluginDetails, PluginError, PluginFailure, PluginInfo, PluginRegistry};
use log::{error, info, warn};
use mini_diarium_core::export::{run_filtered_export, ExportJournal};
use mini_diarium_core::import::{ImportResult, ImportRun, Unreadable};
use mini_diarium_core::job::{JobControl, ERR_CANCELLED};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{AppHandle, Manager, State};

/// The number of exported entries and the file that holds them.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ExportResult {
    pub entries_exported: usize,
    pub file_path: String,
}

const ERR_IMPORT_JOURNAL_CHANGED: &str = "The journal changed during the import";
/// The translated note is one sentence.
const MAX_PICTURE_NOTE_CHARS: usize = 300;
const ERR_EXPORT_JOURNAL_CHANGED: &str = "The journal changed during the export";

/// Locks the plugin registry, recovering it when a panic poisoned the mutex.
///
/// The registry holds no journal data and a panic cannot leave it half-changed: a registry is
/// built completely before it replaces the old one. A panic must not disable every plugin
/// command until restart, so the poison is cleared.
///
/// Never run a plugin while the guard is held: a slow script would block every plugin command,
/// and the synchronous ones run on the WebView event thread.
pub(crate) fn lock_registry(registry: &Mutex<PluginRegistry>) -> MutexGuard<'_, PluginRegistry> {
    let guard = registry.lock().unwrap_or_else(|e| e.into_inner());
    // `clear_poison` is stable since Rust 1.77; the clippy MSRV setting (1.75) is older than
    // the toolchain the workspace builds with.
    #[allow(clippy::incompatible_msrv)]
    registry.clear_poison();
    guard
}

/// The plugins folder, and the lock that puts changes to it in sequence.
pub struct PluginStore {
    dir: PathBuf,
    changes: Mutex<()>,
}

/// All plugins, and the scripts in the plugins folder that are not loaded.
#[derive(Debug, serde::Serialize)]
pub struct PluginOverview {
    pub plugins: Vec<PluginDetails>,
    pub failures: Vec<PluginFailure>,
}

impl PluginOverview {
    fn of(registry: &PluginRegistry) -> Self {
        Self {
            plugins: registry.list_all(),
            failures: registry.failures().to_vec(),
        }
    }
}

impl PluginStore {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            changes: Mutex::new(()),
        }
    }

    /// Reads and compiles every script. Do not hold the registry lock.
    pub fn build_registry(&self) -> PluginRegistry {
        rhai_loader::build_registry(&self.dir, APP_VERSION)
    }

    fn inspect(&self, file: &Path) -> Result<ScriptPreview, String> {
        rhai_loader::inspect_script(&self.dir, APP_VERSION, file).map_err(refused)
    }

    fn install(
        &self,
        registry: &Mutex<PluginRegistry>,
        file: &Path,
        fingerprint: &str,
        replace: bool,
    ) -> Result<PluginOverview, String> {
        self.change(registry, |dir| {
            let plugin = rhai_loader::install_script(dir, APP_VERSION, file, fingerprint, replace)?;
            info!("Installed plugin '{}'", plugin.info.id);
            Ok(())
        })
    }

    fn remove(
        &self,
        registry: &Mutex<PluginRegistry>,
        plugin_id: &str,
    ) -> Result<PluginOverview, String> {
        self.change(registry, |dir| {
            rhai_loader::remove_script(dir, APP_VERSION, plugin_id)?;
            info!("Removed plugin '{}'", plugin_id);
            Ok(())
        })
    }

    fn reload(&self, registry: &Mutex<PluginRegistry>) -> Result<PluginOverview, String> {
        self.change(registry, |_| Ok(()))
    }

    /// The file that [`reveal_plugins_folder`] selects. It is always inside the folder, because
    /// [`reveal_in_file_manager`] opens the parent of its argument.
    fn reveal_target(&self) -> Result<PathBuf, String> {
        // A change can write the README at the same time.
        let _changes = self.lock_changes();
        rhai_loader::ensure_plugins_dir(&self.dir);
        let readme = self.dir.join(rhai_loader::README_FILE);
        if readme.is_file() {
            Ok(readme)
        } else {
            Err(FOLDER_NOT_OPENED.to_string())
        }
    }

    /// Only one change of the plugins folder runs at a time.
    fn lock_changes(&self) -> MutexGuard<'_, ()> {
        // The lock protects no data, so a poisoned one is safe to use.
        self.changes.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Runs `change` on the plugins folder and replaces the registry with a new one.
    ///
    /// The registry is also replaced when `change` fails, because a failed change can have
    /// changed a part of the folder. A plugin that runs keeps the version it started with.
    fn change(
        &self,
        registry: &Mutex<PluginRegistry>,
        change: impl FnOnce(&Path) -> Result<(), PluginError>,
    ) -> Result<PluginOverview, String> {
        let _changes = self.lock_changes();
        let result = change(&self.dir);
        let new = self.build_registry();
        let overview = PluginOverview::of(&new);
        let old = std::mem::replace(&mut *lock_registry(registry), new);
        drop(old);
        result.map(|()| overview).map_err(refused)
    }
}

/// `mapTauriError` matches this text.
const FOLDER_NOT_OPENED: &str = "The plugins folder could not be opened";

/// The version that a script's `@min_app_version` is compared with.
const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Logs only the code: the message can hold text of the script, and the log goes into the
/// debug dump. The message is for the screen.
fn refused(error: PluginError) -> String {
    warn!("Plugin change refused: {}", error.code());
    error.to_string()
}

#[tauri::command]
pub fn list_plugins(registry: State<Mutex<PluginRegistry>>) -> Result<PluginOverview, String> {
    Ok(PluginOverview::of(&lock_registry(&registry)))
}

/// Checks a script file and returns what its installation would do. Changes nothing.
#[tauri::command]
pub async fn inspect_plugin_file(
    file_path: String,
    app: AppHandle,
) -> Result<ScriptPreview, String> {
    run_blocking(app, move |app| {
        app.state::<PluginStore>().inspect(Path::new(&file_path))
    })
    .await
}

/// Installs the script file that [`inspect_plugin_file`] returned `fingerprint` for.
#[tauri::command]
pub async fn install_plugin(
    file_path: String,
    fingerprint: String,
    replace: bool,
    app: AppHandle,
) -> Result<PluginOverview, String> {
    with_store(app, move |store, registry| {
        store.install(registry, Path::new(&file_path), &fingerprint, replace)
    })
    .await
}

#[tauri::command]
pub async fn remove_plugin(plugin_id: String, app: AppHandle) -> Result<PluginOverview, String> {
    with_store(app, move |store, registry| {
        store.remove(registry, &plugin_id)
    })
    .await
}

/// Reads the plugins folder again, for scripts that the user copied or edited by hand.
#[tauri::command]
pub async fn reload_plugins(app: AppHandle) -> Result<PluginOverview, String> {
    with_store(app, PluginStore::reload).await
}

/// Opens the plugins folder in the file manager of the system.
#[tauri::command]
pub async fn reveal_plugins_folder(app: AppHandle) -> Result<(), String> {
    run_blocking(app, |app| {
        let target = app.state::<PluginStore>().reveal_target()?;
        reveal_in_file_manager(&target).map_err(|e| {
            warn!("The plugins folder was not opened: {}", e);
            FOLDER_NOT_OPENED.to_string()
        })
    })
    .await
}

async fn with_store(
    app: AppHandle,
    work: impl FnOnce(&PluginStore, &Mutex<PluginRegistry>) -> Result<PluginOverview, String>
        + Send
        + 'static,
) -> Result<PluginOverview, String> {
    run_blocking(app, move |app| {
        work(
            &app.state::<PluginStore>(),
            &app.state::<Mutex<PluginRegistry>>(),
        )
    })
    .await
}

#[tauri::command]
pub fn list_import_plugins(
    registry: State<Mutex<PluginRegistry>>,
) -> Result<Vec<PluginInfo>, String> {
    list_import_plugins_inner(&registry)
}

fn list_import_plugins_inner(registry: &Mutex<PluginRegistry>) -> Result<Vec<PluginInfo>, String> {
    Ok(lock_registry(registry).list_importers())
}

#[tauri::command]
pub fn list_export_plugins(
    registry: State<Mutex<PluginRegistry>>,
) -> Result<Vec<PluginInfo>, String> {
    list_export_plugins_inner(&registry)
}

fn list_export_plugins_inner(registry: &Mutex<PluginRegistry>) -> Result<Vec<PluginInfo>, String> {
    Ok(lock_registry(registry).list_exporters())
}

/// Runs an import or an export as the only job of the app, off the WebView event thread (see
/// [`run_blocking`]).
async fn run_job<T: Send + 'static>(
    app: AppHandle,
    job_id: String,
    work: impl FnOnce(&AppHandle, &Arc<JobControl>) -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    let job = app.state::<DiaryState>().jobs.begin(job_id)?;
    run_blocking(app, move |app| work(app, &job.control)).await
}

/// Imports the entries of `file_path` with an import plugin into the open journal.
///
/// `async`: reading, parsing and storing the entries runs off the WebView event thread (see
/// [`run_blocking`]).
#[tauri::command]
pub async fn run_import_plugin(
    plugin_id: String,
    file_path: String,
    job_id: String,
    session: EditorSession,
    picture_note: Option<String>,
    app: AppHandle,
) -> Result<ImportResult, String> {
    if picture_note
        .as_ref()
        .is_some_and(|note| note.trim().is_empty() || note.chars().count() > MAX_PICTURE_NOTE_CHARS)
    {
        return Err("The note for a picture is not valid".to_string());
    }
    run_job(app, job_id, move |app, job| {
        run_import_plugin_inner(
            &plugin_id,
            &file_path,
            session.id(),
            match &picture_note {
                Some(note) => Unreadable::LeaveOut { note },
                None => Unreadable::Refuse,
            },
            job,
            &app.state::<DiaryState>(),
            &app.state::<Mutex<PluginRegistry>>(),
        )
    })
    .await
}

fn run_import_plugin_inner(
    plugin_id: &str,
    file_path: &str,
    session: u64,
    unreadable: Unreadable,
    job: &Arc<JobControl>,
    state: &DiaryState,
    registry: &Mutex<PluginRegistry>,
) -> Result<ImportResult, String> {
    job.check()?;
    info!("Running import plugin '{}'", plugin_id);

    // The user can lock or switch the journal while the plugin runs. The session makes sure
    // that the entries go only into the journal that was open at the start.
    with_same_session(state, session, ERR_IMPORT_JOURNAL_CHANGED, |_| Ok(()))?;

    // An import writes an unbounded number of entries and has no undo.
    crate::commands::backup_triggers::snapshot_before_destructive(state, "run_import_plugin");
    // The backup of a large journal takes seconds.
    job.check()?;

    // The guard is dropped at the end of this statement, before the plugin runs.
    let plugin = lock_registry(registry)
        .find_importer(plugin_id)
        .ok_or_else(|| format!("Import plugin '{}' not found", plugin_id))?;
    let run = ImportRun::start(plugin, Path::new(file_path), Arc::clone(job))?;
    let result = with_same_session(state, session, ERR_IMPORT_JOURNAL_CHANGED, |db| {
        run.store(db, unreadable)
    })
    // A lock closes the journal, and that is not the reason that the user must see.
    .map_err(|error| job.check().err().unwrap_or(error));
    // Can wait for the reading thread, so only after the journal is free again.
    drop(run);
    let result = result.inspect_err(|error| {
        if error != ERR_CANCELLED {
            log_plugin_failure(plugin_id);
        }
    })?;

    // Search index hook: call search module's bulk_reindex() here when implemented.

    info!(
        "Plugin import complete: {} imported, {} skipped",
        result.entries_imported, result.entries_skipped
    );
    Ok(result)
}

/// Logs that a plugin failed, without its message: a script can put journal text into the
/// message, and the log goes into the debug dump.
fn log_plugin_failure(plugin_id: &str) {
    error!("Plugin '{}' failed", plugin_id);
}

/// Exports entries with an export plugin to `file_path`. The Markdown export also writes a
/// folder `assets` next to it.
///
/// `async`: reading, formatting and writing the entries runs off the WebView event thread (see
/// [`run_blocking`]).
#[tauri::command]
pub async fn run_export_plugin(
    plugin_id: String,
    file_path: String,
    filter: Option<EntryFilter>,
    job_id: String,
    session: EditorSession,
    app: AppHandle,
) -> Result<ExportResult, String> {
    run_job(app, job_id, move |app, job| {
        let file = Path::new(&file_path);
        let filter = filter.unwrap_or_default();
        let journal = SessionJournal {
            state: app.clone(),
            session: session.id(),
        };
        let registry = app.state::<Mutex<PluginRegistry>>();
        run_export_plugin_inner(&plugin_id, file, &filter, journal, job, &registry).map(
            |entries_exported| ExportResult {
                entries_exported,
                file_path,
            },
        )
    })
    .await
}

/// Gives the state of the app to a thread or a plugin that lives longer than one call.
trait SharedState: Send + Sync + 'static {
    fn diary(&self) -> &DiaryState;
}

impl SharedState for AppHandle {
    fn diary(&self) -> &DiaryState {
        self.state::<DiaryState>().inner()
    }
}

/// The journal of one session. Ids repeat across journals and across a replaced file, so after
/// a lock and a switch the same id could name an entry of another journal.
struct SessionJournal<S> {
    state: S,
    session: u64,
}

impl<S: SharedState> ExportJournal for SessionJournal<S> {
    fn with_journal(
        &self,
        step: &mut dyn FnMut(&DatabaseConnection) -> Result<(), String>,
    ) -> Result<(), String> {
        with_same_session(
            self.state.diary(),
            self.session,
            ERR_EXPORT_JOURNAL_CHANGED,
            |db| step(db),
        )
    }

    fn check_destination(&self, path: &Path) -> Result<(), String> {
        ensure_safe_destination(path, self.state.diary())
    }
}

fn run_export_plugin_inner(
    plugin_id: &str,
    file: &Path,
    filter: &EntryFilter,
    journal: impl ExportJournal + 'static,
    job: &Arc<JobControl>,
    registry: &Mutex<PluginRegistry>,
) -> Result<usize, String> {
    info!("Running export plugin '{}'", plugin_id);
    // The guard is dropped at the end of this statement, before the plugin runs.
    let plugin = lock_registry(registry)
        .find_exporter(plugin_id)
        .ok_or_else(|| format!("Export plugin '{}' not found", plugin_id))?;
    let entries = run_filtered_export(
        plugin.as_ref(),
        file,
        filter,
        Arc::new(journal),
        Arc::clone(job),
    )
    .inspect_err(|error| {
        if error != ERR_CANCELLED && error != ERR_NO_ENTRIES_MATCH {
            log_plugin_failure(plugin_id);
        }
    })?;
    info!("Plugin export complete: {} entries exported", entries);
    Ok(entries)
}

#[cfg(test)]
mod tests;
