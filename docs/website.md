<a id="pbrain-website"></a>

# BooCode website

[Public website](https://pbraincode.netlify.app/) · [Guide](https://pbraincode.netlify.app/docs)

The Netlify project keeps the name `pbraincode` so existing links still work. Publish only `website/`. The site is static and needs no build command. Production deployment is manual and independent of the private repositories.

## Local checks

Run `bin/check-brand` on an isolated desk with Node, Playwright and Chromium.
Set `CHROMIUM` to the browser executable to use a system installation. The
checks load both pages from the checkout under the site's content security
policy. Use `bin/check-brand --cards` to also refresh the share image and
wordmark from the homepage.

The testing section shows 26 laws across the two Bend files in `bin/test`.
Run the verdicts before updating the count, and keep the
[regression table](../proofs/README.md) in step with the named Rust cases. The four queue laws model one
countdown under the assumptions listed there.

In [Undo send](../website/index.html#undo-example), queue a follow-up
and press Escape twice. The text should stay editable while the original
reply finishes. The adjacent [six trials](../website/escape-draft.json)
used disposable provider processes on the desktop and in two terminals.
The animation illustrates that behavior. The [release checks](escape-checks.json)
record which builds ran the tests.

Open the Boo note with the handwritten label. Follow **Try an Action**,
edit a note and cycle through all three notes. The first edit should still
be there. The count must match the one in the learning diagram. In the workspace
tour, switch between the four views by keyboard and enlarge each screenshot.
Check the menu on a short screen, reduced motion, and the WebGL fallback.
The charts retain the measurements from builds made under the P3 Code name.

The [agent tree example](../website/index.html#phone-agents) uses
three captures of a simulator connected to the installed Linux gateway.
The site uses the family, folded and stopped images. The scenario kept a
sibling job running, checked its turn on the computer and reopened two
unsent drafts.

## Actions and the workspace

The editable release note counts words locally using the same Unicode whitespace rule as Rust. It makes no model request and does not transmit the text. This is a browser example. The [guide](../website/docs.html) walks through teaching the real word counter using project files.

The learning diagram shows how two checked observations become an Action. Switch views to inspect the rules for replacing the word counter. The routing diagram illustrates pBrainShell’s direct match, numbered shortlist and fallback to the agent. A learned Action can match its own phrase directly. It stays out of the selector’s list. The selector sees the request, short command labels and an instruction to return one number.

The **Selector** tab shows a separate [BooCode comparison](action-language.md#what-the-digit-costs). It counts input and output together, reports the median model request time and scores both correct choices and correct skips. The test uses an explicit menu and a local model in a disposable workspace. The desktop still asks the user to choose.

Five rows trace improvements to Actions, skills, instructions, the app and crash handling. Check [crash handling](crashes.md), [upstream reviews](upstream.md), [experiments](progress.md) and pBrainShell’s skill revisions before changing those descriptions.

The workspace lists the starting profiles in [accounts.rs](../src/accounts.rs) separately from providers that need a compatible command-line tool. A custom profile needs an installed client that accepts a prompt and returns a reply in a noninteractive session. The provider marks come from the dark variants in `desktop/providers`. OpenCode’s icon license and the typeface licenses ship alongside the assets.

## Measurements

Compare the programs within the same workload and group of runs. Use medians for timings, memory and tokens per solve unless the chart identifies a percentile. Divide KiB by 1,024 for MiB. Compare medians within each group when calculating ratios or percentage savings. The comparison table links directly to each tool’s chart and includes losses such as hax’s lower memory use.

- **Actions.** The pBrain checkout has the protocol in `docs/evaluation.md` and the trials in `docs/results/local-v2.jsonl` and `docs/results/offline-v2.jsonl`. Sum calls, tokens and verified outcomes across three runs of 240 requests each. Use the median of the three reported timings at each percentile. With Qwen, 419 requests replayed locally. Median latency fell to 2.26 ms while the 95th percentile rose from 652 to 857 ms. The 0.32 ms figure comes from the separate offline tool runs.
- **Tuning.** The Organize threads run used a local model. The [Hermes Agent experiment](https://github.com/interstellarninja/auto-hillclimb/blob/1da494de0621c10528195fbbfa1a4795b098dad3/docs/notes/preflight-1.md) replayed recorded Auto Hillclimb results in BooCode. Each chart separates the development tasks from the unseen tasks. Scores count checks passed. A direct coding comparison against Hermes Agent remains open.
- **Coding agents.** The pBrain checkout has three runs per harness in `docs/results/coding.tsv` and the C2 context comparison in `docs/results/shell.md`. The separate OpenCode comparison used pBrainShell’s `evals/run.sh` with a clean test home, one full run per harness and the same local Qwen server. The harness memory figures exclude model server memory. Divide uncached input plus output across all attempts by the number solved to get tokens per solve.
- **T3 Code 0.1.16.** Follow the [desktop input protocol](desktop-input.md). Choose all 40 pairs or either group of 20. Switch between median and 95th percentile. The [observations](../website/desktop-input.jsonl) supply all 72 plotted values. Rebuild the plot markup with `bin/input-results website/desktop-input.jsonl --verify --plots`. Timing includes screenshot checks. Compare their cost alongside typing.
- **E3 Code.** See [the two command search experiments](e3-terminal.md). The [original run](../website/e3-original.jsonl) and [repeat](../website/e3-terminal.jsonl) each include two warmup pairs. Exclude those from the chart, keep the initial loss visible and include the local server in E3's memory figures. Reproduce the markup with `bin/input-results website/e3-terminal.jsonl --terminal --updated --verify --plots`. Show three decimal places for the individual terminal interactions.
- **T3 Nightly.** Alternate which app starts first in each pair. After a warmup, time ten launches from starting the isolated process to the window appearing and then to seeing the empty workspace heading. Sample process tree proportional set size three seconds later. The T3 Code sample used the Nightly build named on the page.
- **Terminal.** Use two warmups then ten paired launches in a 132 by 38 pseudo-terminal. Time the first pane header or shell prompt, then a single character echo after an initial seven characters. Sample the same memory measure one second later. The terminal does not answer capability queries, which adds a wait for Herdr.
- **T1 Code.** The [terminal resource trials](terminal-resources.jsonl) measured launch to search and search echo over 30 warm launches per program. Five T1 Code launches needed a second Ctrl+K. The [startup notes](startup.md) cover the distinct first-content measurement and how to reproduce it.

The [December 12 Rust snapshot](desktop-phone-checks.json) recorded 332 tests with four additional cases passed separately. The test wall draws one square per passing case using the heading count. The 45 desktop renders on each computer and the repeat import are recorded alongside the test totals. Update the dated data, heading and accompanying prose together. Use aggregate results and synthetic screen fixtures so private conversations stay out of the site.

## Through Boo’s eye

Boo turns toward you as you scroll. The first stars appear inside his pupil.
Their trails reach all four edges of the view before fading to black as
the word counter scrolls in.
Try a note, scroll up through the turn, then return to the note. The text
and count should still be there.

[Boo’s model](../website/boo-model.js) builds the head, neck, breast, wings,
feathers, mandibles and eyes from cross sections and curved surfaces. The
cere and upper bill share one surface with shallow recesses for the nostrils.
The eye has a curved cornea, a raised lid and a second fold at the socket.
The portrait cameras register the pupils, catchlight, nostrils, bill and nape
against the [four source views](../website/images/boo.webp). Portrait colors
include the original shadows and feather detail. The studio is black.

[The renderer](../website/boo.js) projects the photographs onto the turning
mesh. The neck turns and tilts above the stationary shoulders. Cubic
interpolation keeps the angular velocity continuous when the pair of
reference cameras changes. The
[crown](../website/images/boo-crown.webp) and [iris](../website/images/boo-eye.webp)
share a projection centered on the pupil during the approach.

A worker builds the mesh while the portrait loads. WebGL 2 and the
[Canvas fallback](../website/boo-canvas.js) draw the eyes, bill and outer
feathers first so the depth buffer can reject hidden surfaces. Both use
the same close-up textures, projected at screen resolution with the
eye's angle and foreshortening. Once those textures cover the viewport,
the mesh stops drawing. If WebGL loses its context, the page replaces
the canvas and continues with software rendering.

The brand check compares every pixel in each of the four 627 by 627 reference
views in both renderers. It also checks the catchlight between views and the silhouette
with the studio hidden.
The angles between photographs, zoom and tilt have no pixel reference.
Watch the gap below the hook, the catchlight and the nape in both directions.
Use an HTTP origin for the model. A browser that blocks texture reads from disk
keeps the still portrait. Reduced motion also keeps the portrait.

[The camera](../website/flight.js) uses one scroll position for the head turn,
eye zoom, star trails and word counter. The lights use a fixed set of 3D
positions so scrolling back retraces the same flight. The brand check
samples the outer eight pixels on each edge in both directions.
Wheel notches ease across frames. The text and camera follow the same
fractional scroll position. Precise scrolling, touch, zoom gestures and
the editor keep native input. Check the change of direction at the middle
portrait and the first scroll back from the word counter. On a phone
the portrait eases into its sticky position below the header.

The leaf accent comes from the parrot mark. Gold highlights the word count and
the primary chart series. The comparison line uses lilac and a dashed stroke.
Keep the original colors in product screenshots.

## Assets

Run `assets/render-brand` with rsvg-convert and ImageMagick to produce the website, Rune, browser and launcher icons from `assets/boo.svg`. To refresh the desktop screenshot, build the release desktop, run its `--check-render` command in an empty directory and copy `panes-black.png` to `website/images/workspace.png`. The iPhone fixture is `remote/phone/conversation.png`. Inspect both for private content before replacing the examples.

## Boo portrait brief

Make one square 2 by 2 contact sheet for an interactive website animation. Four perfectly equal SQUARE cells with no outlines or dividers, no text, no watermark. The entire background is an absolutely pure solid black #000 studio void. Four consecutive head-turn frames of the exact SAME ultrarealistic living lilac-crowned Amazon parrot (Amazona finschi). The camera stays locked. The head center remains anchored in the center of each cell. The upright body always faces directly toward the camera with the identical shoulder position, size, light and coloring in all four frames. Only the head rotates to its right (the viewer's left). Start at top left with a symmetrical front facing photo, beak pointing straight at camera. Then at top right head turned 30 degrees toward the LEFT side of the image. Bottom left head turned 60 degrees toward the LEFT. Finally bottom right head turned 90 degrees to the LEFT, full side profile with beak pointing LEFT. Same dramatic studio lighting from top left. In each cell a tight head and shoulders portrait, full head fits comfortably with black space on all sides and above the crown. Lower chest fades gently into black. No perch. Show extremely tactile individual fine iridescent green feathers with dark scalloped edges, apple-green cheeks, a thin burgundy forehead band above the short hooked pale horn-colored beak, subtle pale lilac-blue crown and nape, golden amber iris around dark round pupil with crisp catchlight, a thin pale skin ring around eye. Species accurate, friendly and intelligent. Exquisite razor-sharp wildlife photography shot with an 85mm lens, natural detail to each soft feather barb. NOT a drawing or an illustration. Consistent scale and position. No shadows cast on black background, no gradients, no other objects.
