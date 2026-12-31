---
name: Security
script: worktree-preview
tags: [plugin, security]
proposedBy: agent
---
## Goal
Check the Security tab: the built-in leak checks, the findings sections, a finding's detail, marking safe and taking back. No external scanner is run: they stay off.
## Steps
1. Start worktree-preview and open its URL; open a workspace (a git repository) and its Security tab.
2. Check the 'Scanners' and 'Findings' panes show; the leak checks line moves from 'Leak checks: reading the repository…' to 'Leak checks: read at <time>.'; the scanners (Gitleaks, TruffleHog, Trivy, Semgrep, dependency audits) show 'off' with 'Turn on…'. Do NOT turn any on and do NOT press 'Run all'.
3. Press 'Scan again'; check the leak checks read again with no error.
4. Check the finding chips (Secrets, Dependencies, Code, Infrastructure, each with a count) and the 'N findings' count; click a chip and check the list filters to that section. If there is none, check 'Nothing found here' and its text show.
5. Open a finding if one exists; check its path, its reach line ('Committed.', 'Removed from the files, still in the history.', etc.), 'Open in Files', and that no secret value is shown anywhere.
6. Create a throwaway file 'qa-secret.txt' in Files containing the fake line 'password = qa-not-a-real-secret-123'; press 'Scan again'; check whether a finding for it appears with 'Only on disk: git add would take it.' (a built-in check may not flag it: say which).
7. On any finding press 'Mark safe…'; check the dialog 'Mark safe' with 'What is safe', 'This finding' / 'Every finding under …', and 'Why it is safe (required)'; type a reason 'QA fixture'; confirm; check it shows '✓ Marked safe: “QA fixture”' and 'Show marked safe (N)' appears. Then press 'Take back' and check the finding is open again.
8. Delete 'qa-secret.txt' and check .papote/security-allow.json holds no 'QA fixture' mark (remove it if it does); press 'Scan again'.
9. Open the Dashboard if present, add the 'Security' panel and check it counts findings by section and links to the tab; remove it.
10. Open Settings > Security; check 'Read the history', 'Audit Rust and JavaScript dependencies', 'Scan for secrets (Gitleaks)', 'Run scanners in Docker' show; change nothing.
11. Read the browser logs for errors; stop the Runner run.
## Expected
The leak checks read the repository and report their time, findings group by section with counts, marking a finding safe needs a reason and can be taken back, no secret value is displayed, no external scanner or Docker is started, the throwaway file and marks are removed, and no errors are logged.
