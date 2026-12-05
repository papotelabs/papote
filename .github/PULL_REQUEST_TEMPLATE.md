## Goal

What this achieves: the problem solved, for whom, and why this way.

## What changed

## How it was tested

## Conversation

If an agent did the work, attach the `.papote-conversation.json` export(s) (Papote: **Export conversation**), after reading them for secrets, personal paths and customer data. Otherwise write: not agent-assisted.

## Checklist

- [ ] I have signed the CLA (comment `I have read the CLA Document and I hereby sign the CLA`; `recheck` to rerun the check)
- [ ] Checks pass: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`, `pnpm typecheck`
- [ ] The wiki is updated if the design changed
- [ ] Architectural decisions justified in the wiki (with a Mermaid diagram if it helps), or: no architectural change
- [ ] One goal per pull request

See [CONTRIBUTING.md](../CONTRIBUTING.md).
