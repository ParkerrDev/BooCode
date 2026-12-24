# Share a tab with P3 Code

## Open a reviewed link

Run `p3code tool browser install brave` to register the native host after
installing the bundle. In `brave://extensions`, enable developer mode and
choose **Load unpacked** with the printed directory. If you already loaded
the extension, reload it after an update. Check for version 0.2.0.

1. On an HTTP or HTTPS page, press Ctrl+Shift+Y or click P3 Code. **ON**
   means local tools running as your user can read visible page content.
   The [suggested shortcut](https://developer.chrome.com/docs/extensions/reference/api/commands)
   uses Command on Mac. If it conflicts, choose one at `brave://extensions/shortcuts`.
2. Give the agent the `shared_tab` tool from `p3code tool browser mcp`.
   It can read a `snapshot` and request `follow` with the selected link ID.
   The terminal equivalents are `p3code tool browser snapshot` and
   `p3code tool browser follow LINK_ID`.
3. When the badge shows **?**, use the shortcut or icon again. Check the
   destination. Return denies by default. Tab then Return opens the link.
   Escape closes the popup and leaves the request pending until it times out.
4. Share the new page explicitly if you want the agent to check the result.
   A successful request ends access to the previous page. Click **Stop sharing**
   during review or use the shortcut again when **ON** to stop at any time.

| Agent result | What happened |
| --- | --- |
| `opened` | The browser requested the exact link. Loading, redirects and page contents still need checking. |
| `denied` | The user declined. Discard the ID and respect the decision. |
| `expired` | Nobody approved within 45 seconds. Discard the ID. |
| `changed` | The final document or link check failed or timed out. Sharing ended. |
| `stopped` | The user stopped sharing or the tab changed during review. A lost native port can also return a disconnect error. |

The earlier `click` command still returns `pending` immediately. A waiting
`follow` call can be cancelled before approval. Its popup then loses the
buttons. The same grant remains available for reading. An already approved
navigation cannot be undone by cancelling the call.

## Reproduce the December 13 checks

Run `integrations/check` for the native host and simulated document tests.
On Omarchy with Brave and agent-workspace installed, run
`python3 -B tests/browser_grant.py --model --expiry /tmp/p3-grant` with
a fresh output directory. The test opens its own desk and temporary
profile and serves three local pages. It records screenshots and
`result.json` and closes the desk. Omit `--model` for a scripted selection or
`--expiry` to skip the real 45-second wait. The model option sends only a
fixture prompt and three labels to the local model on port 8082.

The [installed results](browser-grant-checks.json) cover Brave on Omarchy
with Qwen and a test provider. The model chose the changelog for a question
about the latest release. The test used the keyboard to simulate review,
checked one visit and read the saved reply. A changed target, cancellation,
denial and expiry produced no visit. It also checked closing, restarting,
regranting, switching tabs and a client using a separate temporary home.
This last check covers separate socket paths. Processes running under the
same operating system user can reach that user's socket.

Both installed native hosts passed the same 11 tests. The Omarchy default
profile had no extension entry. macOS kept its profile preferences private.
Activation in everyday profiles, a Mac browser walkthrough and signed-in
account isolation remain open.

## Earlier Chromium check on strixy

Tested on Chromium 159.0.8154.58 with the release browser bundle from
`00ad99a` installed under the local share directory. Run the grant tests in
`integrations/check` first. For a real browser, use an isolated agent desk
and temporary profile. The following setup creates a page with one local link.

```sh
fixture=$(mktemp -d)
app="$HOME/.local/bin/tasto"
ext="$HOME/.local/share/omarchycode/integrations/browser/extension"
mkdir "$fixture/site"
echo '<title>Tasto fixture</title><h1>Release notes</h1><a href="/done.html">Read the changelog</a>' >"$fixture/site/index.html"
echo '<title>Changelog</title><h1>Navigation approved</h1>' >"$fixture/site/done.html"
python3 -m http.server 27846 --bind 127.0.0.1 -d "$fixture/site" &
server=$!
HOME="$fixture" "$app" tool browser install chromium
desk=$(agent-ws new oc-tabs)
agent-ws run --desk "$desk" env HOME="$fixture" XDG_CONFIG_HOME="$fixture/.config" XDG_CACHE_HOME="$fixture/.cache" chromium --user-data-dir="$fixture/.config/chromium" --ozone-platform=wayland --no-first-run --no-default-browser-check --disable-background-networking --load-extension="$ext" http://127.0.0.1:27846/
```

Use `agent-ws shot`, `agent-ws mouse` and `agent-ws key` on that desk for input.
Run all browser commands with `HOME="$fixture" "$app" tool browser` as the prefix.

1. Verify that `snapshot` fails before sharing. In Extensions, pin Tasto
   and click it. Check the ON badge. Verify the title, heading and link label.
2. Request `click ID` using the opaque ID returned by the snapshot.
   Choose Deny in the extension. Confirm the page remains and replaying the
   same ID fails. Read again and request the new ID. Approve Open link.
   Verify the Changelog tab title and refusal of further reads.
3. Grant the new page and open the first URL in another tab. The snapshot
   must still show Changelog. Explicitly granting the second tab must switch
   the snapshot to the fixture. Closing it must revoke access entirely.
4. Grant the remaining tab. Close Chromium and reopen the temporary profile.
   Verify that a snapshot fails until explicitly granted again. Click the
   extension again and verify manual revocation.

All four checks passed on December 11. The check covers a disposable Chromium
profile. It leaves activation in the user's Brave profiles unverified.
Close the test browser, run `agent-ws close "$desk"` and stop only the test
server with `kill "$server"`.
