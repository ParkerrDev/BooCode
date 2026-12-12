# Granted tab test on strixy

Tested on Chromium 159.0.8154.58 with the release browser bundle from
`00ad99a` installed under the local share directory. Run the grant tests in
`integrations/check` first. For a real browser, use an isolated agent desk
and temporary profile. The following setup creates a page with one local link.

```sh
fixture=$(mktemp -d)
app="$HOME/.local/bin/omarchycode"
ext="$HOME/.local/share/omarchycode/integrations/browser/extension"
mkdir "$fixture/site"
echo '<title>OmarchyCode fixture</title><h1>Release notes</h1><a href="/done.html">Read the changelog</a>' >"$fixture/site/index.html"
echo '<title>Changelog</title><h1>Navigation approved</h1>' >"$fixture/site/done.html"
python3 -m http.server 27846 --bind 127.0.0.1 -d "$fixture/site" &
server=$!
HOME="$fixture" "$app" tool browser install chromium
desk=$(agent-ws new oc-tabs)
agent-ws run --desk "$desk" env HOME="$fixture" XDG_CONFIG_HOME="$fixture/.config" XDG_CACHE_HOME="$fixture/.cache" chromium --user-data-dir="$fixture/.config/chromium" --ozone-platform=wayland --no-first-run --no-default-browser-check --disable-background-networking --load-extension="$ext" http://127.0.0.1:27846/
```

Use `agent-ws shot`, `agent-ws mouse` and `agent-ws key` on that desk for input.
Run all browser commands with `HOME="$fixture" "$app" tool browser` as the prefix.

1. Verify that `snapshot` fails before sharing. In Extensions, pin OmarchyCode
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
