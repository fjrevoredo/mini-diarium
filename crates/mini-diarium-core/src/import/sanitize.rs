//! Allowlist sanitizer for the HTML of imported entries.
//!
//! Keep the allowlist in step with the editor extensions (`DiaryEditor.tsx`) and with
//! `src/lib/sanitize-html.ts`, which applies the same rules in the WebView.

use ammonia::{Builder, Url};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

/// Elements that the editor stores.
const EDITOR_TAGS: &[&str] = &[
    "a",
    "b",
    "blockquote",
    "br",
    "code",
    "del",
    "em",
    "figure",
    "h1",
    "h2",
    "h3",
    "hr",
    "i",
    "img",
    "li",
    "mark",
    "ol",
    "p",
    "pre",
    "s",
    "span",
    "strike",
    "strong",
    "u",
    "ul",
];

/// Containers that the editor turns into paragraphs or plain text. They stay, without any
/// attribute, because removing them joins the text of neighbours: `<div>a</div><div>b</div>`
/// would become `ab`.
const CONTAINER_TAGS: &[&str] = &[
    "address",
    "article",
    "aside",
    "caption",
    "dd",
    "div",
    "dl",
    "dt",
    "figcaption",
    "footer",
    "h4",
    "h5",
    "h6",
    "header",
    "main",
    "section",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
];

/// Elements whose content is not text of the entry and goes with them.
const DROPPED_WITH_CONTENT: &[&str] = &[
    "iframe", "math", "noembed", "noframes", "object", "script", "style", "svg", "template",
    "title",
];

const STYLE_PROPERTIES: &[&str] = &[
    "background-color",
    "color",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "text-align",
    "text-decoration",
    "text-decoration-line",
];

/// The CSS functions that can occur in [`STYLE_PROPERTIES`]. All of them must be in the list of
/// ammonia: for an unknown function its CSS filter writes only the name and the bracket.
const STYLE_FUNCTIONS: &[&str] = &[
    "calc",
    "clamp",
    "color",
    "color-mix",
    "hsl",
    "hwb",
    "lab",
    "lch",
    "light-dark",
    "max",
    "min",
    "oklab",
    "oklch",
    "rgb",
    "url",
];

/// The image formats of the image store.
const IMAGE_PREFIXES: &[&str] = &[
    "data:image/png;base64,",
    "data:image/jpeg;base64,",
    "data:image/gif;base64,",
    "data:image/webp;base64,",
    "data:image/bmp;base64,",
];

static SANITIZER: LazyLock<Builder<'static>> = LazyLock::new(|| {
    let mut builder = Builder::empty();
    builder
        .tags(EDITOR_TAGS.iter().chain(CONTAINER_TAGS).copied().collect())
        .clean_content_tags(DROPPED_WITH_CONTENT.iter().copied().collect())
        .generic_attributes(HashSet::from(["style"]))
        .tag_attributes(HashMap::from([
            ("a", HashSet::from(["href", "rel", "title"])),
            ("code", HashSet::from(["class"])),
            ("figure", HashSet::from(["class"])),
            ("h1", HashSet::from(["dir"])),
            ("h2", HashSet::from(["dir"])),
            ("h3", HashSet::from(["dir"])),
            (
                "img",
                HashSet::from(["alt", "height", "src", "title", "width"]),
            ),
            ("mark", HashSet::from(["data-color"])),
            ("ol", HashSet::from(["start", "type"])),
            ("p", HashSet::from(["dir"])),
            ("span", HashSet::from(["class"])),
        ]))
        .filter_style_properties(STYLE_PROPERTIES.iter().copied().collect())
        // `data` is for images only; `filter_attribute` refuses it for links.
        .url_schemes(HashSet::from(["data", "http", "https", "mailto", "tel"]))
        .link_rel(None)
        .attribute_filter(filter_attribute);
    builder
});

fn filter_attribute<'v>(tag: &str, name: &str, value: &'v str) -> Option<Cow<'v, str>> {
    if name == "style" {
        return (!CONTAINER_TAGS.contains(&tag))
            .then(|| allowed_style(value))
            .flatten()
            .map(Cow::Owned);
    }
    let keep = match (tag, name) {
        ("img", "src") => IMAGE_PREFIXES.iter().any(|p| value.starts_with(p)),
        ("a", "href") => !Url::parse(value).is_ok_and(|url| url.scheme() == "data"),
        ("span", "class") => value == "timestamp",
        ("figure", "class") => value == "image-container",
        ("code", "class") => value.starts_with("language-") && !value.contains(char::is_whitespace),
        _ => true,
    };
    keep.then_some(Cow::Borrowed(value))
}

