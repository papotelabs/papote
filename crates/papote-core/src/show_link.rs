//! `show:` links (wiki: Show links, The link): `show:<route>[#<anchor>]`, which the shell turns
//! into a button that opens an in-app route and rings the element marked `data-anchor="<anchor>"`
//! (or `id`). The core owns the scheme: no plugin answers it. It checks a link here, where a
//! notification's button carries one ([`crate::notify::is_papote_link`]) and where
//! `papote.find_place` builds them; it never checks that the anchor exists, which only the shell
//! can see.

use crate::notify::LINK_MAX;
use crate::plugin::link_route::percent_decode;

/// The scheme with its colon.
pub const SHOW_PREFIX: &str = "show:";

/// Longest anchor, in characters.
pub const ANCHOR_MAX: usize = 80;

/// A `show:` link split in its parts, both borrowed from the link.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShowLink<'a> {
    /// The in-app route to open (`/settings/agents?ws=dev`), query included.
    pub route: &'a str,
    /// The element to ring; `None` when the link only navigates.
    pub anchor: Option<&'a str>,
}

/// Why a link is not a well-formed `show:` link. The text may reach the model.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ShowLinkError {
    /// It does not start with `show:`.
    #[error("not a show: link")]
    NotShow,
    /// Over [`LINK_MAX`] characters.
    #[error("the link is over {LINK_MAX} characters")]
    TooLong,
    /// A control character anywhere: browsers strip tab, LF and CR, so `/\t/host` becomes
    /// `//host`.
    #[error("the link holds a control character")]
    Control,
    /// The route does not start with `/` then a character other than `/` or `\`, or holds a
    /// `\` (which the URL parser reads as `/`).
    #[error("the route must be an in-app route: '/' then a character other than '/' or '\\'")]
    NotInApp,
    /// A `.` or `..` segment of the path, written literally or `%2e`-encoded.
    #[error("the route has a '.' or '..' segment")]
    DotSegment,
    /// The query names `c`, the open conversation, which the shell keeps.
    #[error("the route sets `c`, which the shell keeps")]
    SetsConversation,
    /// The anchor is empty, too long, or holds a character outside `[A-Za-z0-9._-]` (a second
    /// `#` included).
    #[error("the anchor must be 1 to {ANCHOR_MAX} characters of A-Z, a-z, 0-9, '.', '_' or '-'")]
    BadAnchor,
}

/// Splits and checks a `show:` link: the whole link within [`LINK_MAX`] characters with no
/// control character; the route an in-app route (a lone `/` is Home); the anchor, after the
/// first `#`, optional and [`is_anchor`].
pub fn parse_show(link: &str) -> Result<ShowLink<'_>, ShowLinkError> {
    if link.chars().count() > LINK_MAX {
        return Err(ShowLinkError::TooLong);
    }
    if link.chars().any(char::is_control) {
        return Err(ShowLinkError::Control);
    }
    let rest = link
        .strip_prefix(SHOW_PREFIX)
        .ok_or(ShowLinkError::NotShow)?;
    let (route, anchor) = match rest.split_once('#') {
        Some((route, anchor)) => (route, Some(anchor)),
        None => (rest, None),
    };
    check_route(route)?;
    if anchor.is_some_and(|a| !is_anchor(a)) {
        return Err(ShowLinkError::BadAnchor);
    }
    Ok(ShowLink { route, anchor })
}

/// An anchor a `show:` link may name: 1 to [`ANCHOR_MAX`] characters of `[A-Za-z0-9._-]`, so the
/// selector the shell builds from it means nothing else.
pub fn is_anchor(anchor: &str) -> bool {
    (1..=ANCHOR_MAX).contains(&anchor.chars().count())
        && anchor
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// The route of a `show:` link: `/`, or `/` then a character other than `/` or `\`; no `\`; no
/// `.` or `..` segment in any spelling; no `c` in the query.
fn check_route(route: &str) -> Result<(), ShowLinkError> {
    let mut chars = route.chars();
    if chars.next() != Some('/') || chars.next() == Some('/') || route.contains('\\') {
        return Err(ShowLinkError::NotInApp);
    }
    let (path, query) = route.split_once('?').unwrap_or((route, ""));
    if path.split('/').any(|segment| {
        let decoded = percent_decode(segment);
        decoded == "." || decoded == ".."
    }) {
        return Err(ShowLinkError::DotSegment);
    }
    let sets_c = query
        .split('&')
        .any(|pair| percent_decode(pair.split('=').next().unwrap_or_default()) == "c");
    if sets_c {
        return Err(ShowLinkError::SetsConversation);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_split_in_route_and_anchor() {
        assert_eq!(
            parse_show("show:/settings/agents?ws=dev#approval-levels"),
            Ok(ShowLink {
                route: "/settings/agents?ws=dev",
                anchor: Some("approval-levels"),
            })
        );
        assert_eq!(
            parse_show("show:/conversations"),
            Ok(ShowLink {
                route: "/conversations",
                anchor: None,
            })
        );
        for ok in [
            "show:/w/dev/runner#runner.add-script",
            "show:/#home-prompt",
            "show:/",
            "show:/?x=1",
            "show:/settings/plugins/plugin/git?ws=dev#setting-max_size",
            "show:/w/dev/files/a%2e.rs",
            "show:/w/dev?rpane=activity#pane-activity",
        ] {
            assert!(parse_show(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn a_malformed_link_is_refused_with_its_reason() {
        use ShowLinkError::*;
        for (bad, why) in [
            ("show:x", NotInApp),
            ("show:#/files", NotInApp),
            ("show:", NotInApp),
            ("show://evil.example", NotInApp),
            ("show:/\\evil.example", NotInApp),
            ("show:/a\\..\\b", NotInApp),
            ("/settings", NotShow),
            ("Show:/settings", NotShow),
            ("show:/w/dev/../settings", DotSegment),
            ("show:/w/dev/%2e%2E/settings", DotSegment),
            ("show:/w/dev/.", DotSegment),
            ("show:/w/dev?c=c_1", SetsConversation),
            ("show:/w/dev?x=1&c=c_1#a", SetsConversation),
            ("show:/w/dev?%63=c_1", SetsConversation),
            ("show:/settings#", BadAnchor),
            ("show:/settings#a#b", BadAnchor),
            ("show:/settings#a b", BadAnchor),
            ("show:/settings#a\"]", BadAnchor),
            ("show:/settings#é", BadAnchor),
            ("show:/a\tb", Control),
            ("show:/a#b\n", Control),
        ] {
            assert_eq!(parse_show(bad), Err(why), "{bad}");
        }
        let anchor = format!("show:/settings#{}", "a".repeat(ANCHOR_MAX));
        assert!(parse_show(&anchor).is_ok());
        let anchor = format!("show:/settings#{}", "a".repeat(ANCHOR_MAX + 1));
        assert_eq!(parse_show(&anchor), Err(ShowLinkError::BadAnchor));
        let long = format!("show:/{}", "a".repeat(LINK_MAX));
        assert_eq!(parse_show(&long), Err(ShowLinkError::TooLong));
        // The query and the anchor are not path segments.
        assert!(parse_show("show:/w/dev?p=..#a.b").is_ok());
    }
}
