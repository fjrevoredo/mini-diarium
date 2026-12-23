//! Installation and removal of scripts in the plugins folder.
//!
//! Only files directly inside the plugins folder are written or deleted. Their names come from
//! a checked ID, from the name of the selected file, or from a scan of the folder.

use super::validate::{validate_script, PluginError, ID_PREFIX};
use super::{ensure_plugins_dir, is_script, read_script, scan_plugins, ScannedScript};
use crate::config::is_portable_file_name;
use crate::plugin::{builtins, PluginDetails, PluginKind};
use log::warn;
use sha2::{Digest, Sha256};
use std::io::Write;
use std::path::{Path, PathBuf};

/// What a user sees before the installation of a script.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ScriptPreview {
    pub plugin: PluginDetails,
    pub source: String,
    /// Pass it to [`install_script`], which then refuses a file that changed in the meantime.
    pub fingerprint: String,
    /// The installed plugin that the installation replaces.
    pub replaces: Option<ReplacedPlugin>,
}

/// The installed plugin with the same ID. `plugin` is missing when that script does not load.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReplacedPlugin {
    pub file_name: String,
    pub plugin: Option<PluginDetails>,
}

/// A checked script file and the change that its installation makes.
struct Installation {
    source: String,
    plugin: PluginDetails,
    target: PathBuf,
    /// The installed files with the same ID.
    old: Vec<ScannedScript>,
}

/// Checks the script `file` and tells what its installation would do. Changes nothing.
pub fn inspect_script(
    plugins_dir: &Path,
    app_version: &str,
    file: &Path,
) -> Result<ScriptPreview, PluginError> {
    let installation = prepare(plugins_dir, app_version, file)?;
    // The scan is in load order, so the first valid script is the one that is loaded.
    let old = installation.old;
    let replaces = old.iter().find(|s| s.result.is_ok()).or(old.first());
    Ok(ScriptPreview {
        fingerprint: fingerprint(&installation.source),
        replaces: replaces.map(|script| ReplacedPlugin {
            file_name: script.file_name.clone(),
            plugin: script.result.as_ref().ok().map(|s| s.plugin.clone()),
        }),
        plugin: installation.plugin,
        source: installation.source,
    })
}

/// Copies the script `file` into the plugins folder.
///
/// `fingerprint` comes from [`inspect_script`], so only the text that the user saw is
/// installed. An installed plugin with the same ID is replaced only when `replace` is set, and
/// one file for the ID stays.
pub fn install_script(
    plugins_dir: &Path,
    app_version: &str,
    file: &Path,
    expected_fingerprint: &str,
    replace: bool,
) -> Result<PluginDetails, PluginError> {
    ensure_plugins_dir(plugins_dir);
    let installation = prepare(plugins_dir, app_version, file)?;
    if fingerprint(&installation.source) != expected_fingerprint {
        return Err(PluginError::ChangedSinceInspection);
    }
    if !replace && !installation.old.is_empty() {
        return Err(PluginError::AlreadyInstalled);
    }
    write_atomic(
        plugins_dir,
        &installation.target,
        installation.source.as_bytes(),
    )
    .map_err(|e| PluginError::NotSaved(e.kind().to_string()))?;
    for old in installation.old {
        if old.path != installation.target {
            // The new script is complete. The next load reports an old file that stays.
            if let Err(e) = std::fs::remove_file(&old.path) {
                warn!("An old file of '{}' was not removed: {}", old.id, e.kind());
            }
        }
    }
    Ok(installation.plugin)
}

