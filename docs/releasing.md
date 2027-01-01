# Release artifacts and verification

## WinGet delivery

After publishing qualified Windows assets, the release workflow dispatches
`winget.yml` for that tag. The WinGet workflow verifies the published executable,
generates its portable manifest, and checks validation, installation, authenticated
loopback operation and removal on Windows. With submission enabled it uses
Komac to submit the version, then completes and reads back the PR description.

Only the latest stable application release can submit or update a WinGet PR.
While a previous version awaits review, leave its PR and branch intact.
The job summary links to that submission. After Microsoft accepts it, dispatch
the latest stable tag with submission enabled to catch up. A new release can
also do this. Cleanup runs after submission and requires the selected version
in the upstream manifest repository before retiring older submissions.

GitHub read failures receive bounded retries for transient errors. After a
Komac failure, inspect the reported branch or PR before retrying. If the
description changes during preparation, the job rebuilds it from the fresh
text. A changed commit or repeated conflict requires inspection.

The [WinGet workflow](../.github/workflows/winget.yml) provides a preparation-only
route and a separate submission action. Its inputs and environment declarations
are the source for current options and credential requirements. Preparation does
not use the fork credential. Synchronization does not force or overwrite a
divergent fork. Retries reuse a matching open PR and preserve manual description
edits. The CLA checkbox reflects Microsoft's official check and never signs an
agreement. Microsoft controls catalog admission.

The [Release workflow](../.github/workflows/release.yml) builds the archives, native packages and verification files described here. Distribution channels become available when their first release is published. See [Installing udpstp](guides/installing-udpstp.md) for availability and installation instructions.

## Check published channels

