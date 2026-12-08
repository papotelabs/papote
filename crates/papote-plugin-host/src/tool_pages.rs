//! A plugin's tools at its start: `tools/list` asked page by page, following `nextCursor`, at
//! most [`MAX_PAGES`] pages, each read by the core's rules ([`tool_page`]). What is left out
//! (a bad tool, a name repeated across pages, pages past the last one read) is said in
//! [`Listed::faults`], which the start logs: the plugin then runs with part of its tools, and
//! the log tells why.

use papote_core::plugin::PluginError;
use papote_core::plugin::mcp::tool_page;
use papote_core::plugin::names::PluginId;
use papote_core::provider::ToolSpec;
use serde_json::{Value, json};
use std::future::Future;

/// The most `tools/list` pages read at a start: a plugin that pages for ever does not hold
/// the start until its timeout.
pub(crate) const MAX_PAGES: usize = 20;

/// The tools a plugin listed, and what was left out of them and why.
#[derive(Debug, Default)]
pub(crate) struct Listed {
    pub tools: Vec<ToolSpec>,
    pub faults: Vec<String>,
}

/// Lists the tools of plugin `id`, asking each page with `ask` (the params of one
/// `tools/list`). An error of `ask` fails the list.
pub(crate) async fn list_tools<F, Fut>(id: &PluginId, mut ask: F) -> Result<Listed, PluginError>
where
    F: FnMut(Value) -> Fut,
    Fut: Future<Output = Result<Value, PluginError>>,
{
    let mut listed = Listed::default();
    let mut cursor: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let params = match &cursor {
            Some(c) => json!({ "cursor": c }),
            None => json!({}),
        };
        let page = tool_page(id, &ask(params).await?);
        listed.faults.extend(page.faults);
        // A name repeated on a later page is left out, as within a page.
        for tool in page.tools {
            if listed.tools.iter().any(|t| t.name == tool.name) {
                listed
                    .faults
                    .push(format!("tool {} is listed twice", tool.name));
            } else {
                listed.tools.push(tool);
            }
        }
        cursor = page.next_cursor;
        if cursor.is_none() {
            return Ok(listed);
        }
    }
    listed.faults.push(format!(
        "tools/list still had a next page after {MAX_PAGES}: the tools on the pages after it \
         are left out"
    ));
    Ok(listed)
}

#[cfg(test)]
mod tests {
    // A broken test setup panics: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn page(n: usize, more: bool) -> Value {
        let mut page =
            json!({ "tools": [{ "name": format!("t{n}"), "inputSchema": { "type": "object" } }] });
        if more {
            page["nextCursor"] = json!(format!("c{n}"));
        }
        page
    }

    #[tokio::test]
    async fn the_pages_are_followed_to_the_last() {
        let id = PluginId::parse("demo").unwrap();
        let mut asked = Vec::new();
        let listed = list_tools(&id, |params| {
            asked.push(params);
            let n = asked.len();
            async move { Ok(page(n, n < 3)) }
        })
        .await
        .unwrap();
        assert_eq!(listed.tools.len(), 3);
        assert!(listed.faults.is_empty(), "{:?}", listed.faults);
        assert_eq!(asked[1], json!({ "cursor": "c1" }));
    }

    #[tokio::test]
    async fn a_plugin_that_pages_for_ever_is_cut_and_told() {
        let id = PluginId::parse("demo").unwrap();
        let mut n = 0;
        let listed = list_tools(&id, |_| {
            n += 1;
            let p = page(n, true);
            async move { Ok(p) }
        })
        .await
        .unwrap();
        assert_eq!(n, MAX_PAGES);
        assert_eq!(listed.tools.len(), MAX_PAGES);
        assert!(listed.faults.last().unwrap().contains("left out"));
    }
}
