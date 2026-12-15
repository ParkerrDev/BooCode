# Local Apple installation

The Mac and phone use the same pinned Rune revision as the Linux desktop.
The Mac installer uses OpenAir's deployment pattern of a private directory
under Dev and a temporary job in the developer's login session. This keeps
the signing identity and phone pairing on the Mac. A Mac with little free
space can use release binaries cross-compiled on strixy.

## Update just the Mac from Omarchy

With the Apple Silicon Rust target and macOS SDK available, use the
existing Mac release cache and send only the desktop bundle, installer
and terminal check to the trusted Mac host.

```sh
bin/build-quiet mac
bin/apple-stage mac --mac-only
```

In the verified directory on the Mac, run
`python3 apple-install mac-local --smoke` for a local ad hoc signature.
The short check exercises terminal redraw and Unicode editing. The
signature, engine, command links, remote help, layout and rollback checks
still run. Omit `--smoke` to exercise the complete terminal script.
For an existing certificate-signed installation, use the development
signing procedure below.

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
protocol and offline chat fixtures without starting a browser. The signed
test bundle runs all 164 count requests and checks the 64-choice limit,
expired suggestions and concurrent replies in temporary projects.
The installer removes the temporary home when the check ends.

In the verified staging directory, use `python3 apple-job mac` for a development
signature. For local use without a developer identity, use
`python3 apple-install mac-local`. This mode signs the Mac application ad hoc.
It will refuse to replace a certificate-signed app. Neither route notarizes
or publishes the build. The installer checks the signatures, moves the app
into Applications under the home directory, adds a CLI symlink under
`~/.local/bin` and registers the Brave native host if Brave is installed.
The extension still needs to be enabled in the desired browser profile.

Run `~/.local/bin/boocode tui` to start a terminal workspace, or open
BooCode in Applications. The installer uses disposable data to exercise
the CLI, a PTY, gateway help and Rune layout. The layout check runs the
installed program with `--check-ui` without creating a native window.
Run both GPU themes and the installed OpenAir runner from the verified
directory on a Mac with an OpenAir development checkout.

```sh
app="$HOME/Applications/Tasto.app/Contents"
"$app/MacOS/omarchycode-desktop" --check-render mac-render
export PATH="$HOME/Applications/OpenAir.app/Contents/MacOS:$PATH"
python3 openair_launch.py "$HOME/.local/bin/p3code"
python3 check-openair "$HOME/.local/bin/tasto" "$HOME/Dev/openair-build/scripts/check-plugin" "$app/share/omarchycode/openair"
```

The OpenAir checks use temporary workspaces and plugin libraries. The
first races two launch requests against each one-time approval. The
second checks discovery, rejection of an altered package, launch, status
and cancellation through the installed runner. These checks leave the
paired host’s plugin policy unchanged.

Choose a new output directory each time or omit it to check pixels in memory.
These commands create no window and use disposable local tasks and a test
plugin library. Test native window activation, input and display scaling separately.

Open `~/Applications/BooCode.app`. This links to the existing bundle
location at `~/Applications/Tasto.app`. The installer keeps the P3 Code,
pBrainCode and OmarchyCode links. It checks `boocode`, `p3code`,
`tasto`, `pbraincode` and `omarchycode` against the same app
and preserves the bundle identifiers and workspace database.
An upgrade saves the previous verified bundle under
`~/Library/Application Support/OmarchyCode/Backups`. A failed CLI, terminal
or layout check restores it. The installer leaves the workspace database in place.
To restore a build later, quit the app, keep the current bundle in a separate
location, move the desired `previous.bundle` back to `~/Applications/Tasto.app`
and verify with `codesign --verify --deep --strict ~/Applications/Tasto.app`.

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
These local modes do not request developer portal updates.

When the owner has authorized Xcode to provision the app on an existing team,
run `python3 apple-job iphone-provision`. Only this mode passes
`-allowProvisioningUpdates`. Both Xcode modes require a unique team and
app prefix. Xcode may select another local development certificate for that
team. The installer verifies the actual signing certificate against the
local identities and the embedded profile before deployment. Direct signing
still requires a single matching identity. None of these commands changes
Keychain permissions, uploads a build or launches an app on the phone.

A job taking longer than six seconds prints a command with its unique label.
Use that exact command to collect the result and unload the temporary job.
The Mac may present its own signing authorization. The command cannot
authorize the key. The [phone checklist](../remote/README.md) covers the
separate simulator test and connection requirements.
