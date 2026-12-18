//! The `account` kind's own rules (design: Connected accounts › 5.1-5.3): the scopes a request
//! declares, their size and words from the catalogue, and where an account item stands against a
//! plugin's lists once scopes count.
//!
//! Scopes are all or nothing (decided, design § 10 Q3): a grant covers exactly the scopes the
//! plugin declared, the card lists them all with Allow and Deny only, and a request for scopes a
//! grant lacks asks again. Words and sizes come from the catalogue, never from the plugin.

use super::item::{Item, Kind};
use super::list::{Decision, Permissions};
use super::size::Size;
use crate::accounts::catalogue::{Provider, provider};
use crate::permission_items::Act;
use crate::permission_tools::Standing;

/// Most scopes one request declares.
pub const MAX_SCOPES: usize = 32;

/// Longest scope, as written.
pub const MAX_SCOPE: usize = 256;

/// An account a plugin is granted, with the scopes granted with it (design § 5.2): the item
/// `account:<provider>/<key>` of its Granted list and what the plugin declared when it was
/// granted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountGrant {
    /// `account:<provider>/<key>`.
    pub item: Item,
    /// The scopes granted, as the catalogue names them (short names; a scope it does not list
    /// as written).
    pub scopes: Vec<String>,
}

/// The catalogue's entry for the provider of the account item `item`.
///
/// # Errors
/// A sentence naming the item when it is no `account` item, names `*`, or a provider the
/// catalogue does not have.
pub fn provider_of(item: &Item) -> Result<&'static Provider, String> {
    let Some((id, _)) = item.account_parts() else {
        return Err(format!("{item} is not an account"));
    };
    provider(id).ok_or_else(|| {
        let known: Vec<&str> = crate::accounts::providers().iter().map(|p| p.id).collect();
        format!(
            "{item}: Papote has no provider {id:?}; the providers are {}",
            known.join(", ")
        )
    })
}

/// `scopes` as a grant records them: each one checked, a catalogue scope written by its short
/// name (`gmail.readonly` for its full value), one written in full kept as it is, each once.
///
/// # Errors
/// A sentence naming the scope: empty, too long, with a space or control character, listed
/// twice, or more than [`MAX_SCOPES`] of them.
pub fn check_scopes(provider: &Provider, scopes: &[String]) -> Result<Vec<String>, String> {
    if scopes.len() > MAX_SCOPES {
        return Err(format!("at most {MAX_SCOPES} scopes, not {}", scopes.len()));
    }
    let mut out: Vec<String> = Vec::new();
    for scope in scopes {
        if scope.is_empty() || scope.len() > MAX_SCOPE {
            return Err(format!(
                "a scope is 1 to {MAX_SCOPE} characters, not {scope:?}"
            ));
        }
        if scope.chars().any(|c| c.is_whitespace() || c.is_control()) {
            return Err(format!(
                "the scope {scope:?} has a space or control character: one scope per entry"
            ));
        }
        let name = provider.scope(scope).map_or(scope.as_str(), |s| s.short);
        if out.iter().any(|s| s == name) {
            return Err(format!("the scope {name} is listed twice"));
        }
        out.push(name.to_owned());
    }
    Ok(out)
}

/// The largest size among `scopes` of the provider `id` (a scope the catalogue does not list,
/// or a provider it does not have, is large); `None` when there are no scopes.
pub fn scopes_size(id: &str, scopes: &[String]) -> Option<Size> {
    let entry = provider(id);
    scopes
        .iter()
        .map(|s| entry.map_or(Size::Large, |p| p.scope_size(s)))
        .max()
}

/// What each scope lets the plugin do, in the catalogue's words (`read your email`); a scope
/// it does not list is shown raw.
pub fn scope_words(provider: &Provider, scopes: &[String]) -> Vec<String> {
    scopes
        .iter()
        .map(|s| match provider.scope(s) {
            Some(info) => info.words.to_owned(),
            None => format!("use `{s}`, a permission Papote cannot put in words"),
        })
        .collect()
}

