//! The checks that every script must pass, whether it is loaded, inspected or installed.

use super::metadata::{parse_header, ScriptHeader};
use super::runtime::create_sandboxed_engine;
use crate::plugin::{builtins, PluginDetails, PluginInfo, PluginKind};
use rhai::AST;
use std::fmt;

/// Prefix of the ID of every script. Built-in plugins use `builtin:`.
pub(super) const ID_PREFIX: &str = "rhai:";

const MAX_ID_LENGTH: usize = 64;

/// Why a script is not loaded, or why an installation or a removal is refused.
///
/// The message (`Display`) can go to the screen. The log and the debug dump get only
/// [`PluginError::code`], because a detail can hold text of the script. `src/lib/plugin-errors.ts`
/// recognizes the messages, and its test compares them with this file.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum PluginError {
    /// The kind of the operating-system error.
    Unreadable(String),
    TooLarge,
    MissingName,
    MissingType,
    UnknownType(String),
    InvalidId,
    BuiltinId,
    InvalidHomepage,
    InvalidMinAppVersion,
    /// The version that the script needs.
    NeedsNewerApp(String),
    /// The message of the compiler.
    DoesNotCompile(String),
    /// The function that is missing.
    MissingEntryPoint(String),
    /// The file that is loaded in its place.
    DuplicateId(String),
    NotAScriptFile,
    InvalidFileName,
    ChangedSinceInspection,
    AlreadyInstalled,
    TypeChanged,
    /// The file name that another plugin uses.
    FileNameTaken(String),
    NotInstalled,
    BuiltinPlugin,
    /// The kind of the operating-system error.
    NotSaved(String),
    /// The kind of the operating-system error.
    NotRemoved(String),
}

impl PluginError {
    /// A stable name without text of the script. Same value as `code` in the serialized form.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Unreadable(_) => "unreadable",
            Self::TooLarge => "too_large",
            Self::MissingName => "missing_name",
            Self::MissingType => "missing_type",
            Self::UnknownType(_) => "unknown_type",
            Self::InvalidId => "invalid_id",
            Self::BuiltinId => "builtin_id",
            Self::InvalidHomepage => "invalid_homepage",
            Self::InvalidMinAppVersion => "invalid_min_app_version",
            Self::NeedsNewerApp(_) => "needs_newer_app",
            Self::DoesNotCompile(_) => "does_not_compile",
            Self::MissingEntryPoint(_) => "missing_entry_point",
            Self::DuplicateId(_) => "duplicate_id",
            Self::NotAScriptFile => "not_a_script_file",
            Self::InvalidFileName => "invalid_file_name",
            Self::ChangedSinceInspection => "changed_since_inspection",
            Self::AlreadyInstalled => "already_installed",
            Self::TypeChanged => "type_changed",
            Self::FileNameTaken(_) => "file_name_taken",
            Self::NotInstalled => "not_installed",
            Self::BuiltinPlugin => "builtin_plugin",
            Self::NotSaved(_) => "not_saved",
            Self::NotRemoved(_) => "not_removed",
        }
    }
}

impl fmt::Display for PluginError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable(kind) => write!(f, "The plugin file cannot be read: {kind}"),
            Self::TooLarge => f.write_str("The plugin file is larger than 1 MiB"),
            Self::MissingName => f.write_str("The plugin has no @name line"),
            Self::MissingType => f.write_str("The plugin has no @type line"),
            Self::UnknownType(found) => write!(f, "The plugin has an unknown @type: {found}"),
            Self::InvalidId => f.write_str(
                "The @id of the plugin is not valid. Use 1 to 64 lowercase letters, digits and \
                 hyphens, and no name that Windows reserves",
            ),
            Self::BuiltinId => f.write_str("The plugin uses the ID of a built-in plugin"),
            Self::InvalidHomepage => {
                f.write_str("The @homepage of the plugin is not a web address")
            }
            Self::InvalidMinAppVersion => f.write_str(
                "The @min_app_version of the plugin is not a version with three numbers",
            ),
            Self::NeedsNewerApp(version) => write!(f, "The plugin needs Fenmark {version}"),
            Self::DoesNotCompile(message) => write!(f, "The plugin has an error: {message}"),
            Self::MissingEntryPoint(name) => {
                write!(
                    f,
                    "The plugin has no function '{name}' with at most one parameter"
                )
            }
            Self::DuplicateId(file) => write!(f, "The file '{file}' has the same plugin ID"),
            Self::NotAScriptFile => f.write_str("A plugin must be a .rhai file"),
            Self::InvalidFileName => f.write_str(
                "The name of the plugin file is not a valid file name on all systems. Rename the \
                 file",
            ),
            Self::ChangedSinceInspection => {
                f.write_str("The plugin file changed after you checked it. Select it again")
            }
            Self::AlreadyInstalled => f.write_str("A plugin with this ID is already installed"),
            Self::TypeChanged => f.write_str(
                "The installed plugin with this ID has another type. Remove that plugin first",
            ),
            Self::FileNameTaken(file) => {
                write!(f, "Another plugin already uses the file name '{file}'")
            }
            Self::NotInstalled => f.write_str("This plugin is not installed"),
            Self::BuiltinPlugin => f.write_str("Built-in plugins cannot be removed"),
            Self::NotSaved(kind) => write!(f, "The plugin could not be saved: {kind}"),
            Self::NotRemoved(kind) => write!(f, "The plugin could not be removed: {kind}"),
        }
    }
}

