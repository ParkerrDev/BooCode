# Local Apple installation

The Mac and phone use the same pinned Rune revision as the Linux desktop.
The Mac installer uses OpenAir's deployment pattern of a private directory
under Dev and a temporary job in the developer's login session. This keeps
the signing identity and phone pairing on the Mac. A Mac with little free
space can use release binaries cross-compiled on strixy.

## Prepare on strixy

```sh
export CARGO_TARGET_DIR="$PWD/target/mac-build"
SDKROOT="$HOME/xcode-apple-sdk-src/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk" bin/mac-build
unset CARGO_TARGET_DIR
remote/phone/unsigned-ipa --release
bin/apple-stage mac
```

The last command takes an existing trusted SSH host alias. It copies only the two
packages, packaging helpers, terminal, host and plugin tests and checksums into a new private
directory on the paired machine. The name printed after verification is
relative to the Mac home directory. This transfer needs no access to Downloads.
For a Mac-only local build, run `bin/mac-build` in a checkout on Apple Silicon.

## Install on the Mac

In the verified directory, run `python3 check-mac` to rehearse an upgrade.
It signs and installs into a temporary home on the Mac, sets a preference,
upgrades, then injects a failed terminal check during another upgrade. It
checks the identity of the restored bundle, its signature, the CLI link,
the backup and the preference. The test also runs the native messaging
protocol and offline chat fixtures without starting a browser. The temporary
home is removed when the check ends.

In the verified staging directory, use `python3 apple-job mac` for a development
signature. For local use without a developer identity, use
`python3 apple-install mac-local`. This mode signs the Mac application ad hoc.
It will refuse to replace a certificate-signed app. Neither route notarizes
or publishes the build. The installer checks the signatures, moves the app
into Applications under the home directory, adds a CLI symlink under
`~/.local/bin` and registers the Brave native host if Brave is installed.
The extension still needs to be enabled in the desired browser profile.

Run `~/.local/bin/omarchycode tui` to start a terminal workspace, or open
pBrainCode in Applications. The installer uses disposable data to exercise
the CLI, a PTY, gateway help and Rune layout. The layout check runs the
installed program with `--check-ui` without creating a native window.
Run both GPU themes and the installed OpenAir runner from the verified
directory on a Mac with an OpenAir development checkout.

```sh
app="$HOME/Applications/pBrainCode.app/Contents"
"$app/MacOS/omarchycode-desktop" --check-render mac-render
export PATH="$HOME/Applications/OpenAir.app/Contents/MacOS:$PATH"
python3 check-openair "$HOME/.local/bin/omarchycode" "$HOME/Dev/openair-build/scripts/check-plugin" "$app/share/omarchycode/openair"
```

Choose a new output directory each time or omit it to check pixels in memory.
These commands create no window and use disposable local tasks and a test
plugin library. Test native window activation, input and display scaling separately.

The canonical Mac app is `~/Applications/pBrainCode.app`. The installer
keeps `~/Applications/OmarchyCode.app` as a link, checks both CLI names
and leaves the application identifiers and local database unchanged.
An upgrade saves the previous verified bundle under
`~/Library/Application Support/OmarchyCode/Backups`. A failed CLI, terminal
or layout check restores it. The installer leaves the workspace database in place.
To restore a build later, quit the app, keep the current bundle in a separate
location, move the desired `previous.bundle` back to `~/Applications/pBrainCode.app`
and verify with `codesign --verify --deep --strict ~/Applications/pBrainCode.app`.

## Install on a physical iPhone

Use the same login session and Xcode signing workflow as OpenAir.
From the verified directory on the Mac, run the following commands.

```sh
python3 apple-install check-xcode
python3 apple-job iphone-xcode
```

The first command packages the unsigned ARM64 app in an isolated build
directory and checks that the executable and all four icon files have the
same bytes as the inputs. Xcode's build sandbox gets five explicit inputs
and five corresponding outputs. The second command requires one paired
physical iPhone with Developer Mode enabled and an Apple Development identity
matched to a profile covering the certificate, device and bundle ID. Multiple
identities can coexist if the valid profile identifies one certificate.
Xcode selects a locally managed profile for the team. The installer verifies
the embedded profile, signed entitlements and app signature, installs the
app with Xcode's device tools and checks the phone's installed app list.

For a directly signed build, `python3 apple-job iphone` uses the same
preflight with the existing development profile and the system signing tool.
Neither command registers a device, updates the developer portal, changes
Keychain permissions, uploads a build or launches an app on the phone.

A job taking longer than six seconds prints a command with its unique label.
Use that exact command to collect the result and unload the temporary job.
The Mac may present its own signing authorization. The command cannot
authorize the key. The [phone checklist](../remote/README.md) covers the
separate simulator test and connection requirements.