/// The sentence of an account item granted with `scopes`: "Uses your Google account
/// `me@gmail.com` to: read your email; send email as you". With no scopes, [`Item::words`].
pub fn words_with_scopes(item: &Item, scopes: &[String]) -> String {
    let base = item.words();
    let Some(entry) = item.account_parts().and_then(|(p, _)| provider(p)) else {
        return base;
    };
    if scopes.is_empty() {
        return base;
    }
    format!("{base} to: {}", scope_words(entry, scopes).join("; "))
}

/// Whether `granted` (the scopes a grant records) covers every scope of `asked`. Both are as
/// [`check_scopes`] writes them.
pub fn scopes_cover(granted: &[String], asked: &[String]) -> bool {
    asked.iter().all(|a| granted.iter().any(|g| g == a))
}

/// Where a request for `item` with `scopes` stands against a plugin's lists, scopes counted:
/// - one account (`account:<provider>/<key>`): Blocked as an access is judged (the most precise
///   item wins, a tie goes to Blocked); Granted when Granted holds the item and its recorded
///   scopes cover `scopes`; else Open, so asking for more scopes asks again.
/// - the request form (`account:<provider>`): Blocked when Blocked covers every account of the
///   provider (`account:<provider>/*`); Granted when some account of it is granted with the
///   scopes; else Open.
///
/// `scopes_of` answers the scopes recorded for a granted item.
pub fn standing_with_scopes(
    item: &Item,
    scopes: &[String],
    lists: &Permissions,
    scopes_of: impl Fn(&Item) -> Vec<String>,
) -> Standing {
    let granted_with = |g: &Item| scopes_cover(&scopes_of(g), scopes);
    match item.account_parts() {
        Some((provider, None)) => {
            let every = Item::with_kind(
                Kind::Account,
                &format!("{provider}/*"),
                crate::plugin::permissions::HostOs::current(),
            );
            if every.is_ok_and(|all| lists.blocked.iter().any(|b| b.covers(&all))) {
                return Standing::Blocked;
            }
            let of_provider = |g: &&Item| {
                g.account_parts()
                    .is_some_and(|(p, k)| p == provider && k.is_some())
            };
            if lists.granted.iter().filter(of_provider).any(&granted_with) {
                Standing::Granted
            } else {
                Standing::Open
            }
        }
        Some((_, Some(_))) => match Act::new(item.clone()).map(|act| lists.decide(&act)) {
            Ok(Decision::Blocked) => Standing::Blocked,
            Ok(_) if lists.granted.contains(item) && granted_with(item) => Standing::Granted,
            Ok(_) => Standing::Open,
            // A glob: judged as any glob is, scopes aside.
            Err(_) => crate::permission_tools::standing(item, &lists.granted, &lists.blocked),
        },
        None => crate::permission_tools::standing(item, &lists.granted, &lists.blocked),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;

    fn item(text: &str) -> Item {
        Item::parse(text).unwrap_or_else(|e| panic!("{text}: {e}"))
    }

    fn owned(scopes: &[&str]) -> Vec<String> {
        scopes.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn an_account_item_reads_as_one_account_a_request_or_a_glob() {
        let one = item("account:Google/Me@Gmail.com");
        assert_eq!(one.to_string(), "account:google/me@gmail.com");
        assert_eq!(one.account_parts(), Some(("google", Some("me@gmail.com"))));
        assert!(!one.is_glob() && !one.is_account_request());
        assert!(Act::new(one.clone()).is_ok());
        let request = item("account:google");
        assert!(request.is_account_request());
        assert!(
            Act::new(request).is_err(),
            "an act names one account, never the request"
        );
        let every = item("account:google/*");
        assert!(every.is_glob() && every.covers(&one));
        assert!(item("account:*").covers(&one));
        assert!(!item("account:microsoft/*").covers(&one));
        for bad in [
            "account:",
            "account:goo gle",
            "account:goo*le",
            "account:google/a/b",
            "account:google/",
            "account:google/o'neil@x.com",
        ] {
            assert!(Item::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn scopes_are_named_as_the_catalogue_does_and_each_once() {
        let google = provider("google").unwrap();
        let full = "https://www.googleapis.com/auth/gmail.send".to_owned();
        let got = check_scopes(google, &[full, "gmail.readonly".into()]).unwrap();
        assert_eq!(got, ["gmail.send", "gmail.readonly"]);
        let raw = check_scopes(google, &["https://x.example/s".into()]).unwrap();
        assert_eq!(
            raw,
            ["https://x.example/s"],
            "a scope it does not list stays"
        );
        assert!(check_scopes(google, &owned(&["gmail.send", "gmail.send"])).is_err());
        assert!(check_scopes(google, &owned(&["a b"])).is_err());
        assert!(check_scopes(google, &owned(&[""])).is_err());
        let many: Vec<String> = (0..=MAX_SCOPES).map(|i| format!("s{i}")).collect();
        assert!(check_scopes(google, &many).is_err());
    }

    #[test]
    fn the_size_is_the_largest_scopes_unless_a_row_says_otherwise() {
        use super::super::RiskSizes;
        let sizes = RiskSizes::shipped();
        let me = item("account:google/me@gmail.com");
        assert_eq!(sizes.size_of_account(&me, &[]), Size::Medium);
        assert_eq!(sizes.size_of_account(&me, &owned(&["email"])), Size::Small);
        let calendar = owned(&["email", "calendar.readonly"]);
        assert_eq!(sizes.size_of_account(&me, &calendar), Size::Medium);
        let mail = owned(&["calendar.readonly", "gmail.readonly"]);
        assert_eq!(sizes.size_of_account(&me, &mail), Size::Large);
        let unknown = owned(&["https://x.example/s"]);
        assert_eq!(sizes.size_of_account(&me, &unknown), Size::Large);
        let elsewhere = item("account:nowhere/me");
        assert_eq!(
            sizes.size_of_account(&elsewhere, &owned(&["email"])),
            Size::Large
        );
        let mut mine = RiskSizes::shipped();
        mine.set(item("account:google/*"), Size::Small);
        assert_eq!(
            mine.size_of_account(&me, &mail),
            Size::Small,
            "the person's row"
        );
        assert_eq!(
            sizes.size_of(&me),
            Size::Medium,
            "size_of keeps its signature"
        );
    }

    #[test]
    fn the_words_come_from_the_catalogue() {
        let me = item("account:google/me@gmail.com");
        assert_eq!(me.words(), "Uses your Google account `me@gmail.com`");
        assert_eq!(
            words_with_scopes(&me, &owned(&["gmail.readonly", "gmail.send"])),
            "Uses your Google account `me@gmail.com` to: read your email; send email as you"
        );
        let odd = words_with_scopes(&me, &owned(&["https://x.example/s"]));
        assert!(odd.contains("`https://x.example/s`"), "{odd}");
        assert_eq!(
            item("account:google").words(),
            "Uses one of your Google accounts"
        );
        assert_eq!(
            item("account:google/*").words(),
            "Uses any of your Google accounts"
        );
        assert_eq!(
            item("account:*").words(),
            "Uses any of your connected accounts"
        );
    }

    #[test]
    fn a_grant_stands_for_the_scopes_it_records_and_no_more() {
        let me = item("account:google/me@gmail.com");
        let lists = Permissions {
            granted: vec![me.clone()],
            blocked: vec![item("account:google/work@x.com")],
        };
        let recorded = |_: &Item| owned(&["gmail.readonly"]);
        let at = |i: &Item, s: &[&str]| standing_with_scopes(i, &owned(s), &lists, recorded);
        assert_eq!(at(&me, &["gmail.readonly"]), Standing::Granted);
        assert_eq!(at(&me, &[]), Standing::Granted);
        assert_eq!(at(&me, &["gmail.readonly", "gmail.send"]), Standing::Open);
        let work = item("account:google/work@x.com");
        assert_eq!(at(&work, &["email"]), Standing::Blocked);
        let request = item("account:google");
        assert_eq!(at(&request, &["gmail.readonly"]), Standing::Granted);
        assert_eq!(at(&request, &["gmail.send"]), Standing::Open);
        assert_eq!(at(&item("account:microsoft"), &[]), Standing::Open);
        let all_blocked = Permissions {
            granted: Vec::new(),
            blocked: vec![item("account:google/*")],
        };
        let none = |_: &Item| Vec::new();
        assert_eq!(
            standing_with_scopes(&request, &[], &all_blocked, none),
            Standing::Blocked
        );
    }
}
