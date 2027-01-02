---
name: Files previews and files that do not open
script: worktree-preview
tags: [plugin, files, preview, unhappy]
proposedBy: agent
---
## Goal
Check what Files shows for each kind of file: Markdown, SVG, image and PDF, then the same kinds broken, a binary file, text that is not UTF-8, a very long line and a file over the size limit.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA files previews', set Folder to the full path of a new empty folder outside any repository, start it with Files and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace.
2. In Files create 'page.md' with a title, a list, a table, a link to 'other.md' and a code block; save. Switch 'Text' to 'Rendered'; check each part is drawn. Create 'other.md', then click the link in page.md's rendered view; check other.md opens.
3. With Auto save 'Off' in the Files settings, type in page.md without saving and switch to 'Rendered'; check the note 'Shown as last saved: your unsaved edits are not in this view.' Save, and check the view follows.
4. Create 'pic.svg' holding <svg xmlns="http://www.w3.org/2000/svg" width="80" height="80"><script>alert(1)</script><circle cx="40" cy="40" r="30" fill="green"/></svg>; save. Switch 'Code' to 'Preview'; check a green circle shows and no script runs.
5. In the Terminal tab run: node -e "require('fs').writeFileSync('dot.png',Buffer.from('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==','base64'))" then open dot.png in Files; check a preview with 'PNG image', '1 × 1' and its size.
6. In the Terminal run: node -e "require('fs').writeFileSync('doc.pdf','%PDF-1.4\n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj\n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj\n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 200 200]>>endobj\ntrailer<</Root 1 0 R>>')" and open doc.pdf; check one blank page with 'PDF document' and '1 page'.
7. Create broken files in the Terminal: node -e "const f=require('fs');f.writeFileSync('bad.png',Buffer.concat([Buffer.from([137,80,78,71,13,10,26,10]),Buffer.alloc(50)]));f.writeFileSync('bad.pdf','%PDF-1.4 nothing')" and open each; check a plain message ('The preview could not be shown…', 'The document could not be shown…'), never a broken image icon or an endless spinner.
8. Run: node -e "require('fs').writeFileSync('blob.bin',Buffer.alloc(5000))" and open blob.bin; check '… A binary file: its contents are not shown.' and no editor.
9. Run: node -e "require('fs').writeFileSync('latin.txt',Buffer.from([99,97,102,233,10]))" and open latin.txt; check 'Opened read-only: the file is not UTF-8 …' and that typing changes nothing.
10. Run: node -e "require('fs').writeFileSync('long.txt','x'.repeat(1100000))" and open long.txt; check 'Opened read-only: a line of this file is over 1 MB…' and the page stays responsive.
11. Run: node -e "require('fs').writeFileSync('big.txt','line of text\n'.repeat(2000000))" (about 26 MB) and open big.txt; check it opens read-only a part at a time or says it is larger than the limit, naming the setting 'Largest file the editor opens'; no hang. If it opens, search it with Ctrl+F.
12. Create an empty file 'empty.txt' and an empty 'empty.md' (Rendered); check neither is a blank broken view.
13. Overwrite dot.png on disk while it is open (run the bad.png command with the name dot.png); check the preview follows or says why it cannot be shown.
14. Look at the Markdown, image and PDF views at about 400px wide; check nothing is cut off. Resize back.
15. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
Each good file shows in the view made for it with its true facts; each bad one shows a plain message that says why and what to do; no script of an SVG runs; a file shown read-only cannot be changed; nothing hangs, is blank or spins for ever; no unexpected error is logged.
