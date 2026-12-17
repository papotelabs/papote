//! The syntax checks of `permissions`: paths, programs and their homes, network grants,
//! embeds and secrets.

use super::*;
use serde_json::json;

#[test]
fn homes_are_known_folders_of_declared_programs() {
    let read = |v: serde_json::Value| serde_json::from_value::<ProgramPermissions>(v);
    let programs = read(json!({
        "always": ["cargo>=1.80"],
        "detect": ["rustc"],
        "homes": { "cargo": ["CARGO_HOME", "RUSTUP_HOME"], "rustc": ["RUSTUP_HOME"] },
    }))
    .unwrap();
    let p = Permissions {
        programs,
        ..Default::default()
    };
    assert_eq!(p.validate(), Ok(()));
    assert_eq!(
        p.programs.homes_of("cargo"),
        [ToolHome::CargoHome, ToolHome::RustupHome]
    );
    assert!(p.programs.homes_of("git").is_empty());
    assert_eq!(ToolHome::RustupHome.variable(), "RUSTUP_HOME");
    assert_eq!(ToolHome::CargoHome.default_folder(), ".cargo");
    // Only the folders the core knows: never an arbitrary variable.
    assert!(read(json!({ "always": ["cargo"], "homes": { "cargo": ["HOME"] } })).is_err());
    assert!(read(json!({ "always": ["cargo"], "homes": { "cargo": ["PATH"] } })).is_err());
    for bad in [
        json!({ "always": ["git"], "homes": { "cargo": ["CARGO_HOME"] } }),
        json!({ "always": ["cargo"], "homes": { "cargo": [] } }),
    ] {
        let p = Permissions {
            programs: read(bad.clone()).unwrap(),
            ..Default::default()
        };
        assert!(p.validate().is_err(), "{bad}");
    }
}
#[test]
fn programs() {
    let p = parse_program("node>=22.6").unwrap();
    assert_eq!(p.name, "node");
    assert_eq!(p.constraint.as_deref(), Some(">=22.6"));
    assert_eq!(parse_program("git").unwrap().constraint, None);
    for bad in ["", ">=1", "node>=", "node>=x", "node~1", "no de"] {
        assert!(parse_program(bad).is_err(), "{bad}");
    }
}

#[test]
fn grants() {
    let ok = Permissions {
        files: FilePermissions {
            read: vec!["${workspace}/.docs".into(), "/var/run/x.sock".into()],
            ..Default::default()
        },
        network: vec![
            "https://registry.npmjs.org".into(),
            "tcp://db.local:5432".into(),
        ],
        embed: vec!["http://localhost:*".into()],
        ..Default::default()
    };
    assert_eq!(ok.validate(), Ok(()));
    let bad = |f: fn(&mut Permissions)| {
        let mut p = Permissions::default();
        f(&mut p);
        p.validate().is_err()
    };
    assert!(bad(|p| p.files.read.push("relative/x".into())));
    assert!(bad(|p| p.files.read.push("${nope}/x".into())));
    assert!(bad(|p| p.files.write.push("${workspace}/../x".into())));
    assert!(bad(|p| p.network.push("ftp://x".into())));
    assert!(bad(|p| p.network.push("tcp://db".into())));
    assert!(bad(|p| p.embed.push("localhost".into())));
    // Uppercase is a secret id now (`githubToken`); a leading digit is not.
    assert!(bad(|p| p.secrets.push(SecretDecl {
        id: "1key".into(),
        label: "k".into(),
        description: String::new()
    })));
}

#[test]
fn hostile_paths_are_refused() {
    for bad in [
        "${workspace}/../x",
        r"${workspace}\..\x",
        "${workspace}-other/x",
        "${WORKSPACE}/x",
        "//server/share",
        r"/\server\share",
        r"\\server\share",
        r"C:\Windows",
        "C:/x/../../Windows",
        "${workspace}/C:/x",
        "${workspace}/NUL",
        "${workspace}/con.txt",
        "${workspace}/CONIN$",
        "${workspace}/conout$.log",
        "${workspace}/clock$",
        "${workspace}/COM¹",
        "${workspace}/lpt³.txt",
        "${workspace}/out.",
        "${workspace}/out /x",
        "C:/tools.../x",
        "/x/a\u{0}b",
        "/x/a?b",
        "relative",
        "",
    ] {
        assert!(
            check_path("permissions.files.read", bad).is_err(),
            "{bad:?}"
        );
    }
    for ok in [
        "${workspace}",
        "${workspace}/.git",
        "${workspace}/./x",
        "${workspace}/com10",
        "/var/run/x.sock",
        "C:/tools",
    ] {
        assert_eq!(check_path("permissions.files.read", ok), Ok(()), "{ok:?}");
    }
}

#[test]
fn hostile_network_grants_are_refused() {
    for bad in [
        "https://user:pw@host",
        "https://host/path",
        "https://Host",
        "https://host:0",
        "https://host:65536",
        "https://host:-1",
        "tcp://host",
        "tcp://host:",
        "tcp://:5432",
        "https://",
        concat!("w", "s://host"),
        "https://host:80:81",
        " https://host",
    ] {
        assert!(check_network(bad).is_err(), "{bad:?}");
    }
    assert_eq!(check_network("tcp://db.local:65535"), Ok(()));
    for bad in ["http://localhost:*/x", "https://*", "file://x"] {
        let p = Permissions {
            embed: vec![bad.into()],
            ..Default::default()
        };
        assert!(p.validate().is_err(), "{bad:?}");
    }
}

