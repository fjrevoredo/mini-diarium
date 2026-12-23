//! Parsing of the `// @key: value` comment header at the top of a `.rhai` script.

/// The comment header of a script, not validated. An empty value counts as missing.
#[derive(Debug, Default)]
pub(super) struct ScriptHeader {
    pub(super) id: Option<String>,
    pub(super) name: Option<String>,
    /// Lowercase.
    pub(super) plugin_type: Option<String>,
    pub(super) extensions: Vec<String>,
    pub(super) version: Option<String>,
    pub(super) author: Option<String>,
    pub(super) description: Option<String>,
    pub(super) homepage: Option<String>,
    pub(super) min_app_version: Option<String>,
}

/// Reads the `// @key: value` lines from the top of a script. Unknown keys are ignored, so a
/// script that uses keys of a later version still loads.
pub(super) fn parse_header(source: &str) -> ScriptHeader {
    let mut header = ScriptHeader::default();
    for line in source.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if !line.starts_with("//") {
            break; // the header ends at the first line of code
        }
        let comment = line.trim_start_matches('/').trim();
        let Some((key, value)) = comment.strip_prefix('@').and_then(|c| c.split_once(':')) else {
            continue;
        };
        let value = Some(value.trim().to_string()).filter(|v| !v.is_empty());
        match key {
            "id" => header.id = value,
            "name" => header.name = value,
            "type" => header.plugin_type = value.map(|v| v.to_lowercase()),
            "extensions" => header.extensions = split_list(value.as_deref().unwrap_or_default()),
            "version" => header.version = value,
            "author" => header.author = value,
            "description" => header.description = value,
            "homepage" => header.homepage = value,
            "min_app_version" => header.min_app_version = value,
            _ => (),
        }
    }
    header
}

fn split_list(value: &str) -> Vec<String> {
    value
        .split(',')
        .map(|s| s.trim().trim_start_matches('.').to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_header_reads_every_key() {
        let header = parse_header(
            "// @id: my-plugin\n// @name: My Plugin\n\n// @type: Import\n\
             // A normal comment: with a colon\n// @extensions: json, .txt,\n// @version: 1.2\n\
             // @author: Ada\n// @description: Reads: things\n\
             // @homepage: https://example.com/x\n// @min_app_version: 0.11.0\n\
             // @unknown: value\nfn parse(c) { [] }",
        );
        assert_eq!(header.id.as_deref(), Some("my-plugin"));
        assert_eq!(header.name.as_deref(), Some("My Plugin"));
        assert_eq!(header.plugin_type.as_deref(), Some("import"));
        assert_eq!(header.extensions, vec!["json", "txt"]);
        assert_eq!(header.version.as_deref(), Some("1.2"));
        assert_eq!(header.author.as_deref(), Some("Ada"));
        assert_eq!(header.description.as_deref(), Some("Reads: things"));
        assert_eq!(header.homepage.as_deref(), Some("https://example.com/x"));
        assert_eq!(header.min_app_version.as_deref(), Some("0.11.0"));
    }

    #[test]
    fn test_parse_header_stops_at_the_first_line_of_code() {
        let header = parse_header("// @name: Test\nfn parse(c) { [] }\n// @type: import");
        assert_eq!(header.name.as_deref(), Some("Test"));
        assert!(header.plugin_type.is_none());
    }

    #[test]
    fn test_parse_header_treats_empty_values_as_missing() {
        let header = parse_header("// @name:\n// @id:  \n// @extensions:\n");
        assert!(header.name.is_none());
        assert!(header.id.is_none());
        assert!(header.extensions.is_empty());
    }
}
