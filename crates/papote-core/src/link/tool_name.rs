//! The name Papote offers for an outside server's tool (wiki: External MCP servers › Names).
//!
//! A server may name its tools anything; a provider accepts only `^[a-zA-Z0-9_-]{1,64}$` on the
//! wire, and `<link>__<tool>` must fit it. The name offered is derived from the server's, the
//! same list always giving the same names, so the provider's prompt cache keeps its prefix. A
//! call always sends the server's own name ([`super::record::LinkTool::server_name`]).

use super::id::LinkId;
use crate::plugin::names::MAX_TOOL_NAME;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

/// Of a name cut for length, the characters kept before `-` and the hash.
const CUT_TO: usize = 33;
/// Hex digits of the server name's SHA-256 put after a cut name.
const HASH_DIGITS: usize = 4;

/// Steps 1 and 2: every character outside `[A-Za-z0-9_-]` becomes `_`, each run of `_` one;
/// longer than [`MAX_TOOL_NAME`], cut to 33 characters, then `-` and the first 4 hex digits of
/// the SHA-256 of `server_name`. Never empty for a non-empty name, never holds `__` or `.`.
pub fn safe_tool_name(server_name: &str) -> String {
    let mut safe = String::with_capacity(server_name.len());
    for c in server_name.chars() {
        let c = if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
            c
        } else {
            '_'
        };
        if !(c == '_' && safe.ends_with('_')) {
            safe.push(c);
        }
    }
    if safe.len() <= MAX_TOOL_NAME {
        return safe;
    }
    // Only ASCII is left, so a byte is a character.
    safe.truncate(CUT_TO);
    format!("{safe}-{}", short_hash(server_name))
}

fn short_hash(text: &str) -> String {
    let digest = Sha256::digest(text.as_bytes());
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    hex[..HASH_DIGITS].to_owned()
}

/// The offered name of each of `server_names`, by server name. Step 3: a tool the person already
/// has on keeps the name it was offered under (`kept`, by server name), so a tool the server adds
/// never renames it; the others are named in the order of the server's names, sorted, one whose
/// safe name is taken getting `-2`, `-3`… (the safe name cut so the whole stays within
/// [`MAX_TOOL_NAME`]). Repeated server names count once. The same names and the same `kept`
/// always give the same answer, whatever the list's order.
pub fn offered_names<'a>(
    server_names: impl IntoIterator<Item = &'a str>,
    kept: &BTreeMap<String, String>,
) -> BTreeMap<String, String> {
    let sorted: BTreeSet<&str> = server_names.into_iter().collect();
    let mut taken = BTreeSet::new();
    let mut names = BTreeMap::new();
    for server in &sorted {
        if let Some(name) = kept.get(*server)
            && taken.insert(name.clone())
        {
            names.insert((*server).to_owned(), name.clone());
        }
    }
    for server in sorted {
        if names.contains_key(server) {
            continue;
        }
        let base = safe_tool_name(server);
        let mut name = base.clone();
        let mut n = 2u32;
        while taken.contains(&name) {
            let suffix = format!("-{n}");
            let keep = MAX_TOOL_NAME.saturating_sub(suffix.len()).min(base.len());
            name = format!("{}{suffix}", &base[..keep]);
            n += 1;
        }
        taken.insert(name.clone());
        names.insert(server.to_owned(), name);
    }
    names
}

/// `acme` and `search` → `acme.search`, the name Papote, the agent files and the cards use.
pub fn dotted_tool_name(link: &LinkId, tool: &str) -> String {
    format!("{link}.{tool}")
}

