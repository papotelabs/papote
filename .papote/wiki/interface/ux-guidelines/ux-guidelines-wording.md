*Draft, 2026-12-20: to be reviewed by the person.*

# UX guidelines › Wording

How the words on Papote's screens, cards and notices are written, by the shell, by plugins and by agents. How the words are stored and translated is [[UI guidelines › Text and i18n]]; this page is about what they say. Part of [[UX guidelines]].

## Rules

| Rule | Example in Papote |
|---|---|
| **Plain words, short sentences.** One idea a sentence; no jargon the person did not choose. | "The turn hasn't started. Nothing was written to the workspace folder." ([cardWords.ts](file:shell/src/ui/cards/cardWords.ts)) |
| **The person's terms, not internal names.** A wire value, type or id never reaches the screen as is. | The state `needs-you` shows as "Needs you" ([format.ts](file:shell/src/state/format.ts) `STATE_LABEL`). |
| **A button names its action**, as a verb: what happens when pressed, not "OK" or "Yes". | "Retry", "Work in the workspace folder", "Always allow `<tool>`" ([Git's strings.ts](file:plugins/git/views/strings.ts), [cardWords.ts](file:shell/src/ui/cards/cardWords.ts), [ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)). |
| **An error says what happened, then what to do**, and what was not done when that reassures. | "Couldn't make this conversation's working folder" with a button to make it again and "Nothing was written…" ([cardWords.ts](file:shell/src/ui/cards/cardWords.ts)). |
| **A settled card says the outcome in one line**, with the act in bold. | "✓ You confirmed: **…**", "Expired: the turn ended before an answer · **…** was not done" ([ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx)). |
| **One term per thing, everywhere.** Use the [[Glossary]]'s words; a new term is added there first. | "Workspace", "conversation", "card", "plugin", "Allow once / Always allow". |
| **Say who acts.** A card says who asks ("asked by …", "<plugin> asks") and who will be told the answer. | [ConfirmationCard.tsx](file:shell/src/ui/cards/ConfirmationCard.tsx) |
| **Sizes are binary and written KB, MB, GB.** 1 KB = 1024 bytes, as Windows counts; never "kB" nor "KiB" in what the person reads. Three significant digits, through the one formatter every view and the shell use. | "596 MB", "1.24 GB", "0 B" ([format.ts](file:packages/plugin/src/view/format.ts) `formats().bytes`, `sizeText`); a chart's `bytes` values ([chartModel.ts](file:shell/src/ui/lib/charts/chartModel.ts)); "Over 5 MB, even shrunk" ([images.ts](file:shell/src/state/images.ts)). |

## The third person in cards and questions

An agent writes the words of a question, its options and a confirmation, but the person reads them, so "you" and "I" could mean either. Agent-written text in cards and questions names the actor in the third person: "The agent commits the change", "The person clicks Allow", "Should the agent commit now?". Never "you" or "I". This is a built-in rule every agent reads ([rules.md](file:crates/papote-core/src/rules.md)).

The shell's own words on a card speak to the person, who is the only reader: "✓ You confirmed", "Your turn". That stays unambiguous because the shell never speaks as an agent.

## Tone

- Calm and factual; no exclamation marks, no blame ("could not", not "you failed to").
- Name the risk plainly on a careful card; do not soften it nor dramatise it.
- No marketing words and no filler ("simply", "just", "successfully").

## Targets not met yet

- Some errors say what happened but not what to do: the connection banner's failed state gives the reason only ([connectionText.ts](file:shell/src/ui/frame/connectionText.ts)).
- Since 2026-12-30 the shell's buttons say **Retry** (busy: "Retrying…"), its cards and the desktop boot screen ([BootPanel.tsx](file:shell/src/ui/boot/BootPanel.tsx)) included, and so do the Files and Terminal views. One button still says "Try again": the Security view's, on a scanner that is not available here ([Security's strings.ts](file:plugins/security/views/strings.ts) `tryAgain`). "Try again" stays in a few sentences that are not buttons ("Try again in a moment.").
- Some shell words are still literals in components rather than catalogues; the palette's have one, [paletteStrings.ts](file:shell/src/state/paletteStrings.ts). See [[UI guidelines › Text and i18n]].

## Checklist

- No internal name, id or wire value shown to the person.
- Every button is a verb naming its act; no bare OK or Yes.
- Every error says what happened and the next step.
- Terms match the [[Glossary]] and the neighbouring screens. Running a failed thing again is "Retry" (busy: "Retrying…"), never "Try again", in every new text.
- Agent-written card and question text uses the third person, never "you" or "I".
- Sentences short; no exclamation, blame or filler.