/// The supported declarations of a `style` value with their names in lower case, or `None`
/// when there are none.
///
/// Prepares the value for the CSS filter of ammonia, which compares names with case and leaves
/// an empty attribute behind. That filter parses the result again and has the last word.
fn allowed_style(style: &str) -> Option<String> {
    let (mut quote, mut depth) = (None, 0usize);
    let declarations = style.split(|c| {
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (Some(_), _) => (),
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth = depth.saturating_sub(1),
            _ => (),
        }
        c == ';' && quote.is_none() && depth == 0
    });
    let kept: Vec<String> = declarations
        .filter_map(|declaration| {
            let (name, value) = declaration.split_once(':')?;
            let (name, value) = (name.trim().to_ascii_lowercase(), value.trim());
            if value.is_empty() || !STYLE_PROPERTIES.contains(&name.as_str()) {
                return None;
            }
            supported_functions(value).map(|value| format!("{name}:{value}"))
        })
        .collect();
    (!kept.is_empty()).then(|| kept.join(";"))
}

/// The value with `rgba` and `hsla` written as `rgb` and `hsl`, which mean the same in CSS, or
/// `None` when it has a function that is not in [`STYLE_FUNCTIONS`].
fn supported_functions(value: &str) -> Option<String> {
    let mut out = String::with_capacity(value.len());
    let mut quote = None;
    for c in value.chars() {
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (Some(_), _) => (),
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => {
                let is_name = |c: char| c.is_alphanumeric() || matches!(c, '-' | '_' | '\\');
                let start = out.trim_end_matches(is_name).len();
                let name = match out[start..].to_ascii_lowercase().as_str() {
                    "rgba" => "rgb".to_string(),
                    "hsla" => "hsl".to_string(),
                    name => name.to_string(),
                };
                // A group without a function name has no meaning in these properties.
                if !STYLE_FUNCTIONS.contains(&name.as_str()) {
                    return None;
                }
                out.truncate(start);
                out.push_str(&name);
            }
            _ => (),
        }
        out.push(c);
    }
    Some(out)
}

/// Removes everything from `html` that the editor cannot store: scripts, styles, event
/// handlers, unknown elements and attributes, and images that are not embedded in the text.
pub(super) fn sanitize_entry_html(html: &str) -> String {
    drop_images_without_src(&SANITIZER.clean(html).to_string())
}

