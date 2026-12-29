//! What a runner's refusal report becomes: the card's target, whether it offers **Allow once**,
//! and what **Always allow** writes into the grant.

use super::*;
use crate::ids::WorkspaceSlug;
use crate::plugin::activity::ActivityInterface;
use crate::plugin::names::PluginId;
use serde_json::json;

fn report(interface: ActivityInterface, target: &str) -> Activity {
    let mut a = Activity::one(
        WorkspaceSlug::parse("main").unwrap(),
        PluginId::parse("git").unwrap(),
        interface,
        target.into(),
        ActivityOutcome::Refused,
        0,
        Some("not granted".into()),
    );
    a.not_granted = true;
    a
}

#[test]
fn each_resource_reads_as_the_grant_that_would_cure_it() {
    let http = Refusal::of(&report(
        ActivityInterface::Http,
        "https://API.example.org:443/v1",
    ))
    .unwrap();
    assert_eq!(
        (http.resource, http.target.as_str()),
        (RefusedResource::Network, "https://api.example.org")
    );
    let port = Refusal::of(&report(ActivityInterface::Http, "http://h.org:8080/")).unwrap();
    assert_eq!(port.target, "http://h.org:8080");
    let socket = Refusal::of(&report(ActivityInterface::Sockets, "10.0.0.5:5432")).unwrap();
    assert_eq!(socket.target, "tcp://10.0.0.5:5432");
    let program = Refusal::of(&report(ActivityInterface::Process, "docker")).unwrap();
    assert_eq!(
        (program.resource, program.target.as_str()),
        (RefusedResource::Program, "docker")
    );
    let bare = Refusal::of(&report(ActivityInterface::Secrets, "token")).unwrap();
    let reference = Refusal::of(&report(ActivityInterface::Secrets, "secret:git/token")).unwrap();
    assert_eq!(bare.target, "secret:git/token");
    assert_eq!(bare, reference);
    assert_eq!(bare.addition(), Ok(Addition::Secret("token".into())));
    let mut file = report(ActivityInterface::Filesystem, "C:\\proj\\out\\a.txt");
    // Without its access, it raises no card: Always allow would add a read root it has.
    assert_eq!(Refusal::of(&file), None);
    file.access = Some(FileAccess::Write);
    let file = Refusal::of(&file).unwrap();
    assert_eq!(file.resource, RefusedResource::File);
    assert_eq!(
        file.addition(),
        Ok(Addition::Files {
            folder: "C:/proj/out".into(),
            access: FileAccess::Write
        })
    );
}

/// A host in capitals, and a request with a query or a fragment but no path, still read as the
/// grant that would cure them: none of them is dropped without a card.
#[test]
fn an_uppercase_host_or_a_query_still_reads_as_its_grant() {
    let target = |interface, t: &str| Refusal::of(&report(interface, t)).map(|r| r.target);
    let socket = target(ActivityInterface::Sockets, "GitHub.com:22");
    assert_eq!(socket.as_deref(), Some("tcp://github.com:22"));
    for (request, grant) in [
        ("https://h.org?x=1", "https://h.org"),
        ("https://H.org:443?x", "https://h.org"),
        ("https://h.org#top", "https://h.org"),
        ("http://h.org:8080?q", "http://h.org:8080"),
    ] {
        let read = target(ActivityInterface::Http, request);
        assert_eq!(read.as_deref(), Some(grant), "{request}");
    }
}

#[test]
fn only_a_refusal_a_grant_would_cure_raises_a_card() {
    // Not marked: an internal address, a bad cwd, a folded summary.
    let mut internal = report(ActivityInterface::Http, "https://h.org:443/");
    internal.not_granted = false;
    assert!(Refusal::of(&internal).is_none());
    // Allowed or failed uses.
    let mut allowed = report(ActivityInterface::Http, "https://h.org:443/");
    allowed.outcome = ActivityOutcome::Allowed;
    assert!(Refusal::of(&allowed).is_none());
    // Another plugin's secret, a malformed one, the proxy's reports.
    assert!(Refusal::of(&report(ActivityInterface::Secrets, "secret:other/token")).is_none());
    assert!(Refusal::of(&report(ActivityInterface::Secrets, "secret:bad")).is_none());
    assert!(Refusal::of(&report(ActivityInterface::Proxy, "h.org:443")).is_none());
    // A program name a grant cannot hold; a file with no folder; an IPv6 socket.
    assert!(Refusal::of(&report(ActivityInterface::Process, "../bin/sh")).is_none());
    assert!(Refusal::of(&report(ActivityInterface::Filesystem, "C:\\a.txt")).is_none());
    assert!(Refusal::of(&report(ActivityInterface::Sockets, "[::1]:22")).is_none());
}

