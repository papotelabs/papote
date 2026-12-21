# Changelog

All notable changes to the QA plugin are listed here. The format follows [Keep a Changelog 1.1.0](https://keepachangelog.com/en/1.1.0/), and the plugin follows [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.0] - 2026-12-21

### Added

- The findings of a QA agent's runs kept in `.papote/qa/`: `findings.json`, `ignored.json` and one folder per run, the newest ones as many as the **Runs kept** setting says.
- Agent tools: `begin_run`, `add_finding`, `end_run`, `last_run` and `list_findings`. A problem already ignored, or already reported and still open, is not added twice.
- Settings: what to test, copies of the app, what to check, videos, the most a run may cost and take, and runs kept.
- **Run QA** runs the agent `qa.tester` as an automation (`capability:automation`): **Approve Run QA** on a computer where it is not approved, then Run now; **Stop run** while it runs, with the elapsed time, the cost and the findings so far. An unattended run records what it was refused as "QA could not …" findings.
- **Fix** and **Fix all** start one conversation per finding, after the shell's go-ahead card, with a debugger or the Assistant chosen from the finding; the finding shows "Fixing in: …".
- Agent tool `mark_fixed`, for a finding a later run no longer reproduces, and `files` on `add_finding`.
