# Asagiri releases

The [release page](https://github.com/AndreKurait/asagiri/releases) lists Asagiri
builds. `.github/workflows/release.yml` publishes them automatically.
Historical Kiri notes in `docs/releases/` remain attributed to Kiri; the shared
Asagiri release notes are in `docs/releases/asagiri.md`.

## Automatic prereleases

Every main build whose Platform builds, UI tests, Security, Speed,
CodeQL and Engine comparison workflows succeed can publish one immutable prerelease. All gates
must refer to the exact source commit. Forks, PR runs, other branches, failed
checks, and missing checks cannot publish.

The version is `RELEASE_VERSION-dev.N`, where `N` is the Release workflow run
number, for example `0.1.0-dev.42`. Packaging starts on a main push alongside
CI; the final publication job checks CI for that exact source commit. Rerunning
a failed workflow preserves its version and skips an already published release.
`workflow_dispatch` on main can start a new release attempt.

If packaging finishes before a source check leaves the runner queue, the
publication gate can time out. The Resume release publication workflow responds
to completed source checks and failed Release runs. Once every required check
passes for that source, it retries only a publication job that failed at the CI
gate. Successful packages and the original version are retained. Recovery runs
from the trusted default branch, requires the source in main's history, and
stops after three release attempts. That workflow does not retry package,
integrity, upload, or cancellation failures.

The Recover hosted Mac runners workflow handles one specific cancellation:
GitHub confirms that a Mac job never acquired a hosted runner because of
capacity constraints. It retries only that job and its dependents, retains
successful jobs, and stops after three total attempts. It checks the exact
attempt, source ancestry and provider annotations using trusted default-branch
code. Manual cancellations, jobs that started running, real build failures,
and ambiguous diagnostics still require investigation. Both macOS package jobs use
the Apple silicon `macos-26` image: the Intel app is cross-compiled there and
its unit tests run under Rosetta 2.

The pipeline builds Linux packages, static engines and AppImages on native
x86_64 and arm64 runners; macOS apps and DMGs on Apple Silicon and Intel; and Windows
x86_64 and arm64 installers and ZIP bundles. It runs release-version unit
tests, Linux live tests, Linux package installation/removal, app signature and
DMG verification, and MSI installation/removal on x86_64 and Arm Windows
runners without starting WSL. Windows Arm packages are cross-built and then
installed on a GitHub-hosted Windows Arm runner. Installer logs are retained
for both architectures. Native VM and WSL runtime checks remain separate;
see the platform limits in the release notes.

The AppImages include the GTK window and pinned runtime source archives.
Their checks cover extracted binary hashes, CLI execution without FUSE,
desktop metadata, library resolution and a GTK window under a private X
server. Both architecture assets are required before publication. Older source
releases retain their original package contract during publication recovery.
See [AppImage packaging](packaging/README.md#linux-appimage) for host requirements
and the limits of the headless check.

Publication is the last step: require the complete asset set, validate feed
versions and hashes, write `SHA256SUMS` and `release-manifest.json`, attest the
artifacts, upload to a draft, compare GitHub's asset digests with the local
files, and only then publish. A failure leaves the release unpublished.
Published releases and assets are never overwritten. Prereleases do not
replace the stable release selected by GitHub's `latest` link.
The SLSA provenance records both the package source commit and the workflow
commit, including when main advances while an earlier checked build is packaging.
It also records GitHub's repository and owner IDs and requires a GitHub-hosted
runner, as required by GitHub's workflow provenance format.
Package provenance identifies the producing workflow run and the attempt at
which its complete artifact set was selected. That set can include successful
jobs retained from earlier attempts; it does not attribute every package to
one build attempt. Recovery from another run retains the verified selection
attempt from that run. The publisher's own invocation identifies its exact
run and attempt separately.

## Stable releases

Update the notes and, when preparing the next release series, `RELEASE_VERSION`
on main. After its checks pass, create a signed version tag in a checkout of
this repository:

```sh
git tag -s v0.1.0 -m 'Asagiri 0.1.0'
git push https://github.com/AndreKurait/asagiri.git v0.1.0
```

Tags must be `vMAJOR.MINOR.PATCH` and point to a commit in main's history.
The same checks, package builds, and upload verification apply. The workflow
sets the version in Cargo.toml and the workspace's lockfile entries only in
its checkout; source checkouts continue to report `0.0.0`.

macOS apps are ad hoc signed, without Apple notarization; Windows installers
are not Authenticode signed. Checksums and GitHub build provenance accompany
both channels. Intel packages include a source-built static QEMU emulator and
its target dependency licenses. Every release also distributes the matching
`asagiri-qemu-source.tar.xz` with the full corresponding source and build recipe.
The Linux ARM64 probe and read-only bundle checks run in CI; native Intel Mac
VM execution remains a separate hardware check.

Regenerate branding and demos when they change, and third-party notices when
dependencies change. The guest kernel's complete corresponding source is an
asset of every release.

`ASAGIRI_RELEASE_BASE` can select a release artifact location. The package
builder defaults to this repository's versioned GitHub release path.
`ASAGIRI_UPDATE_URL` must be set explicitly to use an update feed. Updater
checks preserve the app/MSI identity and target architecture.

## Installation distribution

The Website workflow runs after a successful Release workflow as well as
main pushes. It verifies the public release manifests and GitHub provenance,
refreshes direct download links, signs RPM headers with the dedicated
`ASAGIRI_RPM_SIGNING_KEY`, and publishes DNF repositories through Pages.
Website deployment runs independently of release publication.

The recommended channel selects stable when available and otherwise the
newest prerelease by version. `preview` always selects the newest tested main
build; `stable` remains unavailable until a stable version is published.
Older builds finishing late cannot downgrade a channel.

The `AndreKurait/homebrew-asagiri` tap contains the macOS cask with explicit
checksums for both architectures. Its own Actions workflow checks for new
releases every 15 minutes and on demand, then creates a GitHub-signed update
commit. It uses its own repository token, with no shared personal token.
Schedules may be delayed by GitHub runner availability.

See [installation](docs/install.md) for the user-facing commands and
[RPM verification](packaging/keys/README.md) for signing details.
