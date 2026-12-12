//! The bridge between today's `permissions` block and permission items (wiki: Permissions and
//! approval levels › 9. Migration).
//!
//! A plugin's grant is a list of items, [`items_of`] reads the old block as items, and
//! [`permissions_of`] writes the items as the old block, which is still the shape the runner's
//! start configuration, the RPCs and the cards read. The block cannot say everything an item
//! can: a glob other than a folder's `/**` or a `*.` wildcard host has no place in it, so it is
//! left out (and so not enforced by what reads the block: it fails closed).

use super::item::{Item, Kind};
use crate::plugin::host::HostCapability;
use crate::plugin::permissions::{Permissions, SecretDecl, ToolHome, check_network, parse_program};
use crate::plugin::refused::ALLOWED_SECRET;
use std::collections::BTreeMap;

/// A baseline's `homes`: folders each program may be given, by program name.
type Homes = BTreeMap<String, Vec<ToolHome>>;

/// The items a grant of `permissions` holds, in a stable order: files, programs, network,
/// embed, secrets (`secret:<plugin>/<id>`), then host capabilities. An entry that does not read
/// as an item on this OS or the other is left out; each item appears once.
pub fn items_of(plugin: &str, permissions: &Permissions) -> Vec<Item> {
    let mut texts: Vec<String> = Vec::new();
    let files = [
        ("files.read", &permissions.files.read),
        ("files.write", &permissions.files.write),
        ("files.cache", &permissions.files.cache),
    ];
    for (kind, roots) in files {
        texts.extend(roots.iter().map(|r| format!("{kind}:{r}")));
    }
    for entry in permissions
        .programs
        .always
        .iter()
        .chain(&permissions.programs.detect)
    {
        if let Ok(program) = parse_program(entry) {
            texts.push(format!("program:{}", program.name));
        }
    }
    texts.extend(permissions.network.iter().map(|n| format!("network:{n}")));
    texts.extend(permissions.embed.iter().map(|e| format!("embed:{e}")));
    texts.extend(
        permissions
            .secrets
            .iter()
            .map(|s| format!("secret:{plugin}/{}", s.id)),
    );
    texts.extend(
        permissions
            .host
            .iter()
            .map(|c| format!("capability:{}", c.as_str())),
    );
    let mut out: Vec<Item> = Vec::new();
    for text in texts {
        let item = Item::parse_either_os(&text);
        if let Ok(item) = item
            && !out.contains(&item)
        {
            out.push(item);
        }
    }
    out
}

/// The old block that says what `items` grant. `baseline` is the block the plugin was added
/// with: it gives a program's version constraint, whether it was `detect`, the declared secrets'
/// labels and the programs' `homes`. What `baseline` does not know is added in the plain form
/// (a secret declared with the description [`ALLOWED_SECRET`]).
///
/// A glob the block cannot say is left out: a folder's `/**` is the folder; a network entry is
/// `http`, `https` or `tcp` and one host, or `http(s)://*.<domain>[:port]`.
pub fn permissions_of(plugin: &str, items: &[Item], baseline: &Permissions) -> Permissions {
    let mut out = Permissions::default();
    for item in items {
        add_item(&mut out, item, plugin, baseline);
    }
    out.programs.homes = baseline
        .programs
        .homes
        .as_ref()
        .and_then(|homes| granted_homes(&out, homes));
    out
}

/// Writes one item into the old block, when the block can say it.
fn add_item(out: &mut Permissions, item: &Item, plugin: &str, baseline: &Permissions) {
    let target = item.target();
    match item.kind() {
        Kind::FilesRead | Kind::FilesWrite | Kind::FilesCache => add_folder(out, item),
        Kind::Network => {
            let tcp_or_web = ["http://", "https://", "tcp://"]
                .iter()
                .any(|p| target.starts_with(p));
            // The one glob the block says: a `*.` wildcard host, which the runner enforces.
            if tcp_or_web && (!item.is_glob() || check_network(target).is_ok()) {
                push_new(&mut out.network, target);
            }
        }
        Kind::Embed if target != "*" => push_new(&mut out.embed, target),
        Kind::Program if !item.is_glob() => program(out, baseline, target),
        Kind::Secret => {
            if let Some(id) = item.secret_id(plugin) {
                add_secret(out, id, baseline);
            }
        }
        Kind::Capability => add_capability(out, target),
        _ => {}
    }
}

/// A folder item: its folder in the list of its kind; a glob other than `/**` is left out.
fn add_folder(out: &mut Permissions, item: &Item) {
    let target = item.target();
    let folder = target.strip_suffix("/**").unwrap_or(target);
    if folder.contains('*') {
        return;
    }
    let list = match item.kind() {
        Kind::FilesRead => &mut out.files.read,
        Kind::FilesWrite => &mut out.files.write,
        _ => &mut out.files.cache,
    };
    push_new(list, folder);
}

/// The secret `id` of a `secret:<plugin>/<id>` item: the declaration the baseline has, else the
/// plain form.
fn add_secret(out: &mut Permissions, id: &str, baseline: &Permissions) {
    if out.secrets.iter().any(|s| s.id == id) {
        return;
    }
    out.secrets.push(
        baseline
            .secrets
            .iter()
            .find(|s| s.id == id)
            .cloned()
            .unwrap_or_else(|| SecretDecl {
                id: id.to_owned(),
                label: id.to_owned(),
                description: ALLOWED_SECRET.to_owned(),
            }),
    );
}

/// A host capability item, once.
fn add_capability(out: &mut Permissions, target: &str) {
    let found = HostCapability::ALL
        .into_iter()
        .find(|c| c.as_str() == target);
    if let Some(c) = found
        && !out.host.contains(&c)
    {
        out.host.push(c);
    }
}

