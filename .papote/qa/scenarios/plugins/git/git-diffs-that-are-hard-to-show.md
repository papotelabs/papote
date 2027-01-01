---
name: Git diffs that are hard to show
script: worktree-preview
tags: [plugin, git, diff, settings, unhappy]
proposedBy: agent
---
## Goal
Check the diff view and its settings with a binary file, a large file, whitespace-only changes, a rename, names with spaces and accents, a file whose change goes away, and addresses that lead nowhere.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git diffs', set Folder to the full path of a new empty folder outside any repository, start it with Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace.
2. In the Terminal run one by one: git init -b main ; git config user.name QA ; git config user.email qa@example.com ; node -e "const f=require('fs');f.writeFileSync('bin.dat',Buffer.from([0,1]));f.writeFileSync('big.txt','a\n'.repeat(600000));f.writeFileSync('ws.txt','a\nb\n');f.writeFileSync('old.txt','keep this text\n'.repeat(20));f.writeFileSync('été 1.txt','x\n')" ; git add . ; git commit -m base.
3. Run: node -e "const f=require('fs');f.writeFileSync('bin.dat',Buffer.from([0,2]));f.writeFileSync('big.txt','b\n'.repeat(600000));f.writeFileSync('ws.txt',' a\nb \n');f.writeFileSync('été 1.txt','y\n')" ; git mv old.txt new.txt. Open the Git tab and press Refresh; check the five changes, with the accents drawn right and new.txt as R 'from old.txt'.
4. Open bin.dat; check 'bin.dat is a binary file: no text diff.' Open new.txt; check the rename is said and the view is not blank.
5. Open big.txt; check 'big.txt is larger than 512 KB (the setting Largest diff shown).' with 'Load the diff'; press it; check it draws or says why, without freezing the page.
6. Open ws.txt; check both lines show as changed. Set Whitespace to 'Ignore all whitespace'; check 'Only whitespace changed in ws.txt…' with 'Show all'; press it and check the diff is back. Try the two other options.
7. Open 'été 1.txt'; switch 'Unified' and 'Split'; press 'Open in editor'; check Files opens that very file. Go Back; check the same diff.
8. With ws.txt's diff open, run in the Terminal: git checkout ws.txt. Press Refresh; check 'ws.txt has no change now.' with the link 'Overview', and that it works.
9. Open addresses by hand: the Git tab's address followed by /no-such-file.txt ; then ?view=compare ; then ?view=compare&base=main&head=nope ; then ?view=compare&base=main&head=main. Check each says in plain words what is wrong or that no file changed; none is blank.
10. Run: git branch before ; git commit -am changes. Open ?view=compare&base=before&head=main; check the count of files, 'From the merge base …', the list, and a file's diff with the way back to 'All files'.
11. Open the Git plugin's settings; check each field's title, help and unit, the advanced ones included. Try 0 and 99999 in 'Commits listed' and letters in 'Context lines'; check they are refused or limited with a message. Set 'Diff whitespace' to 'Ignore all whitespace'; check a new diff starts with it; reset it.
12. Check that 'Git token' never shows a value and can be left empty.
13. Look at a Split diff at about 400px wide; check it can be read or falls back to Unified. Resize back.
14. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
Every change is listed with its right letter and name; what cannot be drawn as text says why and offers the next step; the whitespace options change only what they name; an address that leads nowhere says so; settings refuse bad values; the page never freezes or goes blank; no unexpected error is logged.
