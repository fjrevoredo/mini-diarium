pub(crate) mod attachments;
pub(crate) mod html;
pub(crate) mod json;
pub(crate) mod markdown;
mod output;
mod run;
#[cfg(test)]
pub(crate) mod test_support;

// Curated public façade (see crates/mini-diarium-core/API.md). The writers of the built-in
// formats stay `pub(crate)`: `plugin::builtins` uses them through `run_export`.
pub use attachments::AttachmentsMap;
pub use html::{generate_print_html, PrintLabels};
pub use run::{
    run_export, run_filtered_export, ExportEntry, ExportHandle, ExportJournal, ExportRequest,
};
