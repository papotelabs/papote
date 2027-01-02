---
name: Security – errors and edge cases
script: worktree-preview
tags: [plugin, security, unhappy]
proposedBy: agent
---
## Goal
Check the Security tab's refusals and safe states: a folder that is not a git repository, scanners that are off or not available, the TruffleHog consent, an empty reason, and a reload during a scan.
## Steps
1. Start worktree-preview and open its URL; open a workspace whose folder is NOT a git repository.
2. Check the Security tab is hidden (it needs '.git/') or, if shown, says clearly that it needs a repository; no blank view or crash.
3. Open the repository workspace's Security tab. Press 'Turn on…' on TruffleHog; check the dialog 'Turn on TruffleHog?' says secrets leave this machine; press 'Keep it off' and check TruffleHog is still 'off' in Settings. Do NOT press 'I accept: open the settings'.
4. Press 'Turn on…' on another scanner; check it only opens the settings and runs nothing. Do NOT enable any scanner. If one is already on and the Docker plugin or its image is missing, check it shows 'Not available here' / 'The scanners image could not be built: …' with a readable reason and 'Try again', and never run it yourself.
5. Press 'Scan again' and reload the page right away; check the tab comes back with 'Leak checks' read or running (or 'the plugin was restarted while it read the repository. Scan again to read it.') and no blank view.
6. Open any finding's 'Mark safe…', leave 'Why it is safe (required)' empty and press 'Mark safe'; check it is refused and nothing is written to .papote/security-allow.json. Press Cancel and check nothing changed.
7. Check each scanner row's state label (off, not run, running, out of date, failed, unavailable) is one of the known words and that the note 'A scanner that is off, running or out of date has not looked at the repository as it is now.' shows.
8. Check 'Run all' is disabled or does nothing harmful while every scanner is off (the 'Turn scanners on…' action is offered instead).
9. Read the browser logs for errors; stop the Runner run.
## Expected
A non-repository workspace has no broken Security view, off and unavailable scanners are stated clearly and nothing external runs, the TruffleHog consent can be declined, an empty reason is refused and writes nothing, a reload mid-scan recovers, and no unexpected errors are logged.
