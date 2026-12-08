//! The keymap against its store in memory.

use super::fake::MemoryKeyBindings;
use super::*;
use crate::fakes::block_on;

fn keymap() -> (Keymap, Arc<MemoryKeyBindings>) {
    let store = Arc::new(MemoryKeyBindings::default());
    (Keymap::new(store.clone()), store)
}

fn binding(owner: &str, command: &str, keys: &[&str]) -> KeyBinding {
    KeyBinding {
        owner: owner.into(),
        command: command.into(),
        keys: keys.iter().map(|k| (*k).to_owned()).collect(),
    }
}

fn command(owner: &str, command: &str) -> KeyCommand {
    KeyCommand {
        owner: owner.into(),
        command: command.into(),
    }
}

#[test]
fn set_keeps_canonical_keys_and_answers_every_override_in_order() {
    let (keymap, _) = keymap();
    let after = block_on(keymap.set(vec![
        binding("files", "open", &["Shift+Mod+p", "F4"]),
        binding("papote", "palette-recent", &[]),
    ]))
    .unwrap();
    assert_eq!(
        after,
        [
            binding("files", "open", &["Mod+Shift+P", "F4"]),
            binding("papote", "palette-recent", &[]),
        ]
    );
    // A second set replaces the command's override, and keeps the others.
    let after = block_on(keymap.set(vec![binding("files", "open", &["Alt+O"])])).unwrap();
    assert_eq!(after[0], binding("files", "open", &["Alt+O"]));
    assert_eq!(after.len(), 2);
    assert_eq!(block_on(keymap.list()).unwrap(), after);
}

#[test]
fn a_replace_moves_a_key_in_one_change() {
    let (keymap, _) = keymap();
    block_on(keymap.set(vec![binding("git", "commit", &["Mod+Enter"])])).unwrap();
    // The shell found the conflict: the new command takes the key, the other loses it.
    let after = block_on(keymap.set(vec![
        binding("files", "save-all", &["Mod+Enter"]),
        binding("git", "commit", &[]),
    ]))
    .unwrap();
    assert_eq!(after[0], binding("files", "save-all", &["Mod+Enter"]));
    assert_eq!(after[1], binding("git", "commit", &[]));
}

#[test]
fn a_bad_change_is_refused_whole() {
    let (keymap, _) = keymap();
    block_on(keymap.set(vec![binding("files", "open", &["Mod+P"])])).unwrap();
    let bad = [
        vec![binding("files", "find", &["Mod+K"])],
        vec![binding("files", "find", &["Escape"])],
        vec![binding("files", "find", &["ctrl+,"])],
        vec![binding("files", "find", &["Hyper+F"])],
        vec![binding("files", "find", &["F2", "f2"])],
        vec![binding("files", "find", &["F1", "F2", "F3", "F4", "F5"])],
        vec![binding("Files", "find", &["F2"])],
        vec![binding("shell", "find", &["F2"])],
        vec![binding("files", "Find", &["F2"])],
        vec![
            binding("files", "find", &["F2"]),
            binding("files", "find", &["F3"]),
        ],
        vec![
            binding("files", "open", &["F9"]),
            binding("files", "x", &["Mod+K"]),
        ],
    ];
    for change in bad {
        let err = block_on(keymap.set(change.clone())).unwrap_err();
        assert!(
            matches!(err, KeymapError::Invalid(_)),
            "{change:?}: {err:?}"
        );
    }
    assert_eq!(
        block_on(keymap.list()).unwrap(),
        [binding("files", "open", &["Mod+P"])],
        "nothing changed"
    );
    let too_many = (0..=MAX_CHANGE)
        .map(|i| binding("files", &format!("c{i}"), &[]))
        .collect();
    assert!(block_on(keymap.set(too_many)).is_err());
}

#[test]
fn reset_removes_commands_and_whole_owners() {
    let (keymap, _) = keymap();
    block_on(keymap.set(vec![
        binding("files", "open", &["Mod+P"]),
        binding("files", "find", &["Mod+Shift+F"]),
        binding("git", "commit", &["Mod+Enter"]),
        binding("papote", "settings", &[]),
    ]))
    .unwrap();
    let after = block_on(keymap.reset(vec![command("papote", "settings")], vec![])).unwrap();
    assert_eq!(after.len(), 3);
    let after = block_on(keymap.reset(vec![], vec!["files".into()])).unwrap();
    assert_eq!(after, [binding("git", "commit", &["Mod+Enter"])]);
    // Resetting what has no override is no error.
    assert!(block_on(keymap.reset(vec![command("git", "push")], vec![])).is_ok());
    assert!(block_on(keymap.reset(vec![], vec!["Bad Owner".into()])).is_err());
}

/// A store where a `keys.set` of `files.late` lands between a read and the next change, as
/// another window's would.
#[derive(Default)]
struct SetBetween {
    inner: MemoryKeyBindings,
    read: std::sync::atomic::AtomicBool,
}

#[async_trait]
impl KeyBindingStore for SetBetween {
    async fn key_bindings(&self) -> Result<Vec<KeyBinding>, StoreError> {
        self.read.store(true, std::sync::atomic::Ordering::SeqCst);
        self.inner.key_bindings().await
    }

    async fn change_key_bindings(
        &self,
        set: Vec<KeyBinding>,
        reset: Vec<KeyCommand>,
        reset_owners: Vec<String>,
    ) -> Result<(), StoreError> {
        if self.read.swap(false, std::sync::atomic::Ordering::SeqCst) {
            let late = vec![binding("files", "late", &["F7"])];
            self.inner.change_key_bindings(late, vec![], vec![]).await?;
        }
        self.inner
            .change_key_bindings(set, reset, reset_owners)
            .await
    }
}

#[test]
fn a_reset_of_an_owner_clears_a_set_landing_meanwhile() {
    let store = Arc::new(SetBetween::default());
    let keymap = Keymap::new(store.clone());
    block_on(keymap.set(vec![binding("files", "open", &["Mod+P"])])).unwrap();
    store.read.store(false, std::sync::atomic::Ordering::SeqCst);
    block_on(keymap.reset(vec![], vec!["files".into()])).unwrap();
    let left = block_on(store.inner.key_bindings()).unwrap();
    assert!(left.is_empty(), "{left:?}");
}

#[test]
fn a_reserved_key_is_refused_naming_its_command() {
    let (keymap, _) = keymap();
    let err = block_on(keymap.set(vec![binding("files", "find", &["Mod+K"])])).unwrap_err();
    assert!(err.to_string().contains("files.find"), "{err}");
}

#[test]
fn a_store_failure_is_reported() {
    let (keymap, store) = keymap();
    store.fail();
    let err = block_on(keymap.list()).unwrap_err();
    assert!(matches!(err, KeymapError::Store(_)), "{err:?}");
}

#[test]
fn bindings_serialize_as_the_shell_reads_them() {
    let json = serde_json::to_value(binding("files", "open", &["Mod+P"])).unwrap();
    assert_eq!(
        json,
        serde_json::json!({ "owner": "files", "command": "open", "keys": ["Mod+P"] })
    );
}
