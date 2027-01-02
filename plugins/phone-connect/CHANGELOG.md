# Changelog

All notable changes to the Phone connect plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.0] - 2027-01-01

### Added

- A **Phone connect** tab, after Terminal: a QR code that opens Papote on a phone, signed in. With the desktop app, a switch turns the server's LAN listener on and off and the tab shows its address, its certificate's fingerprint and what to expect (a certificate warning once, the same network); with a remote backend the code and the address are always there. The tab says why when phone access is not available, and points to Settings › Experimental › Remote backend when that is the reason.
- A **Phone connect** panel for the Dashboard: a small code and its address, or the reason.
- The code is drawn on this computer, with no network request; the access key is in the picture only, never written as text.
