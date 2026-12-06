What the music/piano plugin (`C:\projects\music`, an AIDE plugin to port to Papote) needs that Papote does not have, for whoever extends the lib, the shell or the core. It is the music half of the audit in [[UI lib gaps]]; what other plugins need as well stays there.

**Audited 2026-12-06.** The plugin cannot be built in Papote today: plugin views run in a worker with no DOM, canvas, audio, MIDI or clipboard, so everything below must be a lib component animated by the shell, or a shell/core service. Items marked **(guess)** were inferred, not confirmed in the code. File references come from the audit and were not all re-checked; line numbers drift. Same rule as the gaps page: **every UI component lives in the lib, and a family is added whole.** See [[Plugin SDK]] for the SDK.

## Instruments and playback
From `C:\projects\music` (`player/*.js`). These must be lib components animated by the shell.

| Family | What it needs | Seen in |
|---|---|---|
| Piano keyboard | Lit keys, hand colours, key labels, finger numbers, separate key-down and key-up events | `app.js`, `live.js` (canvas); `ear.js` (18-key strip); `input.js` |
| Falling notes / piano roll | Playhead, animated by the shell at 60 fps (worker messages are too slow), HUD overlay | |
| Staff/score | Grand staff, key/time signatures, beams, triplets, live cursor | `staff.js` |
| Fingering | Hand marks including substitution "4-3"; pedal lane | `fingers.js` |
| Transport | Play/pause, seek bar with markers and A–B loops, scrub overview, tempo, volume, count-in, time as mm:ss and bar:beat | `marks.js`, `#pins`, `#scrub-canvas` |
| Other instruments | Guitar fretboard, drum pads, waveform (guess, family) | |

Microphone/pitch detection is not used.

## Shell and core
- An audio service: sampled piano with velocity layers and sustain, synth, scheduling on the audio clock, metronome with accents, subdivisions and count-in.
- Serving sample files from the plugin folder (`assets.rs` serves manifest images only).
- Web MIDI in/out behind a permission.
- The computer keyboard as a piano with key-up (the `keys` prop sends named keys only, no up/down).
- A "start prepared conversation" action from a view (only `shell.menu` prompts today).
- Read access to a picked file outside the workspace (guess).
- A LAN HTTPS server with token and QR code (guess): likely impossible from wasm, possible from a native backend.
- View preferences persisted (guess, small): localStorage today; could go through `${data}`.

## Also needs, from UI lib gaps
Shared with other plugins, so specified on [[UI lib gaps]]:
- Charts (line, area, bar, sparkline, axes, legend; `training-ui.js` `spark()`/`chart()`, `plugin.js` `AnalysisView`/`ProgressView`): [[UI lib gaps#Charts]].
- Slider, range slider and number field (seek, volume, `pe-early`/`pe-late`, `metro-fade-bars`): [[UI lib gaps#Forms]].
- Copy button and clipboard write from a view: [[UI lib gaps#Copy]] and [[UI lib gaps#Shell and core]].

## Status
**Audit only, 2026-12-06.** Nothing in this page is built; each item is a gap in the code as audited.