#[test]
fn a_wildcard_network_entry_is_a_leading_label_over_a_domain() {
    for good in [
        "https://*.githubusercontent.com",
        "https://*.blob.core.windows.net",
        "http://*.example.org:8080",
    ] {
        assert_eq!(check_network(good), Ok(()), "{good}");
    }
    for (bad, says) in [
        ("*", "a wildcard entry is"),
        ("https://*", "whole first label"),
        ("https://*:443", "whole first label"),
        ("https://a*.example.com", "whole first label"),
        ("https://*.*.example.com", "whole first label"),
        ("https://*.com", "two labels"),
        ("https://*.co.uk", "public suffix"),
        ("https://*.github.io", "public suffix"),
        ("https://*.10.0.0", "address"),
        ("https://*.Example.com", "not a label"),
        ("https://*.example.com/x", "not a label"),
        ("https://*.example.com:0", "not a port"),
        ("https://*.example.com:*", "not a port"),
        ("tcp://*.example.com:22", "tcp:// takes no wildcard"),
        (concat!("w", "s://*.example.com"), "a wildcard entry is"),
    ] {
        let fault = check_network(bad).unwrap_err();
        assert!(fault.contains(says), "{bad}: {fault}");
    }
    // The core's every-port form stays for loopback hosts only.
    assert!(check_core_network("https://*.example.com:*").is_err());
}

#[test]
fn secrets_need_a_label_and_are_declared_once() {
    let secret = |id: &str, label: &str| SecretDecl {
        id: id.into(),
        label: label.into(),
        description: String::new(),
    };
    let check = |secrets| {
        Permissions {
            secrets,
            ..Default::default()
        }
        .validate()
    };
    assert!(
        check(vec![secret("key", " ")])
            .unwrap_err()
            .contains("needs a label")
    );
    assert!(
        check(vec![secret("key", "Key"), secret("key", "Again")])
            .unwrap_err()
            .contains("declared twice")
    );
    assert_eq!(
        check(vec![secret("key", "Key"), secret("token", "Token")]),
        Ok(())
    );
}

#[test]
fn a_secret_id_may_be_camel_case_but_not_twice_by_case() {
    let secret = |id: &str| SecretDecl {
        id: id.into(),
        label: "Label".into(),
        description: String::new(),
    };
    let check = |ids: &[&str]| {
        Permissions {
            secrets: ids.iter().map(|id| secret(id)).collect(),
            ..Default::default()
        }
        .validate()
    };
    for good in ["githubToken", "token", "app-key", "API_KEY", "a", "a__b"] {
        assert_eq!(check(&[good]), Ok(()), "{good}");
    }
    let long = "a".repeat(65);
    for bad in [
        "",
        "1token",
        "-x",
        "_x",
        "a.b",
        "a/b",
        "tök",
        "a b",
        long.as_str(),
    ] {
        let fault = check(&[bad]).unwrap_err();
        assert!(
            fault.contains("must be a letter, then letters"),
            "{bad:?}: {fault}"
        );
    }
    let twice = check(&["abc", "ABC"]).unwrap_err();
    assert!(twice.contains("differ only by case"), "{twice}");
    assert!(
        twice.contains("\"abc\"") && twice.contains("\"ABC\""),
        "{twice}"
    );
    // A camelCase secret setting names its secret: the manifest is read.
    let manifest = serde_json::json!({
        "id": "gh", "name": "GH", "version": "1.0.0", "api": 1,
        "permissions": { "secrets": [
            { "id": "githubToken", "label": "GitHub token", "description": "To call the API." }
        ] },
        "settings": { "githubToken": { "type": "secret", "title": "GitHub token" } }
    });
    let read = crate::plugin::manifest::parse(&manifest.to_string());
    assert!(read.is_ok(), "{read:?}");
    // The list form too, and its duplicate by case.
    let listed = |items: serde_json::Value| {
        let m = serde_json::json!({ "id": "gh", "name": "GH", "version": "1.0.0", "api": 1,
            "permissions": items });
        crate::plugin::manifest::parse(&m.to_string())
    };
    assert!(listed(serde_json::json!(["secret:githubToken"])).is_ok());
    let fault = listed(serde_json::json!(["secret:abc", "secret:ABC"])).unwrap_err();
    assert!(fault.to_string().contains("differ only by case"), "{fault}");
}

#[test]
fn the_first_fault_is_reported_in_the_order_of_the_keys() {
    // A bad file path and a bad program: the file path is named.
    let p = Permissions {
        files: FilePermissions {
            write: vec!["relative".into()],
            ..Default::default()
        },
        programs: ProgramPermissions {
            always: vec!["no de".into()],
            ..Default::default()
        },
        ..Default::default()
    };
    assert!(
        p.validate()
            .unwrap_err()
            .starts_with("permissions.files.write")
    );
}