The [distribution alert workflow](../.github/workflows/distribution-alerts.yml)
assigns a GitHub issue to the maintainer and mentions them when a delivery
workflow fails, times out or is cancelled. Open the linked attempt to see
which jobs ran. Check the [Homebrew tap](https://github.com/pederbe/homebrew-tap/issues)
for alerts from its separate updater. Pending WinGet moderation alone does
not trigger an alert.

Run [Distribution checks](../.github/workflows/distribution.yml) manually after
publication or inspect its daily run. The job compares the latest release with
public downloads, installers, package indexes, the Homebrew tap, Cargo and
container provenance. The summary distinguishes WinGet review from a merged
manifest. After acceptance a Windows job checks the public WinGet source. To verify locally, run
`winget show --id pederbe.udpstp --exact --source winget` on Windows.

Scheduled checks allow the previous Homebrew release while the daily
[tap updater](https://github.com/pederbe/homebrew-tap/actions/workflows/update-udpstp.yml)
is pending. They verify its four archive hashes and report the pending update
in the summary. They require the latest formula once an updater run created
after publication finishes or the release is 36 hours old, whichever comes
first. Manual checks always require the latest formula.

If a check fails, inspect the corresponding publication job and verify the
latest tag before retrying that channel. Run the checks again after it catches
up. These read-only checks do not publish or install packages.

## Release process

[Release-plz](https://release-plz.dev) prepares Cargo versions and dated changelog
entries from merged pull request titles, including relevant changes outside the
Cargo packages. Migration instructions belong in the pull request's Solution
section. The [release workflow](../.github/workflows/release-plz.yml) owns the
schedule, release selection and refresh behavior. Required CI checks gate its
release pull request.

After the squash merge, release-plz tags the merge commit, creates a draft with
the dated notes and dispatches Release on that tag. Release retains the verified
crate and binary assets for 30 days. It attaches the assets to the draft, then
checks the downloads, attestations and installed packages on each platform.
Only then can Cargo publish. Its credential provider checks the checksum of the
archive about to be sent. Release verifies crates.io acceptance before making
the same draft public, starting container and signed package delivery.

Published notes are already on `main` before tagging, and stay under their dated version heading. Keep `## [Unreleased]` empty. Release-plz manages the application version. Previously published component packages remain available, but receive no new releases. Test helpers, benchmarks, fuzzing and `xtask` are not released. Fuzz targets include application source directly, so their lockfile has no application package version to refresh during releases.

### Recovery

Check the tag's full commit ID, Release run, draft and crates.io metadata together.
Never move a tag, overwrite an asset or rebuild a published release.

- **Missing dispatch.** If the tag exists, release-plz skips it on retry. Verify
  the tag against the squash commit and the empty draft against its changelog.
  If draft creation failed, restore only the missing draft with the exact title
  `udpstp vVERSION` and dated section body. Only when no run exists, dispatch
  Release on the tag with the full merge commit as `source_sha`.
- **Interrupted delivery.** Inspect the retained candidate and the draft ID,
  title, notes and asset digests. Rerun failed jobs in the original run.
  Staging fills missing files. For an empty `starter` asset, stop uploads and
  verify its ID, state, zero size and expected name on that unpublished draft.
  After maintainer approval remove only that placeholder, then retry staging.
  Stop for a replacement, conflict, missing qualified file or expired evidence.
- **Accepted crate.** A retry checks the non-yanked registry checksum and
  source before publishing the draft. Wait for an uncertain result to resolve.
  Once GitHub is public, retry only the failed channel, including a missed
  WinGet dispatch. Published releases are immutable.
- **Source fix.** Leave the failed tag and draft intact. After merging the fix,
  prepare a higher version on `release-plz-recovery-VERSION` with
  `release-plz set-version udpstp@VERSION`. Use the dated section from
  `printf 'UDPSTP_REPOSITORY_CHANGELOG VERSION YYYY-MM-DD PREVIOUS\n' | bash scripts/changelog.sh`
  with the previous successful version, omitting the leading `v`. Keep one
  empty Unreleased heading and the published history. Replace any abandoned
  unpublished section with the cumulative notes. Check the lockfile and submit
  `chore: release vVERSION` for the usual CI and squash merge. Automatic
  refresh leaves this recovery PR alone.

## What a release contains

| Artifact | Contents and build |
|---|---|
| `udpstp-<tag>-x86_64-unknown-linux-gnu.tar.gz`, `…-aarch64-unknown-linux-gnu.tar.gz` | Linux builds targeting glibc 2.28 |
| `udpstp-<tag>-x86_64-unknown-linux-musl.tar.gz`, `…-aarch64-unknown-linux-musl.tar.gz`, `…-armv7-unknown-linux-musleabihf.tar.gz` | Static Linux builds for systems including Alpine and embedded Linux. The armv7 binary is cross-compiled without execution in the release workflow |
| `udpstp-<tag>-x86_64-pc-windows-msvc.zip` | Windows binary with its C runtime linked statically |
| `udpstp.exe` | The same Windows binary without an archive |
| `udpstp-<tag>-aarch64-apple-darwin.tar.gz`, `…-x86_64-apple-darwin.tar.gz` | macOS builds |
| `udpstp_<version>-1_amd64.deb`, `…_arm64.deb`, `udpstp-<version>-1.x86_64.rpm`, `….aarch64.rpm` | Linux packages installing the binary under `/usr/bin`, documentation, licences and a systemd unit. Installation does not enable the service |
| `udpstp-x86_64.pkg.tar.zst` | Arch Linux package using the qualified release executable, documentation, licences and disabled systemd unit |
| `udpstp-bin.PKGBUILD`, `udpstp-bin.SRCINFO` | Binary package recipe and metadata with the release version and source checksums |
| `udpstp-<tag>.cdx.json` | Rust binary dependency inventory in CycloneDX 1.5 |
| `udpstp.rb` | Homebrew formula rendered from the archive hashes for a full release |
| `SHA256SUMS` | SHA-256 hashes of the archives, packages, plain exe, dependency inventory and Homebrew formula |
| Build provenance | Signed attestations for attached files, including `SHA256SUMS` and the dependency inventory |
| SBOM attestations | Dependency inventory associated with the archives, native packages and plain exe |

`<tag>` includes the `v` prefix, such as `v0.1.0`. `<version>` omits it.

Each archive contains the binary, README, changelog, licence files and third-party notices under a directory named like the archive. The notices cover the binary's Rust dependencies and standard library. The [install scripts](../install/install.sh) and [`cargo-binstall` metadata](../Cargo.toml) consume these names, layouts and checksum format.

The software bill of materials (SBOM) includes Rust dependencies for all targets, including conditional Windows and macOS dependencies. It is a union, so a particular binary does not use every listed dependency. It does not inventory the container's Debian runtime or provide separate inventories per platform. Provenance and dependency inventory attestations answer different questions.

The workflow and [toolchain file](../rust-toolchain.toml) record build tool versions. Hosted runner images and bundled compilers can change, so those pins do not establish bit-for-bit reproducibility.

## Arch Linux packages

The Release workflow renders the [binary recipe](../contrib/aur/udpstp-bin/PKGBUILD)
with archive checksums and the systemd unit from the tagged source, then builds it
with `makepkg` in the official Arch Linux image. It preserves the published
executable bytes and checks installation, file integrity and removal.

Before publication, the existing qualification workflow downloads the package,
checks its checksum and provenance, and exercises the installed binary with
authenticated Tests. Removal preserves existing configuration. The package joins
the other native packages in build provenance and binary inventory attestations.

The release package targets Arch Linux's x86_64 platform. The recipe retains its
aarch64 inputs for Arch Linux ARM, which needs separate qualification before a
package is advertised. Publishing a native package does not require an AUR
account. AUR catalog submission remains separate.

## Verify a download

Download the assets and `SHA256SUMS` from the same [GitHub release](https://github.com/pederbe/udpstp/releases). On Linux, run this from the download directory:

```sh
sha256sum -c SHA256SUMS
```

On macOS use `shasum -a 256 -c SHA256SUMS`. On Windows compare the listed hashes with `Get-FileHash -Algorithm SHA256`. Download every file listed in `SHA256SUMS` when checking the complete manifest.

A matching checksum detects a damaged or changed download. To verify its build source as well, use GitHub CLI 2.97.0 or later. Replace the tag, full source commit and filename below with those from the intended release:

```sh
gh attestation verify FILE --repo pederbe/udpstp \
    --signer-workflow pederbe/udpstp/.github/workflows/release.yml \
    --source-ref refs/tags/v0.1.0 --source-digest FULL_SOURCE_COMMIT
```

For an archive, native package or plain exe, verify the SBOM association separately with the same command and `--predicate-type https://cyclonedx.org/bom`. See the [GitHub CLI verification reference](https://cli.github.com/manual/gh_attestation_verify) for output and options.

## Containers and package repositories

The [container workflow](../.github/workflows/release-container.yml) uses the released Linux binaries in a [digest-pinned runtime image](../contrib/container/Release.Containerfile). It verifies the archive checksums and provenance before building. Native platform checks exercise authenticated Tests and shutdown behavior. Container provenance identifies `release-container.yml` as its signer workflow.

New container releases publish only `ghcr.io/pederbe/udpstp:latest`. Pre-releases still run qualification, without publishing an image. A stable release is pushed by digest and attested before `:latest` advances. The workflow checks that the release is still GitHub's latest release before moving the tag. Previously published version tags remain available.

For a published container, verify the immutable image digest rather than a mutable tag:

```sh
gh attestation verify oci://ghcr.io/pederbe/udpstp@sha256:IMAGE_DIGEST \
    --repo pederbe/udpstp \
    --signer-workflow pederbe/udpstp/.github/workflows/release-container.yml \
    --source-ref refs/tags/v0.1.0 --source-digest FULL_SOURCE_COMMIT
```

The [signed apt and dnf repository](../contrib/package-repository/README.md) distributes the release packages without recompiling them. Its current indexes list only the latest release. Older package files, apt By-Hash indexes and signed dnf snapshots stay available for downloads already in progress. Upgrade tests install an older package file directly, then upgrade through the current index.

A manual package-repository run always selects GitHub's latest release. A delayed release event for an older version is refused. The workflow checks the latest release again before publishing, so an old retry cannot replace the current index. This replaces the manual `tag` input. [ADR 0017](adr/0017-latest-only-distribution.md) records the distribution policy.

Homebrew uses the release archives. Cargo, cargo-binstall and other package-manager sources are described in the [installation guide](guides/installing-udpstp.md). Catalog admission and availability are specific to each channel.
