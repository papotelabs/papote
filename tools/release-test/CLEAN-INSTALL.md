# Clean install: a released Papote on a computer that never had it

The **Clean install** workflow (`.github/workflows/clean-install.yml`) installs a released Papote on
a throwaway Windows runner, as a newcomer would, and reports what happened. Run it after a release:
Actions › Clean install › Run workflow, with `stable`, `beta` or a version such as `0.1.16`; empty
tests both `stable` and `beta`. Never run its script on your own PC (it refuses to).

For each version, once with WebView2 there and once with WebView2 removed first, it:

1. downloads the installer and `SHA256SUMS` from the GitHub release, checks the hash, notes the
   signature and scans the file with Defender;
2. moves away Git and the Visual C++ runtime (`vcruntime140.dll` and its kin: the runner has them, a
   fresh Windows does not, and 0.2.0 did not start without them), and starts everything with an environment built from scratch: only the Windows
   folders on `PATH`, nothing of the runner's;
3. installs silently, then checks the files, the shortcuts and the Installed apps entry;
4. starts Papote on fresh data: ready, the time until the window draws something, still up after
   45 s, a second launch, whether it opens in sight over a maximised window, a clean close;
5. walks the first run by pressing and typing: the "No AI provider found" dialog, the demo, a first
   workspace, a message, the Git plugin without Git;
6. uninstalls silently and lists what is left.

The run's summary holds the results. The artifacts (kept 14 days) hold `report.md`, `papote.log`, and
a screenshot and the text of each page: look at the screenshots, a pass does not say a page looks
right.

## What it cannot show

The runner is Windows Server with an administrator account and UAC off, a 1024 × 768 screen, no
graphics card and many programs installed (Git is moved away, the others are only off `PATH`). A
silent install shows no installer page, no SmartScreen and no UAC prompt. No provider is ever signed
in. Its timings are a slow computer's.

## By hand, on a real PC

On a Windows 11 PC, or in a new Windows account on one, that never had Papote, Claude Code or Git.
Note what the screen says at each step, and take a picture of anything a newcomer would stop at.

1. In Edge, open <https://papotelabs.com/download/>. Does the download start? Does Edge hold it back
   ("isn't commonly downloaded"), and how many clicks to keep it?
2. Open the file. Does SmartScreen say "Windows protected your PC"? Is **More info › Run anyway**
   there? If Smart App Control is on (Windows Security › App & browser control), does it block the
   installer with no way through?
3. Go through the installer's pages. Does it ask for an administrator? Leave **Run Papote** ticked on
   the last page.
4. With the browser maximised, does Papote open in front of it, or only as a taskbar button? Count
   the seconds until the window is no longer blank.
5. Read the "No AI provider found" dialog. Follow it to install Claude Code and sign in, press
   **Detect again**: is it found without restarting Papote?
6. Create a workspace, once with no folder and once with one, and send the Assistant a first message.
7. Add the Git plugin with Git not installed. Install Git: does the plugin find it, and what did you
   have to press?
8. Close Papote, restart the PC, open Papote from the Start menu: is everything still there?
9. If the screen is scaled (125 %, 150 %) or a second antivirus is installed, note it: neither is
   tested on the runner.
10. Uninstall from Settings › Apps › Installed apps. Is there a box to delete the app's data? Look
    for what is left in `%LOCALAPPDATA%\Papote`, `%APPDATA%\app.papote` and
    `%LOCALAPPDATA%\app.papote`.