/// Drops the `<img>` tags whose address the sanitizer refused.
///
/// Works on serialized sanitizer output only: there `<`, `>` and `"` are always escaped inside
/// attribute values, so a tag ends at the first `>` and ` src="` is always the attribute.
fn drop_images_without_src(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(start) = rest.find("<img") {
        let end = rest[start..]
            .find('>')
            .map_or(rest.len(), |i| start + i + 1);
        out.push_str(&rest[..start]);
        if rest[start..end].contains(" src=\"") {
            out.push_str(&rest[start..end]);
        }
        rest = &rest[end..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_everything_the_editor_writes() {
        for html in [
            "<h1>One</h1><h2>Two</h2><h3>Three</h3><hr><p></p>",
            r#"<p dir="rtl">a<br>b <strong>c</strong> <em>d</em> <u>e</u> <s>f</s> <code>g</code></p>"#,
            r#"<p style="text-align:center">centered</p>"#,
            r##"<p><mark data-color="#faf594" style="background-color:#faf594;color:inherit">m</mark></p>"##,
            r#"<p><span style="color:rgb(255, 0, 0);font-family:Georgia;font-size:18px">s</span></p>"#,
            r#"<p><span class="timestamp">10:30</span></p>"#,
            r#"<ul><li><p>a</p></li></ul><ol start="3"><li><p>b</p></li></ol>"#,
            r#"<blockquote><p>q</p></blockquote><pre><code class="language-rust">let a = 1 &lt; 2;
</code></pre>"#,
            r#"<p><a rel="noopener noreferrer nofollow" href="https://example.com/?a=1&amp;b=2">l</a></p>"#,
            r#"<p><a href="mailto:a@example.com">m</a> <a href="tel:+491">t</a></p>"#,
            r#"<figure class="image-container" style="text-align:right"><img src="data:image/png;base64,AAAA" alt="x" title="y"></figure>"#,
        ] {
            assert_eq!(sanitize_entry_html(html), html);
        }
    }

    #[test]
    fn keeps_the_fallbacks_of_a_font_family() {
        // The CSS serializer adds a space before the comma, which has no meaning in CSS.
        assert_eq!(
            sanitize_entry_html(r#"<span style="font-family: Georgia, serif">a</span>"#),
            r#"<span style="font-family:Georgia , serif">a</span>"#
        );
    }

    #[test]
    fn removes_active_content_and_unknown_markup() {
        for (html, expected) in [
            ("a<script>alert(1)</script>b", "ab"),
            ("<style>* { display: none }</style><p>a</p>", "<p>a</p>"),
            ("<p onclick=\"x()\" id=i class=\"fixed\">a</p>", "<p>a</p>"),
            (
                "<svg><style>*{}</style><script>x</script></svg><p>a</p>",
                "<p>a</p>",
            ),
            ("<iframe src=\"https://e.example\">x</iframe>a", "a"),
            (
                "<form action=\"https://e.example\"><input value=v><button>b</button></form>",
                "b",
            ),
            (
                "<link rel=stylesheet href=\"https://e.example\"><meta http-equiv=refresh>a",
                "a",
            ),
            ("<!-- c -->a", "a"),
            ("<a href=\"javascript:alert(1)\">a</a>", "<a>a</a>"),
            ("<a href=\"data:text/html,x\">a</a>", "<a>a</a>"),
            ("<a href=\"da\nta:text/html,x\">a</a>", "<a>a</a>"),
            ("<span class=\"timestamp fixed\">a</span>", "<span>a</span>"),
            (
                "<div style=\"color:red\" class=x>a</div><div>b</div>",
                "<div>a</div><div>b</div>",
            ),
            (
                "<p style=\"position:fixed;color:red;background:url(https://e.example)\">a</p>",
                "<p style=\"color:red\">a</p>",
            ),
            (
                "<p style=\"position:fixed\">a</p><p style=\";\">b</p><p style>c</p>",
                "<p>a</p><p>b</p><p>c</p>",
            ),
            (
                "<p style=\"COLOR: red; Text-Align :center;color\">a</p>",
                "<p style=\"color:red;text-align:center\">a</p>",
            ),
            (
                "<p style=\"background:url('a;color:blue');font-family:'x;y'\">a</p>",
                "<p style=\"font-family:&quot;x;y&quot;\">a</p>",
            ),
            (
                "<p style=\"color:url(https://e.example/x)\">a</p>",
                "<p style=\"color:url(&quot;https://e.example/x&quot;)\">a</p>",
            ),
        ] {
            assert_eq!(sanitize_entry_html(html), expected, "{html}");
        }
    }

    #[test]
    fn keeps_colors_and_drops_unsupported_css_functions() {
        for (style, expected) in [
            ("color:rgba(1, 2, 3, 0.5)", "color:rgb(1, 2, 3, 0.5)"),
            (
                "background-color:RGBA(1,2,3,.5);color:red",
                "background-color:rgb(1, 2, 3, 0.5);color:red",
            ),
            (
                "color:hsla(10, 20%, 30%, 0.5)",
                "color:hsl(10, 20%, 30%, 0.5)",
            ),
            (
                "color:color-mix(in srgb, rgba(1, 2, 3, 0.5), red)",
                "color:color-mix(in srgb, rgb(1, 2, 3, 0.5), red)",
            ),
            (
                "font-family:'rgba(x) var(y)'",
                "font-family:&quot;rgba(x) var(y)&quot;",
            ),
            ("color:var(--x);font-size:18px", "font-size:18px"),
            (
                "color:rgb(var(--x));font-size:calc(1px + 2px)",
                "font-size:calc(1px + 2px)",
            ),
            ("color:(red);font-size:18px", "font-size:18px"),
            (
                "color:\u{e9}rgba(1, 2, 3, 0.5);font-size:18px",
                "font-size:18px",
            ),
        ] {
            let html = format!("<p style=\"{style}\">a</p>");
            let clean = sanitize_entry_html(&html);
            assert_eq!(clean, format!("<p style=\"{expected}\">a</p>"), "{style}");
            assert_eq!(sanitize_entry_html(&clean), clean, "{style}");
        }
        assert_eq!(
            sanitize_entry_html("<p style=\"color:var(--x)\">a</p>"),
            "<p>a</p>"
        );
    }

    #[test]
    fn every_supported_css_function_survives_the_css_filter() {
        for name in STYLE_FUNCTIONS.iter().filter(|name| **name != "url") {
            let html = format!("<p style=\"color:{name}(1)\">a</p>");
            assert_eq!(sanitize_entry_html(&html), html);
        }
    }

    #[test]
    fn deeply_nested_css_functions_do_not_panic() {
        let style = format!("color:{}1{}", "calc(".repeat(200), ")".repeat(200));
        let clean = sanitize_entry_html(&format!("<p style=\"{style}\">a</p>"));
        assert!(clean.ends_with(">a</p>"), "{clean}");
    }

    #[test]
    fn drops_every_image_that_is_not_embedded() {
        for src in [
            "https://e.example/a.png",
            "//e.example/a.png",
            "a.png",
            "file:///c:/a.png",
            "ftp://e.example/a.png",
            "image-id://1",
            "data:image/svg+xml;base64,AAAA",
            "data:text/html;base64,AAAA",
        ] {
            let html =
                format!(r#"<p>a<img alt="x" src='{src}' srcset="https://e.example 2x">b</p>"#);
            assert_eq!(sanitize_entry_html(&html), "<p>ab</p>", "{src}");
        }
        assert_eq!(sanitize_entry_html("a<img>b<img src=x"), "ab");
    }

    #[test]
    fn image_syntax_inside_attribute_values_stays_text() {
        let html = r#"<img src="data:image/png;base64,AAAA" alt="<img> &quot; src=&quot;"><a title="<img>">t</a>"#;
        let clean = sanitize_entry_html(html);
        assert!(
            clean.contains("AAAA") && clean.ends_with("t</a>"),
            "{clean}"
        );
        assert_eq!(clean.matches("<img").count(), 1, "{clean}");
        assert_eq!(sanitize_entry_html(&clean), clean);
    }

    #[test]
    fn deeply_nested_markup_does_not_overflow_the_stack() {
        let html = format!("{}a", "<div>".repeat(5_000));
        assert!(sanitize_entry_html(&html).contains('a'));
    }
}
