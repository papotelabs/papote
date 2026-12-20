//! What a path is, from its name: the one table behind the editor's language ([`crate::extend`]),
//! the icon of a `file:` link ([`crate::links`]), whether the tab shows it Rendered, and the way
//! `read`'s outline cuts it into symbols ([`crate::read`]).

/// How `read`'s outline finds the symbols of a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outline {
    /// `#` headings (Markdown).
    Headings,
    /// `[section]` lines (TOML, INI).
    Sections,
    /// Top-level blocks of source code.
    Blocks,
}

/// What is known of a path from its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// The editor's language, as the widget guesses it (shell/src/editor/languages.ts).
    pub language: &'static str,
    /// A Lucide icon name among those the shell draws (an unknown name draws a placeholder).
    pub icon: &'static str,
    /// How the outline reads it; `None`: it only shows the first and last lines.
    pub outline: Option<Outline>,
    /// Whether the tab shows it Rendered by default (views/markdown.ts, `MARKDOWN_EXTENSIONS`).
    pub markdown: bool,
}

const fn kind(language: &'static str, icon: &'static str, outline: Option<Outline>, markdown: bool) -> Kind {
    Kind {
        language,
        icon,
        outline,
        markdown,
    }
}

/// A file of no known kind.
const OTHER: Kind = kind("text", "file", None, false);
const CODE: Kind = kind("text", "file-code", Some(Outline::Blocks), false);

/// Extensions, lower case, and their kind.
const KINDS: &[(&[&str], Kind)] = &[
    (&["md", "markdown"], kind("markdown", "file-text", Some(Outline::Headings), true)),
    (&["mdx"], kind("text", "file", Some(Outline::Headings), false)),
    (&["toml"], kind("toml", "file-text", Some(Outline::Sections), false)),
    (&["ini", "cfg"], kind("text", "file", Some(Outline::Sections), false)),
    (&["rs"], kind("rust", "file-code", Some(Outline::Blocks), false)),
    (&["ts", "tsx", "mts", "cts"], kind("typescript", "file-code", Some(Outline::Blocks), false)),
    (&["js", "jsx", "mjs", "cjs"], kind("javascript", "file-code", Some(Outline::Blocks), false)),
    (
        &[
            "py", "go", "java", "kt", "c", "h", "cc", "cpp", "hpp", "cs", "swift", "rb", "php", "scala", "sh", "lua", "zig",
        ],
        CODE,
    ),
    (&["ps1", "css", "html", "vue", "svelte"], kind("text", "file-code", None, false)),
    (&["json", "jsonc"], kind("json", "file-json", None, false)),
    (&["json5"], kind("text", "file-json", None, false)),
    (
        &["png", "jpg", "jpeg", "gif", "webp", "svg", "ico", "bmp", "avif"],
        kind("text", "image", None, false),
    ),
    (&["txt", "yaml", "yml", "csv", "log"], kind("text", "file-text", None, false)),
    // A document of pages: the shell draws no PDF icon, `file-text` is the nearest it has.
    (&["pdf"], kind("text", "file-text", None, false)),
];

/// The kind of the file at `path` (`/` or `\` separated), by its name: `Cargo.lock` is TOML; a
/// name that is only a dot and an extension (`.md`) has none.
pub fn kind_of(path: &str) -> Kind {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    if name == "Cargo.lock" {
        return Kind { language: "toml", ..OTHER };
    }
    let Some((stem, ext)) = name.rsplit_once('.') else { return OTHER };
    if stem.is_empty() {
        return OTHER;
    }
    let ext = ext.to_ascii_lowercase();
    KINDS.iter().find(|(exts, _)| exts.contains(&ext.as_str())).map_or(OTHER, |(_, k)| *k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_name_gives_its_language_icon_outline_and_rendering() {
        let rs = kind_of("src/Main.RS");
        assert_eq!(
            (rs.language, rs.icon, rs.outline, rs.markdown),
            ("rust", "file-code", Some(Outline::Blocks), false)
        );
        let md = kind_of("docs\\a.md");
        assert_eq!(
            (md.language, md.icon, md.outline, md.markdown),
            ("markdown", "file-text", Some(Outline::Headings), true)
        );
        assert_eq!(kind_of("Cargo.lock").language, "toml");
        assert_eq!(kind_of("a.json5").icon, "file-json");
        assert_eq!(kind_of("logo.PNG").icon, "image");
        assert_eq!(kind_of("docs/Spec.PDF").icon, "file-text");
        assert_eq!(kind_of("c/main.cc").outline, Some(Outline::Blocks));
    }

    #[test]
    fn a_name_without_an_extension_or_with_only_one_is_of_no_kind() {
        for p in ["Makefile", ".md", ".gitignore", "dir/.rs", "a."] {
            assert_eq!(kind_of(p), OTHER, "{p}");
        }
        assert!(!kind_of("notes.mdx").markdown);
    }
}
