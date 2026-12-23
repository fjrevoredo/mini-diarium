//! One run of an export script.
//!
//! `format_entries()` reads one entry at a time and writes the file in parts, so the size of the
//! journal has no limit. `format_entries(entries)` gets the complete list and returns the text of
//! the file. If a script has both, `format_entries()` runs, so one file can support older
//! versions of Fenmark.

use super::runtime::{create_sandboxed_engine, end_script, MAX_STRING_SIZE};
use super::validate::has_function;
use crate::export::{ExportEntry, ExportHandle};
use crate::plugin::{ExportPlugin, PluginInfo, PluginKind};
use rhai::{Array, Dynamic, Engine, FuncArgs, Map, Scope, AST};

/// The titles and texts of all entries for `format_entries(entries)`. Rhai refuses a larger list.
/// Tests use small limits, because large texts take long in a debug build.
const MAX_LIST_BYTES: usize = if cfg!(test) {
    1024 * 1024
} else {
    MAX_STRING_SIZE
};
/// The title and text of one entry for `next_entry()`. A value has at most [`MAX_STRING_SIZE`],
/// and the rest is for the dates, tags and file names.
const MAX_ENTRY_BYTES: usize = if cfg!(test) {
    1024 * 1024
} else {
    MAX_STRING_SIZE - 1024 * 1024
};

pub(super) struct RhaiExportPlugin {
    pub(super) info: PluginInfo,
    pub(super) script: AST,
}

impl ExportPlugin for RhaiExportPlugin {
    fn info(&self) -> PluginInfo {
        self.info.clone()
    }

    fn export(&self, handle: ExportHandle) -> Result<(), String> {
        let engine = create_sandboxed_engine({
            let handle = handle.clone();
            move || handle.check().is_err().then_some(Dynamic::UNIT)
        });
        if has_function(&self.script, PluginKind::Export.entry_point(), 0) {
            self.export_in_parts(engine, &handle)
        } else {
            self.export_list(&engine, &handle)
        }
    }
}

impl RhaiExportPlugin {
    /// Runs `format_entries()`.
    fn export_in_parts(&self, mut engine: Engine, handle: &ExportHandle) -> Result<(), String> {
        register_functions(&mut engine, handle);
        let returned = self.call(&engine, handle, ())?;
        if returned.is_string() {
            return Err(
                "Rhai script error: format_entries() without a parameter must not return a text. \
                 Give each part to write. Nothing was exported."
                    .to_string(),
            );
        }
        Ok(())
    }

    /// Runs `format_entries(entries)`.
    fn export_list(&self, engine: &Engine, handle: &ExportHandle) -> Result<(), String> {
        let returned = self.call(engine, handle, (all_entries(handle)?,))?;
        let text = returned
            .into_string()
            .map_err(|_| "Rhai script error: format_entries(entries) must return a text")?;
        handle.write(&text)
    }

    fn call(
        &self,
        engine: &Engine,
        handle: &ExportHandle,
        arguments: impl FuncArgs,
    ) -> Result<Dynamic, String> {
        let name = PluginKind::Export.entry_point();
        let result = engine.call_fn(&mut Scope::new(), &self.script, name, arguments);
        // First, because the error of the script is then only a result of this one.
        handle.check()?;
        result.map_err(|e| format!("Rhai script error: {e}"))
    }
}

fn all_entries(handle: &ExportHandle) -> Result<Array, String> {
    let (mut entries, mut bytes) = (Array::new(), 0);
    while let Some(item) = handle.next_entry()? {
        bytes += text_bytes(&item);
        if bytes > MAX_LIST_BYTES {
            return Err(format!(
                "The entries are too large for this plugin ({} MB is the limit). Select a shorter \
                 period, or ask the author for a version that reads one entry at a time. Nothing \
                 was exported.",
                MAX_LIST_BYTES / 1_048_576
            ));
        }
        entries.push(to_map(item).into());
    }
    Ok(entries)
}

fn register_functions(engine: &mut Engine, handle: &ExportHandle) {
    let run = handle.clone();
    // `()` comes after the last entry.
    engine.register_fn("next_entry", move || {
        end_script(run.next_entry().and_then(|item| match item {
            // Rhai would refuse the value with an error that `try` can catch.
            Some(item) if text_bytes(&item) > MAX_ENTRY_BYTES => Err(run.fail(format!(
                "An entry is too large for a plugin ({} MB is the limit). Nothing was exported.",
                MAX_ENTRY_BYTES / 1_048_576
            ))),
            Some(item) => Ok(with_details(item).into()),
            None => Ok(Dynamic::UNIT),
        }))
    });

    let run = handle.clone();
    // `Dynamic`, because Rhai reports a wrong type as an error that `try` can catch.
    engine.register_fn("write", move |text: Dynamic| {
        end_script(match text.read_lock::<rhai::ImmutableString>() {
            Some(text) => run.write(&text),
            None => Err(run.fail(format!(
                "The script called write with a value of the type {}. It must be a text. Nothing \
                 was exported.",
                text.type_name()
            ))),
        })
    });
}

fn text_bytes(item: &ExportEntry) -> usize {
    item.entry.title.len() + item.entry.text.len()
}

fn to_map(item: ExportEntry) -> Map {
    let entry = item.entry;
    let mut map = Map::new();
    map.insert("date".into(), entry.date.into());
    map.insert("title".into(), entry.title.into());
    map.insert("text".into(), entry.text.into());
    map.insert("word_count".into(), i64::from(entry.word_count).into());
    map.insert("date_created".into(), entry.date_created.into());
    map.insert("date_updated".into(), entry.date_updated.into());
    if let Some(metadata) = entry.metadata {
        if let Some(family) = metadata.font_family {
            map.insert("font_family".into(), family.into());
        }
        if let Some(size) = metadata.font_size {
            map.insert("font_size".into(), Dynamic::from(size));
        }
    }
    map
}

/// The map of [`to_map`], with the tags and the names, types and sizes of the attachments. The
/// content of an attachment never goes to a script.
fn with_details(mut item: ExportEntry) -> Map {
    let tags: Array = item.tags.drain(..).map(Dynamic::from).collect();
    let attachments: Array = item
        .attachments
        .drain(..)
        .map(|attachment| {
            let mut map = Map::new();
            map.insert("id".into(), attachment.id.into());
            map.insert("name".into(), attachment.name.into());
            map.insert("mime_type".into(), attachment.mime_type.into());
            map.insert("byte_size".into(), attachment.byte_size.into());
            map.into()
        })
        .collect();
    let mut map = to_map(item);
    map.insert("tags".into(), tags.into());
    map.insert("attachments".into(), attachments.into());
    map
}

#[cfg(test)]
mod tests;
