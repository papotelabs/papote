# Changelog

All notable changes to the Email plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

## [0.1.0] - 2026-12-18

### Added

- Read-only agent tools `list_accounts`, `list_folders`, `list_messages` and `read_message` over Gmail (`gmail.readonly`), Microsoft Graph (`Mail.Read`) and IMAP servers over implicit TLS (`EXAMINE`, `BODY.PEEK`); email text marked as untrusted in every answer.
- The Email tab: the mailboxes the plugin can read and how to connect one.
- Settings for up to three IMAP servers, each password kept in Papote's secret store.
