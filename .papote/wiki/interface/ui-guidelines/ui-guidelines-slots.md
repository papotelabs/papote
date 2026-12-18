# UI guidelines › Slots

**Rule: a component that holds a list of actions or content, or where a plugin's knowledge would help, offers a slot instead of special-casing a plugin.** The shell's own parts use the same public slots as plugins. Part of [[UI component guidelines]].

## When

- Offer one for items another plugin could add (menu, toolbar, header, card footer, list row) or data with several possible sources (search, hover, formatters).
- Never for the component's own behaviour, for consent and trust surfaces (questions, confirmations, add-plugin and secret cards, the Needs you badge), or for styling (views send design props, not CSS).

## Naming

- Core slots are `shell.*` and `conversation.*` (`shell.tab`, `shell.pane`, `shell.menu`, `conversation.card`…); fields are in the core-slots table of [plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md).
- A plugin's slot is declared under `offer` in its manifest by a bare name; its full id is `<owner id>.<name>` (`files.editor.gutter`). `check_slot_name` is in [offer.rs](file:crates/papote-core/src/plugin/offer.rs). One kind per slot.
- An item menu is an owner-named slot of kind `menu`; `shell.menu` entries name it in `place`.

```json
"offer": {
  "tree-row": { "kind": "menu" },
  "editor.gutter": { "kind": "many", "accepts": "data", "context": { "path": "string" } }
}
```

## Kinds

| Kind | Behaviour |
|---|---|
| `many` | All contributions show, merged by priority |
| `one` | One active, the person picks; `by` names the `string` context field |
| `chain` | Each contribution takes the previous output; may also take `by` |
| `menu` | Item menu; no `accepts`, never called |

Every kind but `menu` must set `accepts`:

| `accepts` | Behaviour |
|---|---|
| `"view"` | The contributor draws UI in its own worker; the owner lists it (`slot.list`) |
| `"data"` | The owner draws from data the `handler` returns (`slot.call`), cheaper |

- Context is minimal and stable: ids and small values, never whole objects or secrets. Adding a field is safe, renaming is not.
- Only the owner calls or lists its slot; `slot.call` is refused otherwise ([slot_call.rs](file:crates/papote-core/src/plugin/slot_call.rs)).

## Empty and slow

- The component draws first; contributions fill in. It never waits on a slot.
- An empty slot draws nothing (no heading, no frame, no layout jump).
- A failed view keeps its size and shows a failure line with **Reload** ([ViewFailed.tsx](file:shell/src/ui/plugins/ViewFailed.tsx), used by [RemoteView.tsx](file:shell/src/ui/plugins/RemoteView.tsx)).
- Say in a comment which slot a component offers. The shell reads contributions in [slots.ts](file:shell/src/plugins/slots.ts) and [contributions.ts](file:shell/src/plugins/contributions.ts).
