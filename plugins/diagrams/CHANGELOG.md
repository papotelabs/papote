# Changelog

All notable changes to the Diagrams plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.23] - 2027-01-02

### Changed

- Rebuilt for Papote 0.3.0.

## [0.1.20] - 2026-12-30

### Changed

- Rebuilt for Papote 0.2.1.

## [0.1.19] - 2026-12-29

### Changed

- Mermaid 13 draws the diagrams (12.4.1 before): the same kinds of diagram, drawn several times faster, with drawing code about half the size. Layouts and line routing differ a little from before.
- Labels are drawn as text. `<br/>`, `<b>`, `<i>`, `<u>`, `<s>`, `<sub>`, `<sup>` and Markdown strings still format a label; any other HTML tag now shows as written.
- Mermaid's security level is `stricter`: a link or an image whose address leaves the document is left out of the drawing (Papote already removed them when cleaning it).
- A text that is no diagram shows Mermaid's reason alone, without its hint for integrators.
- Rebuilt for Papote 0.2.0.

### Removed

- Math (`$$…$$`), Font Awesome icons (`fa:fa-…`), the hand-drawn look (`look: handDrawn`) and the ELK layout (`layout: elk`): Mermaid 13 moved them to packages of their own, which the plugin does not include. Math and icon names show as written; the look and the layout fall back to the defaults.

## [0.1.15] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.17.

## [0.1.14] - 2026-12-18

### Changed

- Rebuilt for Papote 0.1.16.

## [0.1.13] - 2026-12-17

### Changed

- Rebuilt for Papote 0.1.15.

## [0.1.12] - 2026-12-16

### Changed

- Rebuilt for Papote 0.1.14.

## [0.1.11] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.13.

## [0.1.10] - 2026-12-13

### Changed

- Rebuilt for Papote 0.1.12.

## [0.1.9] - 2026-12-11

### Changed

- Rebuilt for Papote 0.1.11.

## [0.1.8] - 2026-12-10

### Changed

- Rebuilt for Papote 0.1.10.

## [0.1.7] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.9.

## [0.1.6] - 2026-12-09

### Changed

- Rebuilt for Papote 0.1.8.

## [0.1.5] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.7, which fixes plugin tabs that could not load their data since 0.1.6 ("unknown argument _meta").

## [0.1.4] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.6.

## [0.1.3] - 2026-12-08

### Changed

- Rebuilt for Papote 0.1.5.

## [0.1.2] - 2026-12-06

### Changed

- Rebuilt for Papote 0.1.4.

The first release (fenced `mermaid` and `salt` blocks drawn wherever Papote shows Markdown: the Files tab, Wiki pages, Dashboard notes, agents' replies; it needs no permission, since its drawing code runs in a sandboxed frame that reaches nothing) and the other versions before 0.1.2 predate this file.
