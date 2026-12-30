# GlobeCraft for Android and iPad

Native apps around the Rust globe. The interface is native: Kotlin on Android, Swift and
SwiftUI on iPadOS. The globe itself is the desktop app's renderer, reached through
`crates/globecraft-mobile`:
- [`src/lib.rs`](../crates/globecraft-mobile/src/lib.rs): the `Globe` (camera, tiles,
  renderer, layers, flights, markers, lifecycle).
- [`src/calls.rs`](../crates/globecraft-mobile/src/calls.rs): one string interface
  (`call(name, json)`) for everything but gestures and frames, shared by both apps.
- [`src/scene.rs`](../crates/globecraft-mobile/src/scene.rs): everything over the globe
  (borders, lines, the symbols of aircraft, ships and satellites, dots, names), drawn by
  the render worker for each frame's own camera into one mesh
  ([`src/mesh.rs`](../crates/globecraft-mobile/src/mesh.rs)). The host's thread gathers
  it four times a second ([`src/gather.rs`](../crates/globecraft-mobile/src/gather.rs)).
  Android draws the frame, its mesh and its names in one pass, so nothing drags behind.
- [`src/areas.rs`](../crates/globecraft-mobile/src/areas.rs): areas saved for use
  offline, the desktop's offline regions.
- [`src/offline.rs`](../crates/globecraft-mobile/src/offline.rs), [`src/sky.rs`](../crates/globecraft-mobile/src/sky.rs),
  [`src/jobs.rs`](../crates/globecraft-mobile/src/jobs.rs), [`src/budgets.rs`](../crates/globecraft-mobile/src/budgets.rs):
  the startup overview, the space station, search and KML files, memory budgets.
- [`src/android.rs`](../crates/globecraft-mobile/src/android.rs): JNI functions; draws
  into a `Surface`.
- [`src/ffi.rs`](../crates/globecraft-mobile/src/ffi.rs) and
  [`include/globecraft_mobile.h`](../crates/globecraft-mobile/include/globecraft_mobile.h):
  the C functions for Swift.

## What the apps do

- **The globe** full screen: imagery, relief, the sun and the air, the GPU renderer
  where the device passes its check (else the CPU).
- **Gestures:** one finger turns the globe; two fingers pinch to zoom and twist to
  rotate, or drag up or down together to tilt; double-tap zooms in, a two-finger tap
  zooms out; touch and hold shows the place under the finger. The globe's turn, twist
  and tilt, both rulers and every list glide on after the finger lets go.
- **The pill** at the bottom (Android): search, the time ruler and the layers. The ruler
  moves the time shown (the sun, a ship's or an aircraft's way) and settles on Now when let go near it; its colours are the daylight of the place looked at, or the
  speed or height along the picked trip. What is picked, a tool or a page of lines grows
  out of the pill's top.
- **The side pane** (Android): the "<" at the top right, or the pill's layers button. All
  layers in groups, and the tools. Swiped left it fills the screen and tells what each
  layer is; swiped right it closes.
- **The height scale** at the right edge (Android): drag it to rise or come down.
- **Search:** places by name (Nominatim), a pasted `globecraft://view` link, and every
  layer and tool by its name.
- **Borders and names**, drawn by the app over the frame, in the system's text size.
- **Real height** (Live): aircraft and satellites where they fly, or on the ground below.
- The iPad app is not developed further: it still has the older controls, and no lines
  or symbols over the globe.