impl PluginKind {
    fn from_header(value: &str) -> Option<Self> {
        match value {
            "import" => Some(Self::Import),
            "export" => Some(Self::Export),
            _ => None,
        }
    }

    /// The function that Fenmark calls. `export` is a reserved word in Rhai.
    pub(super) fn entry_point(self) -> &'static str {
        match self {
            Self::Import => "parse",
            Self::Export => "format_entries",
        }
    }
}

/// A script that passed all checks.
pub struct ValidatedScript {
    pub plugin: PluginDetails,
    /// Whether the ID comes from the header. Otherwise it is the file name.
    pub has_declared_id: bool,
    pub(super) ast: AST,
}

impl fmt::Debug for ValidatedScript {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ValidatedScript({})", self.plugin.info.id)
    }
}

/// Checks a script: its header, that it compiles in the sandbox, and its entry-point function.
/// Does not run it.
///
/// `file_stem` is the ID of a script without `@id`. `app_version` is the version that must
/// satisfy `@min_app_version`.
pub fn validate_script(
    source: &str,
    file_stem: &str,
    app_version: &str,
) -> Result<ValidatedScript, PluginError> {
    let header = parse_header(source);
    let has_declared_id = header.id.is_some();
    let plugin = check_header(header, file_stem, app_version)?;
    let ast = create_sandboxed_engine(|| None)
        .compile(source)
        .map_err(|e| PluginError::DoesNotCompile(e.to_string()))?;
    let entry_point = plugin.kind.entry_point();
    let streams = plugin.kind == PluginKind::Import && has_function(&ast, entry_point, 0);
    if !streams && !has_function(&ast, entry_point, 1) {
        return Err(PluginError::MissingEntryPoint(entry_point.to_string()));
    }
    Ok(ValidatedScript {
        plugin,
        has_declared_id,
        ast,
    })
}

/// Whether Fenmark can call the function `name` with this number of parameters.
pub(super) fn has_function(ast: &AST, name: &str, parameters: usize) -> bool {
    ast.iter_functions()
        .any(|f| f.name == name && f.params.len() == parameters && f.this_type.is_none())
}

fn check_header(
    header: ScriptHeader,
    file_stem: &str,
    app_version: &str,
) -> Result<PluginDetails, PluginError> {
    let name = header.name.ok_or(PluginError::MissingName)?;
    let plugin_type = header.plugin_type.ok_or(PluginError::MissingType)?;
    if let Some(id) = &header.id {
        check_id(id)?;
    }
    if header.homepage.as_deref().is_some_and(|url| !is_web(url)) {
        return Err(PluginError::InvalidHomepage);
    }
    // Before the type: a type of a later version is explained best by the version it needs.
    if let Some(needed) = &header.min_app_version {
        check_min_app_version(needed, app_version)?;
    }
    let kind =
        PluginKind::from_header(&plugin_type).ok_or(PluginError::UnknownType(plugin_type))?;
    Ok(PluginDetails {
        info: PluginInfo {
            id: format!("{ID_PREFIX}{}", header.id.as_deref().unwrap_or(file_stem)),
            name,
            file_extensions: header.extensions,
            builtin: false,
            version: header.version,
            author: header.author,
            description: header.description,
            homepage: header.homepage,
            min_app_version: header.min_app_version,
        },
        kind,
    })
}

/// Whether `url` is an `http` or `https` address with a host and without spaces.
fn is_web(url: &str) -> bool {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"));
    rest.is_some_and(|rest| {
        !rest.is_empty()
            && !rest.starts_with(['/', '?', '#', ':', '@'])
            && !rest.contains(|c: char| c.is_whitespace() || c.is_control())
    })
}

