# Releases

The [release workflow](../.github/workflows/release.yml) builds locked release
binaries with Rust 1.95 (Flatpak builds use its Rust SDK extension). Portable archives contain the application executable;
native installers and Linux bundles also contain their desktop integration and
runtime/package metadata. macOS keeps its Apple Silicon DMG and a ZIP of that
same signed app bundle for in-app updates.
These artifacts use `--no-default-features --features standard`: every optional part
is in (the self-updater, the assistant, the live feeds and, since v0.5.0, the GPU globe
renderer, a beta that checks itself against the CPU renderer on each adapter and falls
back to it).

Each native build restores Cargo dependency caches through `Swatinem/rust-cache@v2`
after installing Rust. Release cache keys include the target architecture and stay
separate from development checks. An initial run still compiles dependencies;
compatible later runs can reuse them. Caching does not reuse previously published
application binaries: every release still builds and packages its tagged source.

| Platform | Release files (prefix `globecraft-0.8.2-`) |
| --- | --- |
| Linux x86-64 | `linux-x64.tar.gz`, `linux-x64.deb`, `linux-x64.rpm`, `linux-x64.AppImage`, `linux-x64.AppImage.zsync`, `linux-x64.flatpak`, `linux-x64.snap` |
| Linux ARM64 | `linux-arm64.tar.gz`, `linux-arm64.deb`, `linux-arm64.rpm`, `linux-arm64.AppImage`, `linux-arm64.AppImage.zsync`, `linux-arm64.flatpak`, `linux-arm64.snap` |
| Windows x86-64 | `windows-x64-portable.zip`, `windows-x64.msi`, `windows-x64.exe` |
| Windows ARM64 | `windows-arm64-portable.zip`, `windows-arm64.msi` |
| FreeBSD x86-64 | `freebsd-x64.tar.gz` |
| macOS Apple Silicon (ARM64) | `macos-arm64.dmg` containing `GlobeCraft.app`; `macos-arm64-update.zip` for the updater |
| Android ARM64 (Android 11 or later) | `android-arm64.apk` |

