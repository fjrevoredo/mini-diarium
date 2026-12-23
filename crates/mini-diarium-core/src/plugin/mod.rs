pub(crate) mod builtins;
pub(crate) mod registry;
pub mod rhai_loader;

// Curated public façade (see crates/mini-diarium-core/API.md): the registry type and the
// builtin-registration entry point are re-exported at the `plugin` root; the concrete
// builtin plugin structs stay `pub(crate)`.
pub use builtins::register_all;
pub use registry::PluginRegistry;
pub use rhai_loader::PluginError;

use crate::db::DiaryEntry;
use crate::export::{AttachmentAsset, AttachmentsMap};
use crate::import::{EntrySink, ImportReader};
use std::collections::HashMap;

/// Metadata about a plugin, returned to the frontend.
///
/// Everything except `id` and `builtin` of a script is a claim of the file. Nothing verifies it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct PluginInfo {
    pub id: String,
    pub name: String,
    pub file_extensions: Vec<String>,
    pub builtin: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub homepage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub min_app_version: Option<String>,
}

/// What a plugin does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginKind {
    Import,
    Export,
}

/// A plugin together with its type.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PluginDetails {
    #[serde(flatten)]
    pub info: PluginInfo,
    #[serde(rename = "type")]
    pub kind: PluginKind,
}

/// A script in the plugins folder that is not loaded.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PluginFailure {
    pub id: String,
    pub file_name: String,
    pub reason: PluginError,
}

/// A plugin that can parse file content into diary entries for import.
pub trait ImportPlugin: Send + Sync {
    fn info(&self) -> PluginInfo;
    /// Reads `input` and gives each entry to `sink`. Runs without the key and the journal.
    ///
    /// `Ok` means that the input was complete: the entries are stored only then.
    fn import(&self, input: ImportReader, sink: EntrySink) -> Result<(), String>;
}

/// Output from an export plugin: the formatted text content plus optional binary asset files.
///
/// Most plugins return only `content`. The built-in Markdown exporter additionally
/// returns `assets` — a list of `(filename, bytes)` pairs to be written to a
/// sibling `assets/` directory alongside the main output file — and
/// `attachment_assets`, the attachment files the caller must decrypt into that same
/// directory (plugins never receive attachment bytes).
#[derive(Default)]
pub struct ExportOutput {
    pub content: String,
    pub assets: Vec<(String, Vec<u8>)>,
    pub attachment_assets: Vec<AttachmentAsset>,
}

/// A plugin that can export diary entries to a formatted output.
pub trait ExportPlugin: Send + Sync {
    fn info(&self) -> PluginInfo;
    fn export(
        &self,
        entries: Vec<DiaryEntry>,
        tags: &HashMap<i64, Vec<String>>,
        attachments: &AttachmentsMap,
    ) -> Result<ExportOutput, String>;
}