/// The baseline's `homes` of the programs `out` grants, none when no home is kept.
fn granted_homes(out: &Permissions, homes: &Homes) -> Option<Homes> {
    let granted: Vec<String> = out
        .programs
        .always
        .iter()
        .chain(&out.programs.detect)
        .filter_map(|p| parse_program(p).ok().map(|p| p.name))
        .collect();
    let kept: std::collections::BTreeMap<_, _> = homes
        .iter()
        .filter(|(name, _)| granted.contains(name))
        .map(|(n, h)| (n.clone(), h.clone()))
        .collect();
    (!kept.is_empty()).then_some(kept)
}

/// Puts the program `name` in `out`: as the baseline wrote it (`git>=2.40`, in `always` or in
/// `detect`), else bare in `always`.
fn program(out: &mut Permissions, baseline: &Permissions, name: &str) {
    let written = |list: &[String]| {
        list.iter()
            .find(|p| parse_program(p).is_ok_and(|p| p.name == name))
            .cloned()
    };
    if let Some(entry) = written(&baseline.programs.always) {
        push_new(&mut out.programs.always, &entry);
    } else if let Some(entry) = written(&baseline.programs.detect) {
        push_new(&mut out.programs.detect, &entry);
    } else {
        push_new(&mut out.programs.always, name);
    }
}

fn push_new(list: &mut Vec<String>, entry: &str) {
    if !list.iter().any(|e| e == entry) {
        list.push(entry.to_owned());
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::plugin::permissions::{ProgramPermissions, ToolHome};
    use std::collections::BTreeMap;

    fn rich() -> Permissions {
        let mut p = Permissions::default();
        p.files.read = vec!["${workspace}".into(), "${home}/.cargo".into()];
        p.files.write = vec!["${workspace}/out".into()];
        p.files.cache = vec!["${cache}/x".into()];
        p.programs = ProgramPermissions {
            always: vec!["git>=2.40".into()],
            detect: vec!["cargo".into()],
            homes: Some(BTreeMap::from([(
                "cargo".into(),
                vec![ToolHome::CargoHome],
            )])),
        };
        p.network = vec!["https://crates.io".into(), "tcp://db.local:5432".into()];
        p.embed = vec!["http://localhost:*".into()];
        p.secrets = vec![SecretDecl {
            id: "token".into(),
            label: "Token".into(),
            description: "Why.".into(),
        }];
        p.host = vec![HostCapability::Terminal, HostCapability::ClipboardWrite];
        p
    }

    fn texts(items: &[Item]) -> Vec<String> {
        items.iter().map(Item::to_string).collect()
    }

    #[test]
    fn a_block_reads_as_items_in_a_stable_order() {
        assert_eq!(
            texts(&items_of("tools", &rich())),
            [
                "files.read:${workspace}",
                "files.read:${home}/.cargo",
                "files.write:${workspace}/out",
                "files.cache:${cache}/x",
                "program:git",
                "program:cargo",
                "network:https://crates.io",
                "network:tcp://db.local:5432",
                "embed:http://localhost:*",
                "secret:tools/token",
                "capability:terminal",
                "capability:clipboard.write",
            ]
        );
    }

    #[test]
    fn the_items_write_back_the_block_they_came_from() {
        let p = rich();
        assert_eq!(permissions_of("tools", &items_of("tools", &p), &p), p);
    }

    #[test]
    fn items_the_block_cannot_say_are_left_out_and_new_ones_get_plain_entries() {
        let p = rich();
        let mut items = items_of("tools", &p);
        for text in [
            "network:https://*",
            "network:https://a*.github.com",
            "network:https://*.com",
            "network:tcp://*.github.com:22",
            "network:*",
            "program:py*",
            "files.write:${workspace}/*/x",
            "secret:other/token",
            "program:docker",
            "files.read:${data}/**",
        ] {
            items.push(Item::parse(text).unwrap());
        }
        let out = permissions_of("tools", &items, &p);
        assert_eq!(out.network, p.network, "no glob host but a `*.` one");
        assert_eq!(out.programs.always, ["git>=2.40", "docker"]);
        assert_eq!(out.programs.detect, ["cargo"]);
        assert_eq!(out.files.write, ["${workspace}/out"]);
        assert_eq!(
            out.files.read,
            ["${workspace}", "${home}/.cargo", "${data}"]
        );
        assert_eq!(
            out.secrets.len(),
            1,
            "another plugin's secret is not this one's"
        );
    }

    #[test]
    fn a_wildcard_host_is_written_in_the_block_and_read_back() {
        let p = Permissions::default();
        let items = [
            Item::parse("network:https://*.GitHubUserContent.com:443").unwrap(),
            Item::parse("network:http://*.example.org:8080").unwrap(),
        ];
        let out = permissions_of("tools", &items, &p);
        assert_eq!(
            out.network,
            [
                "https://*.githubusercontent.com",
                "http://*.example.org:8080"
            ]
        );
        assert_eq!(items_of("tools", &out), items);
    }

    #[test]
    fn a_secret_not_declared_gets_the_allowed_description_and_homes_follow_programs() {
        let p = rich();
        let mut items = items_of("tools", &p);
        items.push(Item::parse("secret:tools/extra").unwrap());
        let out = permissions_of("tools", &items, &p);
        let extra = out.secrets.iter().find(|s| s.id == "extra").unwrap();
        assert_eq!(extra.description, ALLOWED_SECRET);
        let without_cargo: Vec<Item> = items
            .into_iter()
            .filter(|i| i.to_string() != "program:cargo")
            .collect();
        let out = permissions_of("tools", &without_cargo, &p);
        assert!(
            out.programs.homes.is_none(),
            "homes of a program no longer granted go"
        );
    }
}
