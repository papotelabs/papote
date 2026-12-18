# Plugin calls a plugin

Never directly. A plugin has no request that names another plugin, and a view's `ctx.call` reaches only its own backend. Two plugins meet only at a slot: one offers it (`offer` in its manifest), the other fills it (`contribute`) ([offer.rs](file:crates/papote-core/src/plugin/offer.rs)). Part of [[Calls between agents and plugins]].

**Checked against the code on 2026-12-18.**

```mermaid
sequenceDiagram
    actor P as Person
    participant S as Shell
    participant C as Core
    participant O as Owner plugin
    participant F as Contributor plugin
    P->>S: adds a plugin
    S->>C: add, manifest read strictly
    C->>C: declared conflicts checked from either side
    O->>C: slot.call slot and args
    alt not the owner, not offered, not a data slot, args too big or no context
        C-->>O: refused whole, no contributor is called
    else accepted
        C->>F: handler call with workspace, slot, args
        F-->>C: result, at most 1 MiB
        C-->>O: answer with results and errors, at most 3 MiB
    end
```

- **Only the owner** may `slot.call` (a `data` slot) or `slot.list` (a `view` slot) its own slot. The core refuses the call when the caller is not the owner, the slot is not offered or not `data`, or `args` lacks the offer's `context` ([slot_call.rs](file:crates/papote-core/src/plugin/slot_call.rs)).
- **Bounds**: `args` at most 2 MiB, 1 MiB per contributor's result, 3 MiB for the whole answer; a contributor that fails or is left out gets an `errors` entry, the others still answer. How contributors combine (`many`, `one`, `chain`, `menu`) is the slot's kind.
- **When added**: the manifest is read strictly (an unknown key, kind or context type refuses it), and adding is planned with the plugin's requirements. A declared `conflicts` between the plugins concerned refuses the add, from either side ([added.rs](file:crates/papote-core/src/plugin/added.rs)).
- **What a contributor can do** is what its own grant allows. The owner gets answers, never the contributor's grant, files or secrets.
- A plugin's other requests (`browser.*`, `terminal.*`, `run.*`, `settings.get`) are answered by the core for the capability the plugin holds, not by another plugin ([requests.rs](file:crates/papote-plugin-host/src/requests.rs)). `lent.rs` is not a path between plugins: it holds what **Allow once** lends one plugin for a turn ([lent.rs](file:crates/papote-plugin-host/src/lent.rs)).
