# Desktop and terminal comparison builds

On December 12 we resolved the requested names to the following projects.
The [manifest](comparison-builds.json) records GitHub release metadata,
source commits and the selected artifact hashes. The tags for published
builds resolve to the commits listed. For T3Libre and Phoenix we built Linux packages from source.
A release listing earns no timing result.

| ID | Project at pinned source | Selected version | Test on strixy |
| --- | --- | --- | --- |
| F2-2 | [E3-Code](https://github.com/ESHAYAT102/e3code/tree/b572d1ce3ca15e7968d91bf19089766fc07dc7d4) | Source | [Terminal search](e3-terminal.md) with T3 Code 0.1.16 |
| F2-4 | [T3.5 Code](https://github.com/OpenSource03/T3.5-code/tree/d441f19462478c047c56b0c1b87ab1afe09535e0) | [v0.0.45-t35.2](https://github.com/OpenSource03/T3.5-code/releases/tag/v0.0.45-t35.2) | [Repeated edits](composer-benchmarks.md) after the [loopback-only failure](t35-input.md). |
| F2-5 | [T3Libre](https://github.com/maria-rcks/t3libre/tree/28520576f0e48ec87f288dd26110c87c57112e76) | [0.0.33 local](#building-t3libre-on-linux) | [Repeated edits](composer-benchmarks.md) with the local Linux build. |
| F2-6 | [T3Kanban](https://github.com/what1f/t3kanban/tree/bdae6a89d5503392b67eb722a103d3648985297d) | [v0.1.2](https://github.com/what1f/t3kanban/releases/tag/v0.1.2) | [Repeated edits](composer-benchmarks.md) in a task description. |
| F2-7 | [Phoenix](https://github.com/goodbirdhq/phoenix/tree/7c3c43d614d1875c3894f642db77db16c874276a) | [v0.1.21](https://github.com/goodbirdhq/phoenix/releases/tag/v0.1.21) | [Linux packaging](#building-phoenix-on-linux) and [repeated edits](composer-benchmarks.md) with the local Linux build. |
| F2-8 | [T3 Code Copilot](https://github.com/zortos293/t3code-copilot/tree/482cf4813c71745b57f87fe3d58e17ab86181a1f) | [v0.1.32](https://github.com/zortos293/t3code-copilot/releases/tag/v0.1.32) | [Repeated edits](composer-benchmarks.md) in a new thread. |
| F2-9 | [Orca](https://github.com/stablyai/orca/tree/793dd75aa78902f328be633ec0dff17550b74cb3) | [v1.4.308](https://github.com/stablyai/orca/releases/tag/v1.4.308) | [Repeated edits](composer-benchmarks.md) with the published AppImage. |

We used the T3 terminal client for E3 Code based on its name and
[description](https://github.com/ESHAYAT102/e3code/blob/b572d1ce3ca15e7968d91bf19089766fc07dc7d4/README.md).
The brief supplied no URL for that name. We used the personal UI fork
for T3.5 Code, the project by what1f for T3Kanban and the Stably desktop
app for Orca. Match the user workflow before running each comparison.
For instance, the Orca server archive is separate from its desktop app.

## Building T3Libre on Linux

We used the exact [source commit](https://github.com/maria-rcks/t3libre/tree/28520576f0e48ec87f288dd26110c87c57112e76)
and a disposable build directory on strixy. The source checkout
used Node 24.13.1 and pnpm 11.10.0. We limited installation to
the desktop, server and packaging dependencies. The first dependency
install ended during Electron download. We reused the cached
dependencies offline, leaving the Electron download to the Linux
packager. The production build ran with no signing or publishing
credentials. Check that the tracked source tree stays clean.

```sh
git rev-parse HEAD
sha256sum pnpm-lock.yaml
pnpm --filter @t3tools/monorepo --filter @t3tools/desktop... --filter @t3tools/scripts... --filter t3... install --frozen-lockfile
pnpm run dist:desktop:linux --output-dir /work/output --keep-stage --verbose
git diff --exit-code HEAD
```

If Electron download stops, rerun the same dependency installation
with `ELECTRON_SKIP_BINARY_DOWNLOAD=1` and `--offline` after the
packages have been cached. Keep the normal Electron download during
packaging.

The source lockfile SHA-256 was
`0857586308d8e097364909cd328b90025b0189d8812473ff00c6e45202ca3bb1`.
The project runs a separate production install during packaging.
That generated a staging lockfile with SHA-256
`9468d3537f5360aed496a9b0dd82a27155000dac70c51776dfc92b56118da0ad`.
A later build can resolve different packages at this step.
The Electron 41.5.0 archive must match
`1d5364794dffe2493d74a9755d49ba37ecdfd3d19a8e2a38349cd9374adb19d4`.

## Other releases

For the two earlier references see [original T3](desktop-input.md) and
[T1 Code](startup.md). The comparison commands work offline with the
recorded observations.

## Building Phoenix on Linux

The [v0.1.21 release](https://github.com/goodbirdhq/phoenix/releases/tag/v0.1.21)
offered no Linux AppImage. The manifest keeps the upstream Mac download
separate from the local Linux build. Check out the listed commit in
an empty directory. Use Node 24.13.1 and pnpm 11.10.0, a Rust release
toolchain and the filtered frozen install above. Use the package
script with an empty output folder and keep its temporary stage.

The desktop package still declares 0.1.20. The first packaging pass
built the app and native helper, then pnpm reported an unused patch
during the separate production install. The generated manifest allows
a newer node-pty than the release patch targets. We pinned only the
generated manifest to the exact node-pty version from the checkout's
lockfile. The staged install still has to apply the upstream patch.

Use this wrapper named `vp` first on PATH during packaging. Mount the
checkout at `/source` and set TMPDIR to `/work/temporary`. The wrapper
delegates every other call to the checkout's own executable.

```bash
#!/bin/bash
set -eu
if [[ "$1" == "install" && "$PWD" == /work/temporary/t3code-desktop-linux-stage-*/app ]]; then
  node - <<'JS'
const fs = require('node:fs')
const pkg = JSON.parse(fs.readFileSync('package.json', 'utf8'))
if (pkg.dependencies['node-pty'] !== '^1.2.0-beta.15') throw new Error('Different PTY dependency')
pkg.dependencies['node-pty'] = '1.2.0-beta.15'
fs.writeFileSync('package.json', JSON.stringify(pkg))
console.log('Pinned stage node-pty to source lockfile version')
JS
fi
exec /source/node_modules/.bin/vp "$@"
```

Reuse the built output from the first pass and set the artifact
version to the release tag. Verify the checkout afterwards.

```sh
export PATH=/work:/source/node_modules/.bin:/work/tool/node_modules/.bin:/usr/bin
export TMPDIR=/work/temporary
node scripts/build-desktop-artifact.ts --platform linux --target AppImage --arch x64 --output-dir /work/output --keep-stage --verbose --build-version 0.1.21 --skip-build
git diff --exit-code HEAD
```

| Input | SHA-256 |
| --- | --- |
| Source pnpm-lock.yaml | `9c9b770653057cf902b1bc00625d8a4b6d56a72e897e2ee6e142e547c0d83afd` |
| Generated production pnpm-lock.yaml | `8f8df4e607fba2dc60264988298d8cccb5aecb925250dd3e80340a7345a8f7be` |
| Electron 44.4.2 Linux x64 archive | `ad71063e77da29a647f872b090478f9fa9ccffd67de7b2ae6315409cf1f13436` |

Production dependency resolution and packaging timestamps can change
the artifact hash. Keep the original result tied to its measured file.