One `SHA256SUMS.txt` lists all 23 release assets, including AppImage zsync metadata.
Publication first verifies the exact asset set and every checksum; a missing format
or unexpected build file prevents publication. Preview artifacts retain
individual `.sha256` files; publication verifies and consolidates them.
GitHub also provides its standard source-code archives. Linux builds run
on Ubuntu 22.04, targeting glibc 2.35 or newer. Portable Linux archives require
GTK 3, libudev and a working graphics driver. AppImage bundles include GTK libraries and
resources through linuxdeploy's GTK plugin, but never Wayland, xkbcommon or the
GL/EGL/Vulkan/DRM stack (`excludedLibs` in `packaging/cargo-packager.json`): those
must match the system's graphics drivers, and bundled copies from Ubuntu 22.04 crashed
the app on newer distributions (issue #1). linuxdeploy's GTK plugin deploys them anyway
in its own pass, so `package_linux.py` extracts each AppImage, removes them, repacks it
with appimagetool 1.9.0 (`APPIMAGETOOL`, installed by the release workflow) and the same
update information, then lists the libraries inside and fails if one of these remains. FreeBSD builds run in a FreeBSD 14.5
VM and require GTK 3, libxkbcommon, libudev-devd, libinotify and a working graphics driver at runtime.
macOS bundles target macOS 11 or newer and are ad-hoc signed, without a
Developer ID certificate or notarization. The ARM64 build packages `GlobeCraft.app`
directly into a DMG. Packaging verifies its ARM64 Mach-O header, embeds the padded
macOS icon, then signs and verifies the assembled app. Ad-hoc signing does not
establish a trusted publisher or remove Gatekeeper prompts.
Windows/Linux/FreeBSD portable archives contain just the executable at their root. The
user-visible application name is **GlobeCraft**; the executable, package file names and
command remain `globecraft`. The macOS bundle metadata sets both `CFBundleName` and
`CFBundleDisplayName` to `GlobeCraft`, while the bundle keeps its `Contents/MacOS/globecraft`
executable so the updater and packaging helpers continue to find it. On macOS,
open the DMG and drag GlobeCraft along the arrow onto the Applications shortcut.
The window opens in icon view with the app on the left and Applications on the
right. Only those two items are visible; Finder layout/background metadata stays
hidden. There are no bundled
READMEs, agent rules, contributor docs or changelogs in portable downloads.
Linux installer bundles include the MIT license. Build/package checks do not verify
interactive runtime behavior: manually test downloads on the supported platforms
before announcing them.


## Installing native packages

DEB and RPM packages install the app, desktop entry and icon through the system
package manager, with GTK and other runtime dependencies declared. MSI packages
install to Program Files and add a Start menu shortcut; they require administrator
access. cargo-packager manages x64 MSI metadata through its WiX backend. ARM64
uses WiX 5 with `packaging/windows-arm64.wxs`, retaining a stable upgrade code,
because cargo-packager 0.11.8 bundles WiX 3.11 without ARM64 support. Both use
the numeric major/minor/patch version within Windows Installer limits. The x64
standalone EXE is the same application binary as the portable ZIP.
Optional narration requires `espeak` on DEB installations; RPM recommends
`espeak-ng`, and the Snap includes `espeak`.

AppImage files are executable bundles; run `chmod +x globecraft-*-linux-*.AppImage`
and launch the file for your architecture. Matching `.zsync` files provide
AppImage delta-update metadata. AppImage, Flatpak and Snap launchers select manual
updates so the in-app updater cannot replace a bundled executable. MSI and
system-package paths use the updater's existing managed-install detection.

Install a Flatpak bundle with `flatpak install --user ./globecraft-<version>-linux-<arch>.flatpak`
and launch it with `flatpak run io.github.fireflythereal.globecraft`. The bundle points to Flathub
for its GNOME runtime. It permits network access, graphics, input devices and native file dialogs
with host file access. Flatpak manages its application data separately; the bundle
does not include the optional `espeak` narration executable.

Snap bundles use strict confinement with the GNOME extension, network, home,
removable-media, audio and joystick interfaces. Install with
`sudo snap install --dangerous ./globecraft-<version>-linux-<arch>.snap`.
Controller access may require `sudo snap connect globecraft:joystick`.
Access to removable media may require `sudo snap connect globecraft:removable-media`.
These files are sideloadable releases, not publication to Flathub or the Snap Store.

The release matrix configures these packages; native startup, dialogs,
installation, upgrade/uninstall and updater behavior must still be checked on
actual target systems before platform support is announced.

## In-app updates

After the window initializes, GlobeCraft checks the public
`FireflyTheReal/GlobeCraft` GitHub Releases repository once for a newer stable
version with an exact asset for its platform. A small **Update to vX.Y.Z** button
appears centered between tile status and the heading in the bottom bar. Nothing
is downloaded until clicked. Clicking downloads, verifies GitHub's SHA-256 asset
digest and installs that exact release; failures remain in the control's tooltip.
Right-click a failed update to open the official release page.

Windows/Linux/FreeBSD portable builds replace the executable. macOS uses the updater ZIP
and replaces the entire `GlobeCraft.app` bundle; `codesign --verify --deep --strict`
checks the extracted bundle before replacement. The existing DMG remains the
first-install download. The ZIP contains the same ad-hoc signed bundle as the DMG;
checksums and ad-hoc signing do not establish independent publisher authenticity.

### Signed updates (zipsign)

The updater archives (`*-update.zip`, `*-portable.zip`, `*.tar.gz`) can carry an
ed25519 signature that builds check before installing, so a release replaced by
someone with access to the GitHub account is refused. The key exists: its public half is
`crates/globecraft-data/release-signing.pub`, and the private half was made on the
maintainer's Mac in `~/Documents/GlobeCraft release signing key/` (back it up
offline). A release fails while the `ZIPSIGN_PRIVATE_KEY` secret is missing, so no
unsigned update reaches builds that check. To make a new key:

1. On a trusted machine: `cargo install zipsign --locked --version '^0.2'`, then
   `zipsign gen-key globecraft-release.key release-signing.pub`. Keep the private
   `globecraft-release.key` out of the repository and back it up offline.
2. Add the repository secret `ZIPSIGN_PRIVATE_KEY` with
   `base64 < globecraft-release.key` as its value. The release workflow's
   *Sign the updater archives* step then signs every updater archive before the
   checksums are made. Without the secret it fails while `release-signing.pub`
   holds a key, and only warns while that file is empty.