#[test]
fn a_file_card_offers_no_allow_once() {
    let mut file = report(ActivityInterface::Filesystem, "/w/a.txt");
    file.access = Some(FileAccess::Write);
    let data = PermissionRefusedData::new(Refusal::of(&file).unwrap(), Some("git.commit".into()));
    assert!(!data.allow_once);
    for (interface, target) in [
        (ActivityInterface::Http, "https://h.org:443/"),
        (ActivityInterface::Process, "git"),
        (ActivityInterface::Secrets, "token"),
    ] {
        let data =
            PermissionRefusedData::new(Refusal::of(&report(interface, target)).unwrap(), None);
        assert!(data.allow_once, "{target}");
    }
    // As the shell reads it: the refusal's fields at the top of `data`.
    assert_eq!(
        serde_json::to_value(data_of_file()).unwrap(),
        json!({
            "plugin": "git", "resource": "file", "target": "/w/a.txt", "access": "write",
            "tool": "git.commit", "allowOnce": false
        })
    );
}

#[test]
fn a_program_card_carries_its_large_class() {
    let card = |interface, target| {
        PermissionRefusedData::new(Refusal::of(&report(interface, target)).unwrap(), None)
    };
    let bash = card(ActivityInterface::Process, "bash");
    assert_eq!(bash.large, Some(LargePermission::AnyCode));
    assert_eq!(serde_json::to_value(&bash).unwrap()["large"], "any-code");
    assert_eq!(card(ActivityInterface::Process, "ffmpeg").large, None);
    assert_eq!(
        card(ActivityInterface::Process, "rg").large,
        Some(LargePermission::AnyCode)
    );
    assert_eq!(
        card(ActivityInterface::Process, "git").large,
        Some(LargePermission::AnyCode)
    );
    assert_eq!(
        card(ActivityInterface::Http, "https://h.org:443/").large,
        None
    );
    // Absent, not null, when there is no class.
    assert!(
        serde_json::to_value(data_of_file())
            .unwrap()
            .get("large")
            .is_none()
    );
}

fn data_of_file() -> PermissionRefusedData {
    let mut file = report(ActivityInterface::Filesystem, "/w/a.txt");
    file.access = Some(FileAccess::Write);
    PermissionRefusedData::new(Refusal::of(&file).unwrap(), Some("git.commit".into()))
}

#[test]
fn texts_are_the_wiki_s() {
    let r = Refusal::of(&report(ActivityInterface::Http, "https://h.org:443/x")).unwrap();
    assert_eq!(r.fallback(), "git was refused network https://h.org.");
    assert_eq!(
        r.tool_result(),
        "refused by the sandbox: network https://h.org. The person has been asked; retry only \
         if you are told it is allowed."
    );
    let net = RefusedResource::Network;
    assert_eq!(
        note(RefusedChoice::AllowedOnce, net, "https://h.org"),
        "Allowed once for this turn: https://h.org. You may retry."
    );
    assert_eq!(
        note(RefusedChoice::AllowedAlways, net, "https://h.org"),
        "Allowed always: https://h.org."
    );
    for other in [RefusedResource::Program, RefusedResource::Secret] {
        assert_eq!(
            note(RefusedChoice::AllowedAlways, other, "x"),
            "Allowed always: x."
        );
    }
    assert_eq!(
        note(
            RefusedChoice::AllowedAlways,
            RefusedResource::File,
            "/w/out"
        ),
        "Allowed always: /w/out. It applies once the person reloads the plugin."
    );
    assert_eq!(note(RefusedChoice::Refused, net, "x"), "Kept refused.");
    assert_eq!(
        reloaded_note(&GrantOwner::parse("git").unwrap(), "/w/out"),
        "The person reloaded git: /w/out is now allowed. You may retry."
    );
}

