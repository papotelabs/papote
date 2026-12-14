//! The five agent tools as `tools/list` gives them (wiki: Files plugin › The agent's tools).

use crate::limits::{MAX_CONTEXT, MAX_MATCHES};
use serde_json::{Value, json};

/// The tools' names, descriptions and argument schemas.
pub fn tools() -> Value {
    let path = json!({ "type": "string", "description": "Relative to the workspace folder." });
    let version = json!({ "type": "string", "description": "The version your last read or search of this file answered." });
    json!([
        {
            "name": "read",
            "description": "Reads a file of the workspace, numbered, with its version. Read narrow first: \
                search, then outline, then a range (from, to), the whole file last; a whole file over the read \
                limit is refused. A binary file answers its type and size, never bytes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "outline": { "type": "boolean", "description": "Headings or top-level blocks instead of the text." },
                    "from": { "type": "integer", "minimum": 1, "description": "First line, inclusive." },
                    "to": { "type": "integer", "minimum": 1, "description": "Last line, inclusive." },
                    "force": { "type": "boolean", "description": "Read again although unchanged (every read answers the text for now)." },
                },
                "required": ["path"],
                "additionalProperties": false,
            },
        },
        {
            "name": "search",
            "description": "Searches the workspace. With path naming one file: its matching lines and version (works on \
                files too large to read). With a folder, a glob or no path: counts per file first; lines: true adds the \
                matching lines. names: true searches file names. Skips excluded, .gitignored and binary files.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string", "description": "Plain text: | and other regex operators are literal unless regex: true. May be empty with names: true." },
                    "names": { "type": "boolean", "description": "Search file paths, not contents." },
                    "path": { "type": "string", "description": "A folder, a file or a glob, relative to the workspace." },
                    "regex": { "type": "boolean", "description": "Read query as a regular expression (a|b, x.*y). Default false." },
                    "caseSensitive": { "type": "boolean", "description": "Default false." },
                    "lines": { "type": "boolean", "description": "Matching lines too, for a folder or glob." },
                    "context": { "type": "integer", "minimum": 0, "maximum": MAX_CONTEXT, "description": "Lines around each match, for one file." },
                    "maxMatches": { "type": "integer", "minimum": 1, "maximum": MAX_MATCHES, "description": "Matching lines returned per file (default: the searchMaxMatches setting)." },
                },
                "required": ["query"],
                "additionalProperties": false,
            },
        },
        {
            "name": "edit",
            "description": "Replaces text in an existing file: old (exact text, found once) or lines (\"16-17\", needs \
                version) by new. Answers the lines changed and the new version, never the file. Refused when the file \
                changed since your read.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "old": { "type": "string" },
                    "new": { "type": "string" },
                    "lines": { "type": "string", "description": "A line range such as \"16-17\", instead of old." },
                    "version": version,
                },
                "required": ["path", "new"],
                "additionalProperties": false,
            },
        },
        {
            "name": "write",
            "description": "Creates a file (and its folder) or replaces its whole content. Over an existing file, \
                version is required and the write is refused when the file changed since your read. Meant for new files.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": path, "content": { "type": "string" }, "version": version },
                "required": ["path", "content"],
                "additionalProperties": false,
            },
        },
        {
            "name": "delete",
            "description": "Moves one file of the workspace to the system trash, never a folder; the person can \
                undo it. With version, refused when the file changed since your read. A link is trashed itself, \
                never followed. Papote asks the person first.",
            "inputSchema": {
                "type": "object",
                "properties": { "path": path, "version": version },
                "required": ["path"],
                "additionalProperties": false,
            },
        },
    ])
}