3. Replace `crates/globecraft-data/release-signing.pub` with the new public
   file (32 bytes) and commit it. Builds made from then on refuse any update archive
   without a matching signature, so publish one signed release before relying on it.

Losing the private key means shipping a build with a new public key through a manual
download; keep the backup.

### Signed Android app

Android installs an update only over an app with the same signature, so every release's
APK is signed with one key for good. The `ANDROID_SIGNING_KEY` secret holds it: base64 of
a PEM file with the private key and its certificate. The release workflow checks for it
before anything is built, and signs in a step of its own after Gradle is done. Preview
runs without the secret keep the runner's debug signature: such an APK cannot be updated.

The key is made once, on the maintainer's Mac, and kept in
`~/Documents/GlobeCraft release signing key/` beside the updater's (back it up offline):

```sh
openssl req -x509 -newkey rsa:4096 -nodes -sha256 -days 18250 -subj "/CN=GlobeCraft" -keyout key.pem -out cert.pem
cat key.pem cert.pem > globecraft-android.pem
base64 < globecraft-android.pem | tr -d '\n'   # the secret's value
```

Losing it means that everyone has to uninstall the app, with what they saved in it,
before the next version installs.

The app's code is on `mobile/phase0`, which holds `main` as well. `ANDROID_COMMIT` in
`release.yml` names the commit a release's APK is built from; that commit has to carry
the release's version in `Cargo.toml` and in `mobile/android/app/build.gradle.kts`.

After installation, **Restart to update** appears. Clicking it offers the existing
save dialogs for a nonempty places tree and any loaded custom planet. Canceling
leaves the old process running. Saves run on the existing file service while editing
is temporarily disabled; a failed save prevents restart. Once file work finishes,
the normal window closes, preferences flush and workers stop, then the replacement
starts with the same arguments. A failed restart reopens the window with an English
error and the saved documents. Ruler history follows normal quit behavior and is
not persisted. An ordinary quit and relaunch also activates the installed update.

Debug builds and executables running from Cargo's `target` directory never check
for updates, regardless of their version. This includes `cargo run --release`.
Release builds installed outside Cargo output are eligible for checking.
Known package-manager/system locations and macOS apps on a mounted volume or
under App Translocation use a release-page link instead of replacement. Move a macOS app into a writable application folder first. A
protected install also falls back to the release page without elevation. Package
maintainers should set `GLOBECRAFT_UPDATE_MODE=manual` for managed installations in
other locations; `GLOBECRAFT_UPDATE_MODE=off` disables the startup check entirely.
Missing target assets hide the control; no periodic polling or prerelease opt-in is
added. Older macOS releases without the updater ZIP cannot be installed in-app.

Portable replacement/restart still requires native Windows/Linux/FreeBSD validation before
announcing support; packaging/unit checks alone do not verify that lifecycle.

## First launch on macOS (Gatekeeper)

The macOS app is ad-hoc signed but is not notarized or signed with an Apple
Developer ID certificate. To open a release downloaded from this repository:

1. Open the DMG and drag GlobeCraft onto the Applications shortcut.
2. Open GlobeCraft from Applications once. If Gatekeeper blocks it, dismiss
   the warning without moving the app to Trash.
3. Open **System Settings → Privacy & Security**, scroll to the security
   section and select **Open Anyway** beside the GlobeCraft notice.
4. Authenticate if requested and confirm **Open**. Later launches use the
   exception saved for this app.

