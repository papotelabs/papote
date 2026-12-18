//! Tests of the sentence an item says to the person.

use super::tests::it;

#[test]
fn words_say_what_the_item_lets_happen() {
    let w = |t: &str| it(t).words();
    assert_eq!(w("program:cargo"), "Runs `cargo` as you");
    assert_eq!(w("program:*"), "Runs any program as you");
    assert_eq!(w("program:py*"), "Runs any program matching `py*` as you");
    assert_eq!(
        w("files.write:${workspace}/.papote/runner"),
        "Writes in `.papote/runner`"
    );
    assert_eq!(
        w("files.write:${workspace}/**"),
        "Writes anywhere in the workspace"
    );
    assert_eq!(w("files.write:${workspace}"), "Writes in the workspace");
    assert_eq!(
        w("files.read:${home}/.cargo"),
        "Reads in `.cargo` of your home folder"
    );
    assert_eq!(
        w("files.read:${home}/**"),
        "Reads anywhere in your home folder"
    );
    assert_eq!(
        w("files.cache:${cache}/x"),
        "Keeps cache files in `x` of Papote's cache"
    );
    assert_eq!(
        w("files.write:${workspace}/src/**"),
        "Writes anywhere in `src`"
    );
    assert_eq!(w("files.write:/opt/x"), "Writes in `/opt/x`");
    assert_eq!(w("files.write:/**"), "Writes anywhere on this computer");
    assert_eq!(
        w("files.write:${workspace}/*/x"),
        "Writes in any folder matching `${workspace}/*/x`"
    );
    assert_eq!(w("network:https://crates.io"), "Connects to crates.io");
    assert_eq!(
        w("network:https://*.github.com"),
        "Connects to any github.com host"
    );
    assert_eq!(w("network:*"), "Connects anywhere");
    assert_eq!(w("network:https://x:8443"), "Connects to x:8443");
    assert_eq!(w("page:https://github.com"), "Opens pages of github.com");
    assert_eq!(w("page:*"), "Opens any page");
    assert_eq!(
        w("embed:http://localhost:5173"),
        "Shows localhost:5173 in a frame"
    );
    assert_eq!(
        w("embed:http://localhost:*"),
        "Shows any localhost port in a frame"
    );
    assert_eq!(w("embed:*"), "Shows any address in a frame");
    assert_eq!(w("secret:git/token"), "Uses your Git token");
    assert_eq!(w("secret:npm/token"), "Uses the secret `npm/token`");
    assert_eq!(w("capability:terminal"), "Opens terminals as you");
    assert_eq!(w("tool:git.*"), "Uses any `git` tool");
    assert_eq!(w("tool:*"), "Uses any tool");
    assert_eq!(w("tool:git.push"), "Uses the tool `git.push`");
    assert_eq!(
        w("agent.call:handoff:rust.writer"),
        "Hands the conversation to rust.writer"
    );
    assert_eq!(w("agent.call:nested:*"), "Calls any agent nested");
    assert_eq!(
        w("agent.call:start:rust.writer"),
        "Starts a conversation running rust.writer"
    );
    assert_eq!(
        w("settings.change:maxCostPerTurn"),
        "Changes the setting `maxCostPerTurn`"
    );
    assert_eq!(w("settings.change:*"), "Changes any setting");
    assert_eq!(w("plugin.add:docker"), "Adds the plugin `docker`");
    assert_eq!(w("plugin.add:*"), "Adds any plugin");
    assert_eq!(w("workspace.delete:diet-plan"), "Deletes `diet-plan`");
    assert_eq!(w("workspace.delete:*"), "Deletes any workspace");
    assert_eq!(
        w("plugin.grant:docker:network:https://ghcr.io"),
        "Lets `docker` connect to ghcr.io"
    );
    assert_eq!(
        w("plugin.grant:docker:network:*"),
        "Lets `docker` connect anywhere"
    );
    assert_eq!(
        w("plugin.grant:papote:program:cargo"),
        "Lets Papote run `cargo` as you"
    );
    assert_eq!(
        w("plugin.grant:docker:*"),
        "Adds any permission to `docker`"
    );
    assert_eq!(w("plugin.grant:*"), "Adds any permission to any plugin");
}

#[test]
fn every_capability_has_words() {
    use crate::plugin::host::HostCapability;
    for c in HostCapability::ALL {
        let words = it(&format!("capability:{}", c.as_str())).words();
        assert!(!words.contains("the capability"), "{}: {words}", c.as_str());
    }
}

#[test]
fn plain_http_to_another_host_says_its_scheme() {
    let w = |t: &str| it(t).words();
    assert_eq!(
        w("network:http://example.com"),
        "Connects to http://example.com"
    );
    assert_eq!(w("network:https://example.com"), "Connects to example.com");
    assert_eq!(
        w("page:http://*.example.com"),
        "Opens pages of any http://example.com host"
    );
    assert_eq!(
        w("plugin.grant:docker:network:http://ghcr.io"),
        "Lets `docker` connect to http://ghcr.io"
    );
    // On this computer it crosses no network: the wiki's wording stands.
    assert_eq!(
        w("embed:http://127.0.0.1:5173"),
        "Shows 127.0.0.1:5173 in a frame"
    );
    assert_eq!(w("embed:http://[::1]:5173"), "Shows [::1]:5173 in a frame");
}
