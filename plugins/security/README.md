# Security

Papote's Security plugin. **Slice S1:** the built-in checks (credential files committed or unignored, token-shaped lines committed, staged or on disk, literal secrets in Dockerfiles, compose files and CI workflows, remotes with a password, `credential.helper store` in the repository's config), the allowlists (`.papote/security-allow.json`) and the agent's four tools (`scan`, `allow`, `revoke`, `allowlist`). No history, no scanner, no tab yet. The spec, the slices and the open questions are the wiki page *Security plugin* (`.papote/wiki/plugins/security-plugin.md`).

## Layout

- `plugin.json`: identity, permissions (`git` always; the scanners, `cargo-audit`, `pnpm`, `npm` and `docker` detected), the settings (which scanners run, and each one's time limit), the tools, the guide and the agent.
- `GUIDE.md`: what the agent reads with `guide`.
- `agents/investigator.md`: the investigator, working with Papote's tools (no shell).
- `backend/`: the Rust crate built into `dist/backend/security.wasm` (`pnpm build`, needs `rustup target add wasm32-wasip2`). `cargo test --manifest-path backend/Cargo.toml` runs its tests natively.

## Next

Slice S2: the history read, in parts across calls (wiki: Security plugin › Slices).