/// The ID is also the file name of an installed script, so it must be a safe file name.
fn check_id(id: &str) -> Result<(), PluginError> {
    let allowed = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    let reserved = crate::config::RESERVED_DEVICE_NAMES
        .iter()
        .any(|name| id.eq_ignore_ascii_case(name));
    if id.is_empty() || id.len() > MAX_ID_LENGTH || !id.bytes().all(allowed) || reserved {
        return Err(PluginError::InvalidId);
    }
    if builtins::is_builtin_name(id) {
        return Err(PluginError::BuiltinId);
    }
    Ok(())
}

fn check_min_app_version(needed: &str, app_version: &str) -> Result<(), PluginError> {
    let min = parse_version(needed).ok_or(PluginError::InvalidMinAppVersion)?;
    // A test build such as `0.11.0-beta.1` counts as its release.
    let app = app_version.split(['-', '+']).next().and_then(parse_version);
    if app.is_some_and(|app| app < min) {
        return Err(PluginError::NeedsNewerApp(needed.to_string()));
    }
    Ok(())
}

fn parse_version(version: &str) -> Option<[u32; 3]> {
    let parts: Vec<u32> = version
        .split('.')
        .map(|part| {
            let digits = part.bytes().all(|b| b.is_ascii_digit());
            digits.then(|| part.parse().ok()).flatten()
        })
        .collect::<Option<_>>()?;
    parts.try_into().ok()
}

