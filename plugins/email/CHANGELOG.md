# Changelog

All notable changes to the Email plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

The store page (`releaseNotes` in `plugin.json`) holds the notes of the current version only, at most 5,000 characters (wiki: Plugin manifest › Store page); this file holds all versions, newest first.

## [Unreleased]

### Changed

- The Email tab with no mailbox is a state, not a warning: "No mailbox connected", with **Add a mail server** (the plugin's settings) and a quieter link for a Google or Microsoft account (Settings › Experimental while connected accounts are off). One short Gmail help section replaces the two panels of text.
- A failed read is a toast with Retry, and the mailboxes already shown stay; "Mailboxes not loaded" only when nothing was read. While reading, "Reading the mailboxes…".

### Security

- An IMAP server's host (`imap1Host`, `imap2Host`, `imap3Host`) read from the workspace's settings file applies only once you approve it, since that server is sent the password kept in your secret store. A host saved before this version has to be approved once; one you set in the plugin's settings form needs no approval.

## [0.2.0] - 2026-12-19

### Added

- A provider per IMAP server (`imap<n>Provider`): **Gmail** sets `imap.gmail.com:993`, so reading Gmail needs only the address and a Google app password, with no Google Cloud app.
- The permission `network:tcp://imap.gmail.com:993`, granted when the plugin is added: Gmail is allowed by name, one answer for all its addresses.
- A **Read Gmail** section in the Email tab: turn on 2-Step Verification, create an app password, set it in the plugin's settings.

### Changed

- When Gmail refuses the sign-in, the tools answer that it needs an app password, where to make it and where to set it.
- The settings' words name the Gmail address and the app password.

## [0.1.0] - 2026-12-18

### Added

- Read-only agent tools `list_accounts`, `list_folders`, `list_messages` and `read_message` over Gmail (`gmail.readonly`), Microsoft Graph (`Mail.Read`) and IMAP servers over implicit TLS (`EXAMINE`, `BODY.PEEK`); email text marked as untrusted in every answer.
- The Email tab: the mailboxes the plugin can read and how to connect one.
- Settings for up to three IMAP servers, each password kept in Papote's secret store.
