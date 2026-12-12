# axe-core 4.14.1 (bundled)

The accessibility engine behind `browser.audit` (Browser plugin, build piece 6). `src/audit.rs`
compiles `axe.min.js` into the core with `include_str!` and evaluates it in an isolated world of
the page over the browser's debugging channel; nothing is fetched at run time.

- **Version:** 4.14.1, pinned. `AXE_VERSION` in `src/audit.rs` must match, and a unit test checks
  the file's banner.
- **Source:** the npm package `axe-core@4.14.1`,
  `https://registry.npmjs.org/axe-core/-/axe-core-4.14.1.tgz`, file `package/axe.min.js`,
  unmodified.
- **Integrity of the tarball** (npm's): `sha512-FHfa+lmNjQZfJz1q8wKqIDwC6DExcHt/pkjNQb09a3NPjCKg2rhu5qb2S4r76ASyFNNtuFooJpZe37OgudVGtQ==`,
  checked when it was downloaded on 2026-11-27.
- **SHA-256 of `axe.min.js`:** `29348999450cdf2849a8e70b7912fc2da85a849da39c0d0d5394f51d4a9ed95c`.
- **Licence:** Mozilla Public License 2.0 (`LICENSE`), © Deque Systems, Inc.; the third-party
  notices of what it bundles are in `LICENSE-3RD-PARTY.txt`. MPL-2.0 is a file-level copyleft:
  the file is shipped unmodified with its licence, and its source is the npm package above. A
  change to `axe.min.js` itself would have to be published under the MPL.

To update: download the new tarball, check its `dist.integrity` from
`https://registry.npmjs.org/axe-core/<version>`, copy `axe.min.js`, `LICENSE` and
`LICENSE-3RD-PARTY.txt` here, then update `AXE_VERSION`, this file, and the version the
real-engine test `tests/capture.rs` expects.