/// The ID and type that a script claims, also when it is not valid. Files with the same claim
/// belong to the same plugin, so a broken script can be replaced or removed.
pub(super) fn claimed_identity(source: &str, file_stem: &str) -> (String, Option<PluginKind>) {
    let header = parse_header(source);
    let id = header.id.filter(|id| check_id(id).is_ok());
    let kind = header.plugin_type.as_deref();
    (
        format!("{ID_PREFIX}{}", id.as_deref().unwrap_or(file_stem)),
        kind.and_then(PluginKind::from_header),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const APP: &str = "0.11.0";

    /// An import script with additional header lines.
    fn script(header: &str) -> String {
        format!("// @name: Test\n// @type: import\n{header}\nfn parse(content) {{ [] }}")
    }

    fn error_of(source: &str) -> PluginError {
        validate_script(source, "stem", APP).unwrap_err()
    }

    #[test]
    fn test_full_header_is_reported() {
        let source = script(
            "// @id: my-plugin-2\n// @extensions: txt\n// @version: 1.0\n// @author: Ada\n\
             // @description: Text\n// @homepage: https://example.com\n// @min_app_version: 0.11.0",
        );
        let valid = validate_script(&source, "stem", APP).unwrap();
        assert!(valid.has_declared_id);
        assert_eq!(valid.plugin.kind, PluginKind::Import);
        let info = valid.plugin.info;
        assert_eq!(info.id, "rhai:my-plugin-2");
        assert_eq!(info.version.as_deref(), Some("1.0"));
        assert_eq!(info.author.as_deref(), Some("Ada"));
        assert_eq!(info.description.as_deref(), Some("Text"));
        assert_eq!(info.homepage.as_deref(), Some("https://example.com"));
        assert_eq!(info.min_app_version.as_deref(), Some("0.11.0"));
        assert!(!info.builtin);
    }

    #[test]
    fn test_all_new_keys_are_optional() {
        let valid = validate_script(&script(""), "My Script (1)", APP).unwrap();
        assert!(!valid.has_declared_id);
        assert_eq!(valid.plugin.info.id, "rhai:My Script (1)");
        assert!(valid.plugin.info.version.is_none());
    }

    #[test]
    fn test_missing_name_type_and_unknown_type() {
        let body = "fn parse(c) { [] }";
        assert_eq!(
            error_of(&format!("// @type: import\n{body}")),
            PluginError::MissingName
        );
        assert_eq!(
            error_of(&format!("// @name: A\n{body}")),
            PluginError::MissingType
        );
        assert_eq!(
            error_of(&format!("// @name: A\n// @type: theme\n{body}")),
            PluginError::UnknownType("theme".into())
        );
    }

    #[test]
    fn test_ids_that_are_refused() {
        let long = "a".repeat(MAX_ID_LENGTH + 1);
        for id in [
            "My-Plugin",
            "a b",
            "a_b",
            "../a",
            "a/b",
            "a\\b",
            "a.b",
            "rhai:a",
            "é",
            "con",
            "nul",
            "com1",
            &long,
        ] {
            let source = script(&format!("// @id: {id}"));
            assert_eq!(error_of(&source), PluginError::InvalidId, "{id}");
        }
        for id in ["json", "markdown", "dayone-txt", "builtin", "builtin-x"] {
            let source = script(&format!("// @id: {id}"));
            assert_eq!(error_of(&source), PluginError::BuiltinId, "{id}");
        }
        let longest = "a".repeat(MAX_ID_LENGTH);
        assert!(validate_script(&script(&format!("// @id: {longest}")), "s", APP).is_ok());
    }

    #[test]
    fn test_homepage_must_be_a_web_address() {
        for url in [
            "javascript:alert(1)",
            "file:///c:/x",
            "example.com",
            "https://",
            "https:///path",
            "https://exam ple.com",
        ] {
            let source = script(&format!("// @homepage: {url}"));
            assert_eq!(error_of(&source), PluginError::InvalidHomepage, "{url}");
        }
    }

    #[test]
    fn test_min_app_version() {
        let check = |needed: &str, app: &str| {
            validate_script(&script(&format!("// @min_app_version: {needed}")), "s", app)
                .map(|_| ())
        };
        for (needed, app) in [
            ("0.11.0", "0.11.0"),
            ("0.9.9", "0.11.0"),
            ("0.11.0", "0.11.0-beta.1"),
            ("0.11.0", "1.0.0"),
        ] {
            assert_eq!(check(needed, app), Ok(()), "{needed} on {app}");
        }
        assert_eq!(
            check("0.11.1", "0.11.0"),
            Err(PluginError::NeedsNewerApp("0.11.1".into()))
        );
        for needed in ["1", "1.0", "1.0.0.0", "+1.0.0", "1..0", "v1.0.0", "1.0.x"] {
            assert_eq!(
                check(needed, "9.0.0"),
                Err(PluginError::InvalidMinAppVersion),
                "{needed}"
            );
        }
    }

    #[test]
    fn test_entry_point_is_checked() {
        let header = "// @name: A\n// @type: import\n";
        for body in [
            "",
            "fn parse(a, b) { [] }",
            "fn format_entries(e) { [] }",
            "let parse = |content| [];",
            "fn Map.parse(content) { [] }",
            "fn Map.parse() { }",
        ] {
            assert_eq!(
                error_of(&format!("{header}{body}")),
                PluginError::MissingEntryPoint("parse".into()),
                "{body}"
            );
        }
        for body in [
            "fn parse() { }",
            "fn parse(c) { [] }",
            "fn parse() { } fn parse(c) { [] }",
        ] {
            assert!(validate_script(&format!("{header}{body}"), "a", "1.0.0").is_ok());
        }
        let export = "// @name: A\n// @type: export\nfn parse(c) { [] }";
        assert_eq!(
            error_of(export),
            PluginError::MissingEntryPoint("format_entries".into())
        );
    }

    #[test]
    fn test_a_private_entry_point_can_be_called() {
        use crate::import::{collect_entries, ImportReader};
        use crate::plugin::rhai_loader::import_script::RhaiImportPlugin;
        for parse in ["parse(content) { [] }", "parse() { }"] {
            let source = format!("// @name: A\n// @type: import\nprivate fn {parse}");
            let valid = validate_script(&source, "s", APP).unwrap();
            let plugin = RhaiImportPlugin {
                info: valid.plugin.info,
                script: valid.ast,
            };
            assert!(collect_entries(&plugin, ImportReader::from_bytes("")).is_ok());
        }
    }

    #[test]
    fn test_a_script_with_a_syntax_error_reports_the_compiler_message() {
        let error = error_of("// @name: A\n// @type: import\nfn parse(content) { secret");
        assert_eq!(error.code(), "does_not_compile");
        assert!(error.to_string().starts_with("The plugin has an error: "));
    }

    #[test]
    fn test_code_matches_the_serialized_form() {
        let text = || "x".to_string();
        for error in [
            PluginError::Unreadable(text()),
            PluginError::TooLarge,
            PluginError::MissingName,
            PluginError::MissingType,
            PluginError::UnknownType(text()),
            PluginError::InvalidId,
            PluginError::BuiltinId,
            PluginError::InvalidHomepage,
            PluginError::InvalidMinAppVersion,
            PluginError::NeedsNewerApp(text()),
            PluginError::DoesNotCompile(text()),
            PluginError::MissingEntryPoint(text()),
            PluginError::DuplicateId(text()),
            PluginError::NotAScriptFile,
            PluginError::InvalidFileName,
            PluginError::ChangedSinceInspection,
            PluginError::AlreadyInstalled,
            PluginError::TypeChanged,
            PluginError::FileNameTaken(text()),
            PluginError::NotInstalled,
            PluginError::BuiltinPlugin,
            PluginError::NotSaved(text()),
            PluginError::NotRemoved(text()),
        ] {
            let json = serde_json::to_value(&error).unwrap();
            assert_eq!(json["code"], error.code());
            // The frontend replaces messages that look like paths or file errors.
            let message = error.to_string();
            assert!(!message.contains(['/', '\\']), "{message}");
            assert!(!message.starts_with("Failed to"), "{message}");
        }
    }
}