/// Deletes every file of the plugin `plugin_id`, so that no duplicate takes its place.
/// Works also for a script that does not load.
pub fn remove_script(
    plugins_dir: &Path,
    app_version: &str,
    plugin_id: &str,
) -> Result<(), PluginError> {
    if plugin_id.starts_with("builtin:") {
        return Err(PluginError::BuiltinPlugin);
    }
    let mut scripts = scan_plugins(plugins_dir, app_version);
    scripts.retain(|script| script.id == plugin_id);
    if scripts.is_empty() {
        return Err(PluginError::NotInstalled);
    }
    // The first script is the loaded one. It goes last, so that a failure does not put an older
    // duplicate in its place.
    for script in scripts.iter().rev() {
        std::fs::remove_file(&script.path)
            .map_err(|e| PluginError::NotRemoved(e.kind().to_string()))?;
    }
    Ok(())
}

fn prepare(
    plugins_dir: &Path,
    app_version: &str,
    file: &Path,
) -> Result<Installation, PluginError> {
    let stem = file.file_stem().and_then(|s| s.to_str());
    let stem = stem
        .filter(|_| is_script(file))
        .ok_or(PluginError::NotAScriptFile)?;
    let source = read_script(file)?;
    let plugin = validate_script(&source, stem, app_version)?.plugin;
    let id = &plugin.info.id;
    let name = id.strip_prefix(ID_PREFIX).unwrap_or(id);
    // A declared ID was checked before. This refuses a file name such as `json.rhai`.
    if builtins::is_builtin_name(name) {
        return Err(PluginError::BuiltinId);
    }
    let file_name = format!("{name}.rhai");
    if !is_portable_file_name(&file_name) {
        return Err(PluginError::InvalidFileName);
    }

    let (old, others): (Vec<_>, Vec<_>) = scan_plugins(plugins_dir, app_version)
        .into_iter()
        .partition(|script| script.id == *id);
    let other_type = |kind: PluginKind| kind != plugin.kind;
    if old.iter().any(|script| script.kind.is_some_and(other_type)) {
        return Err(PluginError::TypeChanged);
    }

    // Names are compared without case, because `Foo.rhai` and `foo.rhai` are one file on
    // Windows and macOS.
    let has_name =
        |script: &&ScannedScript| script.file_name.to_lowercase() == file_name.to_lowercase();
    let target = match old.iter().find(has_name) {
        Some(script) => script.path.clone(),
        None if others.iter().any(|script| has_name(&script)) => {
            return Err(PluginError::FileNameTaken(file_name));
        }
        None => plugins_dir.join(file_name),
    };
    Ok(Installation {
        source,
        plugin,
        target,
        old,
    })
}

fn fingerprint(source: &str) -> String {
    hex::encode(Sha256::digest(source.as_bytes()))
}