/// `acme` and `search` → `acme__search`, the name on the wire to a model.
pub fn wire_tool_name(link: &LinkId, tool: &str) -> String {
    format!("{link}__{tool}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wire_ok(name: &str) -> bool {
        (1..=64).contains(&name.len())
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    }

    #[test]
    fn a_name_is_made_safe() {
        assert_eq!(safe_tool_name("search"), "search");
        assert_eq!(safe_tool_name("Get-Page_2"), "Get-Page_2");
        assert_eq!(safe_tool_name("files.read file"), "files_read_file");
        assert_eq!(safe_tool_name("a..//b"), "a_b");
        assert_eq!(safe_tool_name("a__b"), "a_b");
        assert_eq!(safe_tool_name("créer"), "cr_er");
        assert_eq!(safe_tool_name("!!!"), "_");
    }

    #[test]
    fn a_long_name_is_cut_with_a_stable_hash() {
        let long = format!("{}{}", "x".repeat(40), ".tail");
        let safe = safe_tool_name(&long);
        assert_eq!(safe.len(), MAX_TOOL_NAME);
        assert_eq!(&safe[..34], &format!("{}-", "x".repeat(33)));
        assert_eq!(safe, safe_tool_name(&long), "stable");
        assert_ne!(safe, safe_tool_name(&format!("{}.other", "x".repeat(40))));
        assert_eq!(safe_tool_name(&"y".repeat(38)), "y".repeat(38), "38 fits");
        let id = LinkId::parse(&"l".repeat(24)).unwrap();
        assert!(wire_ok(&wire_tool_name(&id, &safe)));
    }

    #[test]
    fn clashes_take_a_number_in_the_order_of_the_sorted_names() {
        let names = offered_names(["a_b", "a.b", "a b", "a_b-2", "plain"], &none());
        assert_eq!(names["a b"], "a_b");
        assert_eq!(names["a.b"], "a_b-2");
        assert_eq!(names["a_b"], "a_b-3");
        assert_eq!(names["a_b-2"], "a_b-2-2");
        assert_eq!(names["plain"], "plain");
        let again = offered_names(["plain", "a_b-2", "a b", "a.b", "a_b"], &none());
        assert_eq!(names, again, "the order of the list changes nothing");
        let offered: BTreeSet<_> = names.values().collect();
        assert_eq!(offered.len(), names.len(), "no two alike");
    }

    fn none() -> BTreeMap<String, String> {
        BTreeMap::new()
    }

    #[test]
    fn a_tool_already_on_keeps_its_name() {
        let kept = BTreeMap::from([("a_b".to_owned(), "a_b".to_owned())]);
        // `a b` sorts first and would take `a_b`, but `a_b` is on under that name.
        let names = offered_names(["a_b", "a b"], &kept);
        assert_eq!(names["a_b"], "a_b");
        assert_eq!(names["a b"], "a_b-2");
        // A kept name for a tool the server no longer lists is not reserved.
        let gone = BTreeMap::from([("old".to_owned(), "a_b".to_owned())]);
        assert_eq!(offered_names(["a b"], &gone)["a b"], "a_b");
    }

    #[test]
    fn a_numbered_long_name_still_fits() {
        let a = format!("{}!", "z".repeat(40));
        let b = format!("{}?", "z".repeat(40));
        // Different hashes: no clash.
        let names = offered_names([a.as_str(), b.as_str()], &none());
        assert_ne!(names[&a], names[&b]);
        let dot = format!("{}.", "q".repeat(37));
        let bang = format!("{}!", "q".repeat(37));
        let names = offered_names([dot.as_str(), bang.as_str()], &none());
        for name in names.values() {
            assert!(name.len() <= MAX_TOOL_NAME, "{name}");
        }
        assert!(names.values().any(|n| n.ends_with("-2")));
    }

    #[test]
    fn dotted_and_wire_names_swap_as_the_core_does() {
        let id = LinkId::parse("acme-search").unwrap();
        let dotted = dotted_tool_name(&id, "get_page");
        let wire = wire_tool_name(&id, "get_page");
        assert_eq!(dotted, "acme-search.get_page");
        assert_eq!(crate::tools::wire_name(&dotted), wire);
        assert_eq!(crate::tools::dotted_name(&wire), dotted);
    }
}