#[test]
fn always_allow_adds_each_kind_once_and_checks_the_result() {
    let mut p = Permissions::default();
    let additions = [
        Addition::Network("https://h.org".into()),
        Addition::Program("docker".into()),
        Addition::Secret("token".into()),
        Addition::Files {
            folder: "/w/out".into(),
            access: FileAccess::Write,
        },
        Addition::Files {
            folder: "/w".into(),
            access: FileAccess::Read,
        },
    ];
    for (i, a) in additions.iter().enumerate() {
        assert_eq!(a.add_to(&mut p), Ok(true), "addition #{i}");
        assert_eq!(a.add_to(&mut p), Ok(false), "addition #{i} twice");
    }
    assert_eq!(p.network, vec!["https://h.org".to_owned()]);
    assert_eq!(p.programs.always, vec!["docker".to_owned()]);
    assert_eq!(p.secrets[0].id, "token");
    assert_eq!(p.secrets[0].description, ALLOWED_SECRET);
    assert_eq!(p.files.write, vec!["/w/out".to_owned()]);
    assert_eq!(p.files.read, vec!["/w".to_owned()]);
    // A program granted with a version is granted already.
    let mut versioned = Permissions::default();
    versioned.programs.detect.push("git>=2.40".into());
    assert_eq!(
        Addition::Program("git".into()).add_to(&mut versioned),
        Ok(false)
    );
    // What the manifest reader would refuse is refused, and nothing changes.
    let before = p.clone();
    assert!(
        Addition::Network("ftp://h.org".into())
            .add_to(&mut p)
            .is_err()
    );
    assert_eq!(p, before);
}

#[test]
fn the_cores_own_activities_raise_no_card_here() {
    let mut a = report(ActivityInterface::Process, "bash");
    a.plugin = GrantOwner::core();
    assert!(
        Refusal::of(&a).is_none(),
        "the engine raises the core's cards"
    );
}

#[test]
fn the_cores_always_allow_covers_every_port_of_a_loopback_host_only() {
    let refusal = |plugin: GrantOwner, target: &str| Refusal {
        plugin,
        resource: RefusedResource::Network,
        target: target.into(),
        access: None,
    };
    let core = GrantOwner::core();
    for (target, wide) in [
        ("https://127.0.0.1:61997", "https://127.0.0.1:*"),
        ("http://localhost:3000", "http://localhost:*"),
        ("tcp://localhost:5432", "tcp://localhost:*"),
        ("https://127.0.0.1", "https://127.0.0.1:*"),
    ] {
        assert_eq!(
            refusal(core.clone(), target).addition(),
            Ok(Addition::Network(wide.into())),
            "{target}"
        );
    }
    // Any other host, and any plugin, keeps the exact entry.
    for target in ["https://example.org:8443", "https://10.0.0.5:9"] {
        assert_eq!(
            refusal(core.clone(), target).addition(),
            Ok(Addition::Network(target.into()))
        );
    }
    let plugin = PluginId::parse("git").unwrap();
    assert_eq!(
        refusal(plugin.into(), "https://127.0.0.1:9").addition(),
        Ok(Addition::Network("https://127.0.0.1:9".into()))
    );
}

#[test]
fn the_outcome_reads_back_and_tells_a_pending_reload() {
    let outcome = PermissionRefusedOutcome {
        choice: RefusedChoice::AllowedAlways,
        reload: Some(ReloadState::Pending),
    };
    let value = serde_json::to_value(&outcome).unwrap();
    assert_eq!(
        value,
        json!({ "choice": "allowed-always", "reload": "pending" })
    );
    let plain = json!({ "choice": "allowed-once" });
    let read: PermissionRefusedOutcome = serde_json::from_value(plain).unwrap();
    assert_eq!(read.reload, None);
}