/// Writes a temporary file next to `target` and renames it, so that `target` is never a part of
/// a script. A link at `target` is replaced, not followed.
pub(super) fn write_atomic(dir: &Path, target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let temp = dir.join(format!(".{}.tmp", hex::encode(rand::random::<[u8; 8]>())));
    let write = || {
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(&temp, target)
    };
    write().inspect_err(|_| {
        let _ = std::fs::remove_file(&temp);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plugin::rhai_loader::build_registry;

    const APP: &str = "0.11.0";

    fn import(header: &str) -> String {
        format!("// @name: Test\n// @type: import\n{header}\nfn parse(content) {{ [] }}")
    }

    fn export(header: &str) -> String {
        format!("// @name: Test\n// @type: export\n{header}\nfn format_entries(e) {{ \"\" }}")
    }

    /// A plugins folder and a separate download folder.
    struct Fixture {
        _root: tempfile::TempDir,
        plugins: PathBuf,
        downloads: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let root = tempfile::tempdir().unwrap();
            let plugins = root.path().join("app").join("plugins");
            let downloads = root.path().join("downloads");
            std::fs::create_dir_all(&plugins).unwrap();
            std::fs::create_dir_all(&downloads).unwrap();
            Self {
                _root: root,
                plugins,
                downloads,
            }
        }

        fn installed(&self, name: &str, source: &str) {
            std::fs::write(self.plugins.join(name), source).unwrap();
        }

        fn install(
            &self,
            name: &str,
            source: &str,
            replace: bool,
        ) -> Result<PluginDetails, PluginError> {
            let file = self.downloads.join(name);
            std::fs::write(&file, source).unwrap();
            let print = fingerprint(source);
            install_script(&self.plugins, APP, &file, &print, replace)
        }

        /// The names in the plugins folder, without the generated README.
        fn files(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(&self.plugins)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name != "README.md")
                .collect();
            names.sort();
            names
        }

        fn read(&self, name: &str) -> String {
            std::fs::read_to_string(self.plugins.join(name)).unwrap()
        }
    }

    #[test]
    fn test_install_uses_the_declared_id_as_file_name() {
        let f = Fixture::new();
        let source = import("// @id: my-plugin");
        let plugin = f.install("my-plugin (1).rhai", &source, false).unwrap();
        assert_eq!(plugin.info.id, "rhai:my-plugin");
        assert_eq!(f.files(), ["my-plugin.rhai"]);
        assert_eq!(f.read("my-plugin.rhai"), source);
        let registry = build_registry(&f.plugins, APP);
        assert!(registry.find_importer("rhai:my-plugin").is_some());
        assert!(registry.failures().is_empty());
    }

    #[test]
    fn test_install_without_an_id_keeps_the_file_name() {
        let f = Fixture::new();
        f.install("My Script.RHAI", &import(""), false).unwrap();
        assert_eq!(f.files(), ["My Script.rhai"]);
    }

    #[test]
    fn test_install_creates_the_plugins_folder() {
        let f = Fixture::new();
        std::fs::remove_dir(&f.plugins).unwrap();
        f.install("a.rhai", &import(""), false).unwrap();
        assert_eq!(f.files(), ["a.rhai"]);
    }

    #[test]
    fn test_install_refuses_files_that_are_not_valid_scripts() {
        let f = Fixture::new();
        assert_eq!(
            f.install("a.txt", &import(""), false).unwrap_err(),
            PluginError::NotAScriptFile
        );
        assert_eq!(
            f.install("a.rhai", "// @type: import", false).unwrap_err(),
            PluginError::MissingName
        );
        assert_eq!(
            f.install("a.rhai", &import("// @id: ../../x"), false)
                .unwrap_err(),
            PluginError::InvalidId
        );
        let folder = f.downloads.join("folder.rhai");
        std::fs::create_dir(&folder).unwrap();
        let error = inspect_script(&f.plugins, APP, &folder).unwrap_err();
        assert_eq!(error.code(), "unreadable");
        assert!(f.files().is_empty());
    }

    #[test]
    fn test_install_refuses_unsafe_file_names() {
        // On Windows, `C:x` leaves the plugins folder and `a:b` is a hidden stream of `a`.
        for name in [
            "C:x.rhai",
            "a:b.rhai",
            "..\\x.rhai",
            "../x.rhai",
            "NUL.rhai",
        ] {
            assert!(!is_portable_file_name(name), "{name}");
        }
        let f = Fixture::new();
        // A name with `:` is a normal file on Linux and macOS, and a stream of `ab` on Windows.
        let error = f.install("ab:c.rhai", &import(""), false).unwrap_err();
        assert_eq!(error, PluginError::InvalidFileName);
        assert!(f.files().is_empty());
    }

    #[test]
    fn test_a_hand_copied_script_with_a_built_in_file_name_loads() {
        let f = Fixture::new();
        f.installed("json.rhai", &export(""));
        let registry = build_registry(&f.plugins, APP);
        assert!(registry.failures().is_empty());
        assert!(registry.find_exporter("rhai:json").is_some());
        assert!(registry.find_exporter("builtin:json").is_some());
    }

    #[test]
    fn test_the_file_named_after_the_id_wins_in_any_case() {
        let f = Fixture::new();
        f.installed("A.rhai", &import("// @id: mine\n// @version: old"));
        f.installed("Mine.rhai", &import("// @id: mine\n// @version: new"));
        let plugin = build_registry(&f.plugins, APP).find_importer("rhai:mine");
        assert_eq!(plugin.unwrap().info().version.as_deref(), Some("new"));
    }

    #[test]
    fn test_install_refuses_built_in_ids() {
        let f = Fixture::new();
        for (name, source) in [
            ("json.rhai", export("")),
            ("JSON.rhai", export("")),
            ("builtin-json.rhai", export("")),
            ("x.rhai", export("// @id: markdown")),
        ] {
            let error = f.install(name, &source, true).unwrap_err();
            assert_eq!(error, PluginError::BuiltinId, "{name}");
        }
        assert!(f.files().is_empty());
    }

    #[test]
    fn test_replacement_needs_confirmation_and_leaves_one_file() {
        let f = Fixture::new();
        f.installed(
            "copied by hand.rhai",
            &import("// @id: mine\n// @version: 1"),
        );
        f.installed("mine (1).rhai", &import("// @id: mine\n// @version: 0"));
        f.installed("other.rhai", &import(""));
        let new = import("// @id: mine\n// @version: 2");
        let before = f.files();

        let error = f.install("new.rhai", &new, false).unwrap_err();
        assert_eq!(error, PluginError::AlreadyInstalled);
        assert_eq!(f.files(), before);

        f.install("new.rhai", &new, true).unwrap();
        assert_eq!(f.files(), ["mine.rhai", "other.rhai"]);
        assert_eq!(f.read("mine.rhai"), new);
    }

    #[test]
    fn test_replacement_keeps_a_file_name_that_differs_only_in_case() {
        let f = Fixture::new();
        f.installed("Mine.rhai", &import("// @id: mine\n// @version: 1"));
        let new = import("// @id: mine\n// @version: 2");
        f.install("mine.rhai", &new, true).unwrap();
        assert_eq!(f.files().len(), 1);
        assert_eq!(f.read(&f.files()[0]), new);
    }

    #[test]
    fn test_a_plugin_can_be_installed_from_the_plugins_folder() {
        let f = Fixture::new();
        let source = import("// @id: mine");
        f.installed("download.rhai", &source);
        let file = f.plugins.join("download.rhai");
        install_script(&f.plugins, APP, &file, &fingerprint(&source), true).unwrap();
        assert_eq!(f.files(), ["mine.rhai"]);
        assert_eq!(f.read("mine.rhai"), source);
    }

    #[test]
    fn test_type_change_is_refused() {
        let f = Fixture::new();
        f.installed("mine.rhai", &import("// @id: mine"));
        let new = export("// @id: mine");
        assert_eq!(
            f.install("new.rhai", &new, true).unwrap_err(),
            PluginError::TypeChanged
        );
        remove_script(&f.plugins, APP, "rhai:mine").unwrap();
        f.install("new.rhai", &new, false).unwrap();
    }

    #[test]
    fn test_type_change_is_refused_when_the_installed_script_is_broken() {
        let f = Fixture::new();
        f.installed("mine.rhai", "// @name: A\n// @type: import\nfn parse(");
        let error = f.install("mine.rhai", &export(""), true).unwrap_err();
        assert_eq!(error, PluginError::TypeChanged);
    }

    #[test]
    fn test_a_broken_script_can_be_replaced() {
        let f = Fixture::new();
        f.installed("mine.rhai", "no header");
        f.install("new.rhai", &import("// @id: mine"), true)
            .unwrap();
        assert_eq!(f.files(), ["mine.rhai"]);
        assert!(build_registry(&f.plugins, APP).failures().is_empty());
    }

    #[test]
    fn test_the_file_of_another_plugin_is_not_overwritten() {
        let f = Fixture::new();
        let other = import("// @id: other");
        f.installed("Mine.rhai", &other);
        assert_eq!(
            f.install("x.rhai", &import("// @id: mine"), true)
                .unwrap_err(),
            PluginError::FileNameTaken("mine.rhai".into())
        );
        assert_eq!(f.read("Mine.rhai"), other);
    }

    #[test]
    fn test_a_file_that_changed_after_the_inspection_is_refused() {
        let f = Fixture::new();
        let file = f.downloads.join("a.rhai");
        std::fs::write(&file, import("")).unwrap();
        let preview = inspect_script(&f.plugins, APP, &file).unwrap();
        std::fs::write(&file, import("// changed")).unwrap();
        let error = install_script(&f.plugins, APP, &file, &preview.fingerprint, true);
        assert_eq!(error.unwrap_err(), PluginError::ChangedSinceInspection);
        assert!(f.files().is_empty());
    }

    #[test]
    fn test_inspection_reports_the_replaced_plugin_and_changes_nothing() {
        let f = Fixture::new();
        f.installed("mine.rhai", &import("// @id: mine\n// @version: 1"));
        let before = f.files();
        let file = f.downloads.join("new.rhai");
        let source = import("// @id: mine\n// @version: 2");
        std::fs::write(&file, &source).unwrap();

        let preview = inspect_script(&f.plugins, APP, &file).unwrap();
        assert_eq!(preview.source, source);
        assert_eq!(preview.plugin.info.version.as_deref(), Some("2"));
        let replaced = preview.replaces.unwrap();
        assert_eq!(replaced.file_name, "mine.rhai");
        let version = replaced.plugin.unwrap().info.version;
        assert_eq!(version.as_deref(), Some("1"));
        assert_eq!(f.files(), before);

        std::fs::write(&file, import("// @id: new")).unwrap();
        let preview = inspect_script(&f.plugins, APP, &file).unwrap();
        assert!(preview.replaces.is_none());
    }

    #[test]
    fn test_remove_deletes_all_files_of_the_plugin_only() {
        let f = Fixture::new();
        f.installed("mine.rhai", &import("// @id: mine"));
        f.installed("mine (1).rhai", &import("// @id: mine"));
        f.installed("broken.rhai", "no header");
        f.installed("other.rhai", &import(""));
        remove_script(&f.plugins, APP, "rhai:mine").unwrap();
        assert_eq!(f.files(), ["broken.rhai", "other.rhai"]);
        remove_script(&f.plugins, APP, "rhai:broken").unwrap();
        assert_eq!(f.files(), ["other.rhai"]);
    }

    #[test]
    fn test_remove_refuses_built_in_and_unknown_plugins() {
        let f = Fixture::new();
        f.installed("other.rhai", &import(""));
        for (id, expected) in [
            ("builtin:json", PluginError::BuiltinPlugin),
            ("rhai:json", PluginError::NotInstalled),
            ("other", PluginError::NotInstalled),
            ("rhai:../other", PluginError::NotInstalled),
        ] {
            let error = remove_script(&f.plugins, APP, id).unwrap_err();
            assert_eq!(error, expected, "{id}");
        }
        assert_eq!(f.files(), ["other.rhai"]);
    }

    #[test]
    fn test_a_failed_write_leaves_no_temporary_file() {
        let f = Fixture::new();
        // A folder with content cannot be replaced by a file.
        let target = f.plugins.join("a.rhai");
        std::fs::create_dir_all(target.join("content")).unwrap();
        assert!(write_atomic(&f.plugins, &target, b"x").is_err());
        assert_eq!(f.files(), ["a.rhai"]);
    }

    #[cfg(unix)]
    #[test]
    fn test_a_link_in_the_plugins_folder_is_replaced_and_not_followed() {
        let f = Fixture::new();
        let outside = f.downloads.join("outside.txt");
        let old = import("// @id: mine");
        std::fs::write(&outside, &old).unwrap();
        std::os::unix::fs::symlink(&outside, f.plugins.join("mine.rhai")).unwrap();
        let new = import("// @id: mine\n// @version: 2");
        f.install("mine.rhai", &new, true).unwrap();
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), old);
        assert_eq!(f.read("mine.rhai"), new);
    }
}
