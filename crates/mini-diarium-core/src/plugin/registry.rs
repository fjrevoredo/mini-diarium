use super::{ExportPlugin, ImportPlugin, PluginDetails, PluginFailure, PluginInfo, PluginKind};
use std::sync::Arc;

/// Central registry holding all import and export plugins (built-in and Rhai scripts), and
/// the scripts that could not be loaded.
///
/// A registry does not change after it is built: a reload builds a new one and replaces the
/// old one. `find_*` returns a shared plugin, so a caller releases its lock on the registry
/// before it runs the plugin, and a run in progress keeps the version it started with.
#[derive(Default)]
pub struct PluginRegistry {
    importers: Vec<Arc<dyn ImportPlugin>>,
    exporters: Vec<Arc<dyn ExportPlugin>>,
    failures: Vec<PluginFailure>,
}

impl PluginRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_importer(&mut self, plugin: Box<dyn ImportPlugin>) {
        self.importers.push(plugin.into());
    }

    pub fn register_exporter(&mut self, plugin: Box<dyn ExportPlugin>) {
        self.exporters.push(plugin.into());
    }

    pub fn list_importers(&self) -> Vec<PluginInfo> {
        self.importers.iter().map(|p| p.info()).collect()
    }

    pub fn list_exporters(&self) -> Vec<PluginInfo> {
        self.exporters.iter().map(|p| p.info()).collect()
    }

    pub fn find_importer(&self, id: &str) -> Option<Arc<dyn ImportPlugin>> {
        self.importers.iter().find(|p| p.info().id == id).cloned()
    }

    pub fn find_exporter(&self, id: &str) -> Option<Arc<dyn ExportPlugin>> {
        self.exporters.iter().find(|p| p.info().id == id).cloned()
    }

    /// All loaded plugins, import plugins first.
    pub fn list_all(&self) -> Vec<PluginDetails> {
        let details = |kind| move |info| PluginDetails { info, kind };
        let importers = self.list_importers().into_iter();
        let exporters = self.list_exporters().into_iter();
        importers
            .map(details(PluginKind::Import))
            .chain(exporters.map(details(PluginKind::Export)))
            .collect()
    }

    /// The scripts in the plugins folder that are not loaded.
    pub fn failures(&self) -> &[PluginFailure] {
        &self.failures
    }

    pub(super) fn add_failure(&mut self, failure: PluginFailure) {
        self.failures.push(failure);
    }

    pub(super) fn find(&self, id: &str) -> Option<PluginDetails> {
        self.list_all().into_iter().find(|p| p.info.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::queries::DiaryEntry;
    use crate::import::{EntrySink, ImportReader};
    use std::collections::HashMap;

    struct DummyImporter;
    impl ImportPlugin for DummyImporter {
        fn info(&self) -> PluginInfo {
            PluginInfo {
                id: "test:dummy-import".into(),
                name: "Dummy Importer".into(),
                file_extensions: vec!["txt".into()],
                builtin: false,
                ..Default::default()
            }
        }
        fn import(&self, _input: ImportReader, _sink: EntrySink) -> Result<(), String> {
            Ok(())
        }
    }

    struct DummyExporter;
    impl ExportPlugin for DummyExporter {
        fn info(&self) -> PluginInfo {
            PluginInfo {
                id: "test:dummy-export".into(),
                name: "Dummy Exporter".into(),
                file_extensions: vec!["txt".into()],
                builtin: false,
                ..Default::default()
            }
        }
        fn export(
            &self,
            _entries: Vec<DiaryEntry>,
            _tags: &HashMap<i64, Vec<String>>,
            _attachments: &crate::export::AttachmentsMap,
        ) -> Result<crate::plugin::ExportOutput, String> {
            Ok(crate::plugin::ExportOutput {
                content: String::new(),
                ..Default::default()
            })
        }
    }

    #[test]
    fn test_register_and_list_importers() {
        let mut reg = PluginRegistry::new();
        reg.register_importer(Box::new(DummyImporter));
        let list = reg.list_importers();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "test:dummy-import");
    }

    #[test]
    fn test_register_and_list_exporters() {
        let mut reg = PluginRegistry::new();
        reg.register_exporter(Box::new(DummyExporter));
        let list = reg.list_exporters();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].id, "test:dummy-export");
    }

    #[test]
    fn test_find_importer() {
        let mut reg = PluginRegistry::new();
        reg.register_importer(Box::new(DummyImporter));
        assert!(reg.find_importer("test:dummy-import").is_some());
        assert!(reg.find_importer("nonexistent").is_none());
    }

    #[test]
    fn test_find_exporter() {
        let mut reg = PluginRegistry::new();
        reg.register_exporter(Box::new(DummyExporter));
        assert!(reg.find_exporter("test:dummy-export").is_some());
        assert!(reg.find_exporter("nonexistent").is_none());
    }

    #[test]
    fn test_empty_registry() {
        let reg = PluginRegistry::new();
        assert_eq!(reg.list_importers().len(), 0);
        assert_eq!(reg.list_exporters().len(), 0);
    }
}
