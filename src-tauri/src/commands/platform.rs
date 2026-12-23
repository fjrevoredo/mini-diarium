use std::path::Path;

/// Whether the app is running inside the Flatpak sandbox.
///
/// Flatpak sets `FLATPAK_ID` for every process it launches — same signal already used in
/// `spellcheck.rs` for dictionary-path resolution. The picker needs this because a native
/// save dialog under Flatpak's zero-`--filesystem=` sandbox can hand back a temporary
/// `/run/user/*/doc/` portal path instead of a real one (KI-10) — so "Create New Journal"
/// skips the dialog there and asks for a filename directly instead.
#[tauri::command]
pub fn is_flatpak_sandbox() -> bool {
    std::env::var_os("FLATPAK_ID").is_some()
}

/// Opens the folder that contains `item` in the file manager of the system and selects `item`.
///
/// The opener plugin does not work in the Flatpak sandbox: it calls the file manager directly,
/// which the sandbox blocks, and its portal call has the wrong names and arguments
/// (`tauri-plugin-opener` 2.7.3, `reveal_item_in_dir.rs`).
pub(super) fn reveal_in_file_manager(item: &Path) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if is_flatpak_sandbox() {
        return crate::portal::open_directory(item);
    }
    tauri_plugin_opener::reveal_item_in_dir(item).map_err(|e| e.to_string())
}
