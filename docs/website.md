<a id="pbrain-website"></a>

# P3 Code website

[Public website](https://pbraincode.netlify.app/) · [Guide](https://pbraincode.netlify.app/docs)

The Netlify project keeps the name `pbraincode` so existing links still work. Publish only `website/`. The site is static and needs no build command. Production deployment is manual and independent of the private repositories.

## Local checks

The testing section shows 26 laws across the two Bend files in `bin/test`.
Run the verdicts before updating the count. `bin/check-website` checks
declarations, links and named Rust cases against the
[regression table](../proofs/README.md). The four queue laws model one
countdown under the assumptions listed there.

In [Undo send](../website/index.html#undo-example), queue a follow-up
and press Escape twice. The text should stay editable while the original
reply finishes. The adjacent [six trials](../website/escape-draft.json)
used disposable provider processes on the desktop and in two terminals.
The animation illustrates that behavior. The [release checks](escape-checks.json)
record which builds ran the tests.

Run `bin/check-website` with Python 3.10 or later and Node.js. It validates both pages, local assets and fragments, checks JavaScript syntax, recalculates the chart bars from [measurements.json](../website/measurements.json), [desktop input observations](../website/desktop-input.jsonl) and [terminal input observations](../website/e3-terminal.jsonl) and compares the test count to the recorded run. It works offline.

On Omarchy, run `bin/check-website-ui` with agent-ws, Chromium, Node.js and playwright-core installed. The script also recognizes the copy of playwright-core installed with the system Playwright CLI. Set `CHROMIUM` to use a different Chromium executable. The [browser check](../tests/website.cjs) opens a private desk, loads the local site with reduced motion and remote requests blocked, and checks for overflow from 320 to 1920 pixels. It exercises all six selections in each interactive comparison, the arrow keys and accessible labels. It also types into the word counter, verifies the learning diagram, scrolls through the four poses of Boo and exercises reduced motion. When WebGL is available it dispatches a context loss event and verifies the software renderer draws visible pixels. The command prints the directory with both screenshot sizes and closes the desk.

For a visual check, scroll through the portrait, follow **Try an Action**, change the note and follow the link to the learning diagram. The count should match in both places. Open the menu on a short screen. Use the arrow keys to move through chart choices. The tool names in the comparison table should open the corresponding measurements. Check the page with reduced motion and with WebGL disabled.

The [agent tree example](../website/index.html#phone-agents) uses
three captures of a simulator connected to the installed Linux gateway.
Run `P3_PHONE_SHOTS="$directory" python3 -B tests/phone_agents.py` with
an existing private output directory. The site uses the family, folded
and stopped images. The scenario keeps a sibling job running, checks
its turn on the computer and reopens two unsent drafts. The browser
check covers each image and its caption at three widths.

## Actions and the workspace

The editable release note counts words locally using the same Unicode whitespace rule as Rust. It makes no model request and does not transmit the text. This is a browser example. The [guide](../website/docs.html) walks through teaching the real word counter using project files.

The learning diagram shows how two checked observations become an Action. Switch views to inspect the rules for replacing the word counter. The routing diagram illustrates pBrainShell’s direct match, numbered shortlist and fallback to the agent. A learned Action can match its own phrase directly. It stays out of the selector’s list. The selector sees the request, short command labels and an instruction to return one number.

The **Selector** tab shows a separate [P3 Code comparison](action-language.md#what-the-digit-costs). It counts input and output together, reports the median model request time and scores both correct choices and correct skips. The test uses an explicit menu and a local model in a disposable workspace. The desktop still asks the user to choose.

Five rows trace improvements to Actions, skills, instructions, the app and crash handling. Check [crash handling](crashes.md), [upstream reviews](upstream.md), [experiments](progress.md) and pBrainShell’s skill revisions before changing those descriptions.

The workspace lists the starting profiles in [accounts.rs](../src/accounts.rs) separately from providers that need a compatible command-line tool. A custom profile needs an installed client that accepts a prompt and returns a reply in a noninteractive session. The provider marks come from the dark variants in `desktop/providers`. OpenCode’s icon license and the typeface licenses ship alongside the assets.

## Measurements

Compare the programs within the same workload and group of runs. Use medians for timings, memory and tokens per solve unless the chart identifies a percentile. Divide KiB by 1,024 for MiB. Compare medians within each group when calculating ratios or percentage savings. The comparison table links directly to each tool’s chart and includes losses such as hax’s lower memory use.

- **Actions.** The pBrain checkout has the protocol in `docs/evaluation.md` and the trials in `docs/results/local-v2.jsonl` and `docs/results/offline-v2.jsonl`. Sum calls, tokens and verified outcomes across three runs of 240 requests each. Use the median of the three reported timings at each percentile. With Qwen, 419 requests replayed locally. Median latency fell to 2.26 ms while the 95th percentile rose from 652 to 857 ms. The 0.32 ms figure comes from the separate offline tool runs.
- **Tuning.** The Organize threads run used a local model. The [Hermes Agent experiment](https://github.com/interstellarninja/auto-hillclimb/blob/1da494de0621c10528195fbbfa1a4795b098dad3/docs/notes/preflight-1.md) replayed recorded Auto Hillclimb results in P3 Code. Each chart separates the development tasks from the unseen tasks. Scores count checks passed. A direct coding comparison against Hermes Agent remains open.
- **Coding agents.** The pBrain checkout has three runs per harness in `docs/results/coding.tsv` and the C2 context comparison in `docs/results/shell.md`. The separate OpenCode comparison used pBrainShell’s `evals/run.sh` with a clean test home, one full run per harness and the same local Qwen server. The harness memory figures exclude model server memory. Divide uncached input plus output across all attempts by the number solved to get tokens per solve.
- **T3 Code 0.1.16.** Follow the [desktop input protocol](desktop-input.md). Choose all 40 pairs or either group of 20. Switch between median and 95th percentile. The [observations](../website/desktop-input.jsonl) supply all 72 plotted values. Rebuild the plot markup with `bin/input-results website/desktop-input.jsonl --verify --plots`. Timing includes screenshot checks. Compare their cost alongside typing.
- **E3 Code.** See [the two command search experiments](e3-terminal.md). The [original run](../website/e3-original.jsonl) and [repeat](../website/e3-terminal.jsonl) each include two warmup pairs. Exclude those from the chart, keep the initial loss visible and include the local server in E3's memory figures. Reproduce the markup with `bin/input-results website/e3-terminal.jsonl --terminal --updated --verify --plots`. Show three decimal places for the individual terminal interactions.
- **T3 Nightly.** Alternate which app starts first in each pair. After a warmup, time ten launches from starting the isolated process to the window appearing and then to seeing the empty workspace heading. Sample process tree proportional set size three seconds later. The T3 Code sample used the Nightly build named on the page.
- **Terminal.** Use two warmups then ten paired launches in a 132 by 38 pseudo-terminal. Time the first pane header or shell prompt, then a single character echo after an initial seven characters. Sample the same memory measure one second later. The terminal does not answer capability queries, which adds a wait for Herdr.
- **T1 Code.** The [terminal resource trials](terminal-resources.jsonl) measured launch to search and search echo over 30 warm launches per program. Five T1 Code launches needed a second Ctrl+K. The [startup notes](startup.md) cover the distinct first-content measurement and how to reproduce it.

The [December 12 Rust snapshot](desktop-phone-checks.json) recorded 332 tests with four additional cases passed separately. The test wall draws one square per passing case using the heading count. The 45 desktop renders on each computer and the repeat import are recorded alongside the test totals. Update the dated data, heading and accompanying prose together. Use aggregate results and synthetic screen fixtures so private conversations stay out of the site.

## Boo and the live brain

[The portrait](../website/images/boo.webp) is an original four-pose illustration of a lilac-crowned Amazon. The bird is a likeness of Boo based on the owner’s description. The pink scan is the P3 Code mark. Scrolling selects one square in the contact sheet at a time, showing Boo turning from profile toward the reader and back without stretching the image. The scan then expands beside the word counter. The four poses give the turn a stepped motion. Reduced motion keeps the still portrait. If the portrait cannot load, the scan takes its place.

The WebGL 2 renderer in [brain.js](../website/brain.js) uses the existing illustration for color, silhouette and fold depth. It samples up to 1.3 million points per frame and lowers the sampling budget on slower devices. Move the pointer to light nearby particles. Click, tap or press Enter on the focused brain to send a pulse.

Rendering pauses while the scan is hidden, outside the viewport or in a background tab. If WebGL 2 is unavailable, shader compilation fails or the graphics context is lost, a software renderer draws up to 230,000 points on a 2D canvas. The original image remains available if drawing fails.

## Assets

`assets/brain/build.py` writes `website/images/mark.png` and `website/images/icon.png` from the original illustration. To refresh the desktop screenshot, build the release desktop, run its `--check-render` command in an empty directory and copy `panes-black.png` to `website/images/workspace.png`. The iPhone fixture is `remote/phone/conversation.png`. Inspect both for private content before replacing the examples.

## Hero illustration brief

Use case: stylized-concept. Create a stunning standalone illustration asset, no typography. A single floating human brain rendered entirely as a luminous 3D scan of thousands of crisp rose pink point-cloud dots against absolute pure black #000000. Horizontal composition about 1.27:1. Show a recognizable anatomical left side view, forehead to left, brainstem descending toward the lower right, cerebellum at the lower right. Very slightly three quarter from above so we see just a sliver of the farther hemisphere. Sculptural and convincing depth, dramatically lit raised ridges, dark recessed furrows. The folds have strong readable sweeping forms. It's made from tiny precise pink light points that follow the curvature of every gyrus in thousands of fine flowing rows like a beautifully art-directed parametric particle sculpture or a technical scientific data visualization. Visible individual stippled points, subtle fine grain, rich raspberry pink in shadow, vibrant flamingo pink midtones, luminous pale blush pinprick highlights along the upper-left rim. High contrast, no solid fills. A light, sparse halo of a few stray pink particles close to the silhouette, like a very fine point cloud dispersing slightly at the edges. The brain is the only thing in the frame. Full brain centered with 6 percent clear black margin all around, all edges visible including tip of brainstem. Black background all the way out, no floor, no reflection, no shadow, no other elements. No lettering, text, watermarks, labels, lines, nodes, graph, network connections, wireframe triangles, border, grid, UI, flare, purple, blue or other colors.

## Boo portrait brief

Make one square 2 by 2 contact sheet for an interactive website animation. Four perfectly equal SQUARE cells with no outlines or dividers, no text, no watermark. The entire background is an absolutely pure solid black #000 studio void. Four consecutive head-turn frames of the exact SAME ultrarealistic living lilac-crowned Amazon parrot (Amazona finschi). The camera stays locked. The head center remains anchored in the center of each cell. The upright body always faces directly toward the camera with the identical shoulder position, size, light and coloring in all four frames. Only the head rotates to its right (the viewer's left). Start at top left with a symmetrical front facing photo, beak pointing straight at camera. Then at top right head turned 30 degrees toward the LEFT side of the image. Bottom left head turned 60 degrees toward the LEFT. Finally bottom right head turned 90 degrees to the LEFT, full side profile with beak pointing LEFT. Same dramatic studio lighting from top left. In each cell a tight head and shoulders portrait, full head fits comfortably with black space on all sides and above the crown. Lower chest fades gently into black. No perch. Show extremely tactile individual fine iridescent green feathers with dark scalloped edges, apple-green cheeks, a thin burgundy forehead band above the short hooked pale horn-colored beak, subtle pale lilac-blue crown and nape, golden amber iris around dark round pupil with crisp catchlight, a thin pale skin ring around eye. Species accurate, friendly and intelligent. Exquisite razor-sharp wildlife photography shot with an 85mm lens, natural detail to each soft feather barb. NOT a drawing or an illustration. Consistent scale and position. No shadows cast on black background, no gradients, no other objects.