On older macOS versions, the equivalent controls are under **System Preferences
→ Security & Privacy → General**. See [Apple's opening instructions](https://support.apple.com/en-us/102445)
for the current flow. This creates a per-app exception; disabling Gatekeeper
system-wide is not required.

## Preview builds

Pull requests changing the release workflow, packaging code/tests, changelog
configuration, macOS icon or this guide run
six native architecture builds, the Android app, two Windows installer jobs and four Linux
bundle jobs, and upload preview artifacts without publishing a release. DEB, RPM,
AppImage and MSI reuse the binaries built by the main matrix. Flatpak and Snap
build the committed source in their own packaging environments. WiX runs
on an x64 Windows host even when packaging an ARM64 executable.
After merge, the Actions page also offers a manual **Release** run with the same
preview-only behavior. Inspect and test these artifacts before creating a version tag.
Actions artifact names also include the workspace version, so their downloadable
wrapper ZIPs are versioned (for example,
`globecraft-0.3.0-x86_64-pc-windows-msvc.zip`). The release package inside retains
its friendly platform name from the table above.

## Publish a version

1. Set `workspace.package.version` in `Cargo.toml`, regenerate `Cargo.lock`,
   write `docs/releases/v<version>.md` (a heading, an empty line, then the text of the
   release page), run the contributor checks, and push those changes. Merge `main` into
   `mobile/phase0`, raise `versionCode` and `versionName` there, and set
   `ANDROID_COMMIT` in `release.yml` to the resulting commit.
2. From the reviewed commit, create and push the matching tag, for example
   `git tag v0.3.0` followed by `git push upstream v0.3.0`.
3. The workflow requires the tag to equal `v` plus the workspace version.
   All native builds, all package formats and asset checksums must
   succeed before publication.
4. Publication first creates a draft with the notes from `docs/releases/`, uploads the complete
   artifact set, then publishes it. Versions containing a prerelease suffix are
   marked as prereleases.

5. After tagging, add a settings fixture written by the tagged code to
   `crates/globecraft-data/tests/fixtures/` (`settings-v<version>.json`, with many
   values customised) and a `settings_written_by_v…_keep_every_value` test, so
   later versions keep reading files that release wrote. The fixtures README
   describes how the existing ones were made.

`MAPILLARY_APP_TOKEN`, a third secret, is optional: the client token of the app registered
at [Mapillary](https://www.mapillary.com/dashboard/developers), built into the desktop
downloads so street-level photos need no key of the user's. Anybody can read it out of the
program, so never put a token there that can write. Without the secret Mapillary asks for
the user's key, as in builds from source. If Mapillary blocks the token, make a new one,
change the secret and release again.

A failed upload leaves a draft that can be completed by rerunning the workflow.
A published release is not overwritten by a rerun; use a new version and tag.
Only the tag-triggered publication job has `contents: write`; build and preview
jobs have read-only repository access. The two signing secrets above are needed; no
additional personal access token is.

## Repository prerequisites

- Merge this workflow into the repository that will publish the release before
  running it manually or pushing a tag. Fork builds publish only to that fork.
- Enable GitHub Actions and permit the actions referenced in the workflow,
  including `dtolnay/rust-toolchain` and `orhun/git-cliff-action`.
  Repository/organization policy must allow the publication job's
  `contents: write` token permission.
- Ensure hosted ARM64 runners (`ubuntu-22.04-arm`, `windows-11-arm`) and the
  macOS runners in the matrix are available to the repository. Jobs queued
  indefinitely require checking runner availability, billing and Actions policy.
- Allow the `vmactions/freebsd-vm@v1` action and nested virtualization on the
  Ubuntu host used for FreeBSD. That job installs Rust 1.95.0 inside the VM.
- Install cargo-packager 0.11.8 for DEB, AppImage, x64 MSI and the macOS app bundle.
  Its AppImage backend uses linuxdeploy with the GTK plugin configured in
  `packaging/cargo-packager.json`; its x64 MSI backend supplies WiX tooling.
  ARM64 MSI uses the official WiX 5.0.2 .NET tool.
  RPM uses cargo-generate-rpm 0.21.0 and the app manifest's metadata.
  Flatpak uses the maintained `org.flatpak.Builder` from Flathub (Ubuntu 22.04's
  native builder expects the SDK's removed `appstream-compose` command),
  GNOME Platform/SDK 49 and the Rust SDK extension
  for Freedesktop 25.08. Snap uses Snapcraft's Rust plugin with Rust 1.95.0,
  core22 and the GNOME extension. These tools are not application dependencies.
- Run the manual preview on the reviewed commit and verify all 23 assets,
  their checksums and actual application startup on each platform. A preview
  never publishes. No release tag is needed for it.
- Review generated release notes before tagging. Use a new matching version/tag;
  publication refuses to overwrite an already published release.

No crates.io publication, Apple signing secrets or Windows certificate are
required by this workflow. Trusted macOS distribution would additionally require
Developer ID signing and notarization, which this workflow does not configure.

## Generated changelog

The workflow runs git-cliff 2.14.2 through `orhun/git-cliff-action@v4` using
`cliff.toml` and full Git history. This is release tooling, not an application
dependency. It groups conventional commits and retains other commit subjects,
while skipping merge boilerplate. Only `vX.Y.Z`-style release tags define release
boundaries; legacy tags such as `2` and `versions` are ignored.

The `release-changelog` Actions artifact contains the generated `CHANGELOG.md`
with the full history; it is not included in application downloads. This is a history of changes,
so review it for features that were subsequently reverted. No generated file is
committed back to the repository, and no PR-label convention is required.

The GitHub release page shows `docs/releases/v<version>.md` without its heading: work goes
straight to `main`, so GitHub's generated notes, which list pull requests, would be
nearly empty. The release title is `GlobeCraft v0.8.2`. Existing draft notes are
preserved on a retry.

To preview locally, install git-cliff 2.14.2 and run:

```sh
git-cliff --config cliff.toml --output /tmp/globecraft-CHANGELOG.md
python3 -m unittest discover -s scripts -p 'test_package_*.py'
```

## Local packaging

Python 3.12+ is required for the packaging helper. For a native Linux x86-64 build:

```sh
python3 scripts/package_release.py validate --tag v0.3.0
cargo build -p globecraft --release --no-default-features --features standard --locked
python3 scripts/package_release.py package --version 0.3.0 --target x86_64-unknown-linux-gnu --binary target/release/globecraft --output /tmp/globecraft-release
```

Use the target and executable name for your native platform. For explicit-target
builds, the executable lives under `target/<target>/release/`.
The helper packages binaries; it does not cross-compile them. macOS packaging
requires cargo-packager 0.11.8, `codesign`, `hdiutil` and the packaging-only
Python tool `dmgbuild==1.6.7`. cargo-packager constructs the `.app`; the helper
retains numeric release versions, ad-hoc signing and the existing updater ZIP.
It verifies the thin ARM64 executable, signs the app, creates a compressed
read-only DMG and verifies the disk image.

`dmgbuild` writes the Finder layout directly, using the white background and gray
arrow in `assets/packaging/macos/dmg-background{,@2x}.png` and an `/Applications` symlink. No
Finder automation or app runtime dependency is needed. The standard and Retina
backgrounds are checked-in image assets; packaging uses them directly.
To reproduce the Apple Silicon macOS artifact:

```sh
cargo install cargo-packager --version 0.11.8 --locked
python3 -m venv /tmp/globecraft-packaging
/tmp/globecraft-packaging/bin/python -m pip install dmgbuild==1.6.7
rustup target add aarch64-apple-darwin
MACOSX_DEPLOYMENT_TARGET=11.0 cargo build -p globecraft --release --no-default-features --features standard --locked --target aarch64-apple-darwin
/tmp/globecraft-packaging/bin/python scripts/package_release.py package --version 0.3.0 --target aarch64-apple-darwin --binary target/aarch64-apple-darwin/release/globecraft --output /tmp/globecraft-release
```

### Additional native formats

The base helper still creates the original portable archives. To add native Linux
formats, install the pinned packaging tools, then run:

```sh
cargo install cargo-packager --version 0.11.8 --locked
cargo install cargo-generate-rpm --version 0.21.0 --locked
python3 scripts/package_linux.py --version 0.3.0 --target x86_64-unknown-linux-gnu --binary target/release/globecraft --output /tmp/globecraft-release --formats deb rpm appimage
```

Flatpak and Snap use the same helper with `--formats flatpak` or `--formats snap`,
without `--binary`. They build `git archive HEAD`, so commit source changes before
packaging. Flatpak vendors the locked Cargo dependencies before invoking
flatpak-builder offline with `packaging/flatpak.json`. Install `org.flatpak.Builder`,
its SDK/runtime and the Rust extension into the system Flatpak installation as
in the workflow. The helper runs the sandboxed builder under `dbus-run-session`
so its host Flatpak commands work on headless runners. Snap uses `packaging/snapcraft.json`, a
JSON representation of snapcraft.yaml, and the official Rust plugin with locked,
CPU-only builds. The template omits `version`: the helper injects the workspace
version supplied by the release workflow, so `Cargo.toml` is the single source.
Snapcraft's Rust plugin supplies `--locked`; do not repeat it in extra Cargo
parameters. Snapcraft and restoration of its generated files' ownership use
sudo on the disposable CI host, including cleanup after a failed build.
Both formats compile their own binaries rather than wrapping the portable archive.

On Windows, install cargo-packager 0.11.8 for x64 or run
`dotnet tool install --global wix --version 5.0.2` for ARM64, then run `scripts/package_windows.py`
with the same arguments as the base helper. It adds MSI packages and the x64
standalone EXE. FreeBSD's base helper uses `--target x86_64-unknown-freebsd` after
a native CPU-only build. The release asset names and updater archive formats
are unchanged by the packaging tools.

Before consolidating checksum sidecars, validate a complete downloaded artifact set:

```sh
python3 scripts/package_release.py verify --version 0.3.0 --output /tmp/globecraft-release
```

## v0.8.2 scope

Map tiles on the screen stay in memory: patches no longer flash over 3D terrain. See
[v0.8.2 notes](releases/v0.8.2.md).

## v0.8.1 scope

3D terrain drawn as triangles by the graphics card, several times faster; low flights over
mountains no longer fall to the processor. See [v0.8.1 notes](releases/v0.8.1.md).

## v0.8.0 scope

29 other worlds as globes with maps, names, relief and air; the solar system from outside
with its small worlds in their true shapes; the night sky, light pollution, the Sun and
eclipses to 2100; on Android also the mountain view. Open data services by address, KML
in full, kept conversations with the assistant. See [v0.8.0 notes](releases/v0.8.0.md)
for details and known limits.

## v0.7.0 scope

GlobeCraft for Android; national terrain and 3D building models, the seafloor, the LiDAR
view and point clouds; webcams, ships worldwide with their voyages, live satellite
pictures, lightning, cyclones and airport boards; offline regions; German, Spanish,
French and Japanese. See [v0.7.0 notes](releases/v0.7.0.md) for details and known limits.

## v0.6.0 scope

Google Earth Pro's tools (tours and their movies, paths and polygons, pictures on the
ground, network links, line of sight and viewshed, follow mode, ship details,
posters), roof shapes, windows and trees, Data Sources, street-level photos, wind,
temperature and pressure, Earth Yesterday and lossless WebP screenshots. See
[v0.6.0 notes](releases/v0.6.0.md) for details and known limits.

## v0.5.0 scope

Relief drawn on the GPU (moving and still frames), the sun through the air, real stars,
clouds v2, the sun's glint, building shadows, the timeline, the ozone layer and other
NASA GIBS maps, and the GPU renderer in release downloads. See
[v0.5.0 notes](releases/v0.5.0.md) for details and known limits.

## v0.4.0 scope

Map data from GlobeCraft's own `map-data` tiles (place names to street level,
roads with street names, railways, ferries and airports, places of interest with
symbols), one shared space for every map name, Add Data with a source library,
legends and the Data pane, experience levels, and the AppImage fix for issue #1.
See [v0.4.0 notes](releases/v0.4.0.md) for details and known limits.

## v0.3.0 scope

The first release from `FireflyTheReal/GlobeCraft`: ray-marched 3D terrain, tilt
(with a navigator control), the Globe navigator, borders and names from
OpenStreetMap vector tiles, Wayback compare, night lights, smarter tile loading
and screenshot qualities. See [v0.3.0 notes](releases/v0.3.0.md) for details and
known limits.

## v0.2.0 scope

The desktop controls release includes sidebar, menus, coordinates, settings,
controllers and the first optional celestial background. The background is off
by default. See [v0.2.0 notes](releases/v0.2.0.md) for behavior, resource/source
limits and outstanding physical-device/desktop checks.

The source embeds the NASA sky derivative, provenance credits and SOFA notices;
these are part of the executable even in single-file portable archives. Keep the
dataset manifest in the source distribution. Sky screenshots embed their displayed
frame's provider credit in PNG Source metadata. The 4K SDR image adds about 2.5 MB
to the binary and retains 24 MiB RGB plus decoder/encoded overhead when loaded.