- **Phone features:** your location; the compass; the space station's position and its
  next passes over you (from CelesTrak's orbit, computed on the device); saved
  areas (open imagery, relief, the map, 3D buildings and trees of a framed place, kept
  until removed; without the national 3D models, which take up to 2 GB);
  KML and KMZ files from Files, mail or a browser; `globecraft://view` links; sharing
  the view as a link or a picture; haptics; looking around by holding the phone up.
- **Street view** (Android: Tools, a place's card, or a tap on a photo of the
  Street-level photos layer): the photo nearest to the place, to look around in by finger
  or by turning the phone; the arrows, or a touch on the street, go on; its other days, also
  beside each other; names; driving along; measuring; sharing; one's own photos; a cardboard
  viewer; its page and Google Maps. Worked out in
  [`src/street.rs`](../crates/globecraft-mobile/src/street.rs) and `src/street/`.
- **Live and sky layers:** aircraft round the view (tap one for its flight), today's
  clouds (loaded on Wi-Fi), the rain radar, the stars with the Moon and the planets
  behind the globe; the timeline plays a day of sun.
- **My places:** touch and hold, Save; Tools › My places lists them (a place's card
  removes it on Android, a swipe on the iPad). Kept in `my-places.kml` in the
  app's folder.
- **Language:** the phone's own, or English, Portuguese, German, Spanish, French or
  Japanese (Settings › Language; from Android 13 also in the system's App languages). A
  new text goes into all six `res/values*/strings.xml`.
- **Look around** (Tools, Settings): the eye stands still and the view goes where the
  back of the phone points: north when it points north (the compass tells it as it
  starts, then the gyroscope leads), and from straight down to the sky; tilted sideways, the
  horizon stays level (the screen does not turn over meanwhile). The light button at the right
  edge ends it, the compass comes down onto the spot.
- **Settings:** sharpness while moving (Julien's slider), the renderer statistics line, share the run log.
- **Phone budgets:** decoded tiles take 1/12 of the device's RAM (96–384 MB); the GPU's
  tile atlas is 128 MB; the disk cache 2 GB. In the background or when memory is short,
  decoded tiles go (the disk keeps them). The startup overview and offline areas wait
  for an unmetered network.

Not yet: the GPU's picture handed to the window directly
(frames are still copied once); AR.

## Android

Install the APK:
1. Copy it to the phone (or download it there).
2. Allow installs from your file manager or browser (Settings › Apps › Special access ›
   Install unknown apps).
3. Open the APK.

It needs Android 11 or later on a 64-bit ARM phone. Logs: `adb logcat -s GlobeCraft`, or
Settings › Share run log in the app.

Build it yourself:
1. Install the Android SDK and NDK r29 (`ANDROID_HOME`, `ANDROID_NDK_HOME`).
2. `rustup target add aarch64-linux-android` and `cargo install cargo-ndk`.
3. Run:

```sh
mobile/android/build-rust.sh          # libglobecraft_mobile.so into app/src/main/jniLibs
cd mobile/android && gradle assembleRelease   # Gradle 9.9 (AGP 9.5)
# → app/build/outputs/apk/release/app-release.apk
```

### Release key

The APKs on GitHub's release page are signed with GlobeCraft's own key by the release
workflow (`docs/RELEASING.md`, "Signed Android app"). An APK you build yourself is signed
with your machine's debug key: enough for sideloading, but it cannot update one from
elsewhere (uninstall first). To sign with a key of your own:
1. Make a key once and keep it safe (without it no later APK updates the app):
   `keytool -genkeypair -v -keystore globecraft-release.jks -alias globecraft -keyalg RSA -keysize 4096 -validity 10000`
2. Put `keystore.properties` beside `settings.gradle.kts` (never in Git; ignored):

```properties
storeFile=globecraft-release.jks
storePassword=…
keyAlias=globecraft
keyPassword=…
```

3. `gradle assembleRelease` signs with it.

## iPad

1. `brew install xcodegen`, then run `xcodegen` in `mobile/ios`. It writes
   `GlobeCraft.xcodeproj`.
2. Open the project. Under Signing & Capabilities pick your team; a free Apple ID works.
3. Connect the iPad. On the iPad, turn on Settings › Privacy & Security › Developer Mode.
4. Press Run.
   - The build phase runs `build-rust-ios.sh`, which builds the Rust library for the iPad
     (or the simulator) with your `cargo`. It needs `rustup` on the Mac.
   - The first build takes a few minutes.
5. With a free Apple ID, the iPad trusts the app for 7 days; then run it from Xcode again.

## CI

`.github/workflows/mobile.yml` builds both apps on pushes to `mobile/**` branches: the
APK (kept as the `GlobeCraft-android` artifact, signed with the runner's debug key) and
the iPad app without signing. `.github/workflows/release.yml` builds the APK of a release.

## Privacy

See [PRIVACY.md](PRIVACY.md).
