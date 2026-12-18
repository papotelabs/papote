# Automations

An automation is a prompt that Papote sends to an agent on a trigger, as a turn nobody watches. A plugin lists its automations (the Dashboard's automated notes are the example), and each runs only on a computer where the person approved it. Part of [[Features]].

## What the person can do

- An automation has a title, a prompt of up to 4,000 characters, an agent, optionally a provider, model and effort, and a trigger. A plugin may list at most 100 per workspace.
- **Triggers:** manual (only **Run now**), every N hours after the last run started (1 to 168), once at each start of Papote, or daily at a set time on this computer's clock. **Run now** works for every one.
- **Approval is the person's, per computer.** A changed automation (prompt, agent, model, trigger) does not run until it is approved again; renaming it does not need that. The person can also **revoke** an approval.
- **Settings › Papote › General › Automations:** how many runs go at once, and how many runs are kept per automation (older ones are removed at the automation's next run).

## What to expect

- A run is a conversation hidden from every list, titled with the automation's title and the day and time. Its output is capped by the plugin's limit (32 KB by default).
- If a due time comes while the previous run still goes, it is skipped, not queued. What came due while Papote was closed runs once at the next start. A run left open when Papote closed is marked failed.
- **Unattended rules:** no card is ever raised. A tool call the approval level would ask about is not run and says so ([[Approval levels]]); a plugin's own confirm is refused; asking the person, notices, calling other agents and permission and settings tools are withheld.
- A per-turn cap reached ends the run with an error ([[Usage and caps]]). What an automation's plugin does shows in [[Activity]].
