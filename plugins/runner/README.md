# Runner plugin

Runs the workspace's scripts, listed in `.papote/runner/runner.json`, after the person approves each one. It adds a tab with each script's state, Start, Stop and Restart, a live log, run history, and two Dashboard panels (Runs, and Quick start with Start, Stop and Restart for the scripts you pick), plus agent tools and the agent `runner.engineer`. It lends the QA plugin its scripts' names, and nothing else of them, through QA's slot `qa.scripts` (handler `scriptNames`), for the QA scenario form.
