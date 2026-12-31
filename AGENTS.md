# GlobeCraft contributor and agent rules

Read `docs/ARCHITECTURE.md` and `CONTRIBUTING.md` before structural changes.
User instructions and the requested scope take precedence over these defaults.

## Ownership and dependencies

- `apps/globecraft` owns desktop startup, egui widgets, input, application state,
  texture upload, native dialogs, native desktop menus, and background-result polling.
  Native menu callbacks enqueue commands and wake egui; apply actions and open
  dialogs only from the app update. Keep menu objects on the window thread,
  localize captions in both catalogs, and reuse the existing file services.
  Workspace code forbids unsafe Rust. Two exceptions: the phone crate's JNI and C
  interfaces, and the headset crate's boundary to OpenXR and Vulkan (`runtime`, `vulkan`,
  `session`). Native menus are macOS-only; Windows and
  Linux use the app's in-window menus and sidebar controls.
- `crates/globecraft-core` owns geometry, camera operations, language selection,
  embedded localization, and placemark values. It may use `emath` for screen geometry; keep network,
  filesystem, egui widgets, and windowing out of it.
- `crates/globecraft-data` owns tile services, search, boundary loading, and local
  persistence. It depends on core. Report results or invoke the injected repaint
  callback; do not add egui/eframe dependencies.
- `crates/globecraft-assistant` owns the AI agent loop, provider wire formats and tool
  definitions as plain data. It depends on core only (for the command catalog); network I/O
  stays in data (`model_http`) and command execution in the app (`App::run`).
- Every user action is a command in `globecraft_core::commands`. Add a command there (with
  Fluent `cmd-…` label and help keys in both catalogs), give it a variant in its group in
  `commands/command.rs` (with a parameter struct in `commands/params.rs` matching its
  schema, and a line in the table there), and implement it in its feature's handler under
  `apps/globecraft/src/app/commands/`, which will not compile until it does; widgets,
  menus and the assistant run it by id.
  Then regenerate `docs/COMMANDS.md` with
  `UPDATE_COMMAND_REFERENCE=1 cargo test -p globecraft-core --test command_reference`;
  the test fails while the reference is out of date.
- `App` holds the values every feature reads and one state struct per feature. Put a new
  field into its feature's state, not into `App`; see "Application state" in
  `docs/ARCHITECTURE.md`.
- `crates/globecraft-headset` shows textured surfaces around the wearer of a VR headset
  through OpenXR. What stands there is made by the app; it depends on data only for the log.
- `crates/globecraft-render` owns rasterization, frame coordination, geographic
  overlay projection/visibility/occupancy and tile request prioritization.
  It depends on core and data, never on the desktop application.
- `crates/globecraft-mobile` and `mobile/` (branch `mobile/phase0` only) own the Android
  and iPad apps on the same core, data and render crates. A Cargo feature the crate needs
  goes in its own `Cargo.toml`: a workspace build unifies features and hides a missing one.
- Dependencies flow downward. Do not create cycles, import app code into libraries,
  or add a crate just to shorten a file. Use modules for related implementation.

## Making changes

- For behavior-preserving changes, preserve features, UI strings, defaults, keyboard/mouse
  behavior, persistence paths/formats, service URLs, timeouts, and rendering order.
  Feature requests may change behavior explicitly; document the difference.
- Put logic in the owning crate and surface drawing in the matching app UI module.
  Pure geographic visibility, overlay projection, ordered label candidates and
  rectangle occupancy belong in render, with `emath` screen coordinates and no
  egui dependency. The app measures fonts and creates/draws styled egui shapes.
  Camera flight interpolation belongs in core; local suggestion ranking/merging
  belongs in data. The bounded frame coordinator belongs in render and receives
  a repaint callback. UI event timing, input delivery, texture ownership and
  native dialogs remain app responsibilities. Audit the owner before adding
  non-widget algorithms to an app module.
  Keep body/flight models and camera-control math in core; body meshes, weather
  compositing, ruler/aircraft projection and raster compatibility policy in render.
  Keep live imagery refresh/fetch state and portable planet documents in data.
  Frontends own textures, widgets, OS commands and native dialogs. Expose byte/image
  APIs where another frontend can supply its own file or storage integration;
  moving logic into crates alone does not imply WebAssembly support.
  Keep `main.rs` limited to startup. Avoid catch-all `utils` or `common` modules.
- Keep implementation private. Expose only APIs needed across modules/crates;
  use `pub(super)`/`pub(crate)` where possible. Keep synchronization internals private.
- Prefer named structures when tuples or positional arguments hide meaning.
  Add abstractions only for a concrete dependency boundary or multiple real uses.
- Use workspace dependency versions and shared package metadata. Keep `Cargo.lock`
  tracked. Do not update unrelated dependencies during unrelated changes.
- Use the latest supported major version tags for GitHub Actions rather than
  commit hashes. For actions without version tags, use the maintained upstream
  branch. Keep Rust toolchain versions explicit in workflow inputs.
- Import unchanged dependency types, traits, and functions directly from their
  owning package. Do not re-export them through GlobeCraft crates or hide them
  behind equivalent aliases. Declare a direct workspace dependency when needed.
  Re-exporting GlobeCraft-owned APIs from private implementation modules is fine;
  domain aliases must express an application concept rather than rename a dependency.
- Rust 1.95 is the declared minimum. Avoid newer language/library APIs unless
  intentionally updating the minimum and its CI job together.
- Write application-owned error messages and diagnostic logs in English, including
  error statuses displayed when the UI language is Portuguese. Normal UI labels
  and success messages remain localized. Preserve external names and source errors.
- Write diagnostics with `globecraft_data::log_line!` (`crate::log_line!` inside data),
  not `eprintln!`: it also reaches `globecraft.log`, which release builds on Windows and
  apps started from Finder or a desktop menu otherwise lose. Tests and benchmarks may print.
- Keep new error handling explicit and user-facing where appropriate. Do not add
  blanket lint allowances or swallow new errors just to make checks pass.
- Write code comments and documentation in English only. The repository has no
  translated documents; Brazilian Portuguese exists only as an app UI language.
- Name policy limits, thresholds, timing, units, colors, and non-obvious coefficients.
  Include units in names (`_KM`, `_DEG`, `_SECS`, `_PX`, `_POINTS`). Keep constants
  with their owning module; share only values with the same meaning. Keep values
  and floating-point evaluation order unchanged when naming constants.
- Leave obvious algebraic values (zero, one, halves, vector indices) inline unless
  they encode a format or policy. Avoid a global bag of unrelated constants.
- Use rustfmt. A module approaching 400 lines is a review signal, not a quota:
  split by responsibility, keeping related code and tests together.

## Library and resource practices

- Use glam for vector/matrix/rotation operations. Keep camera and geographic
  geometry in `f64` (`DVec*`, `DMat*`, `DQuat`); use SIMD `Vec4` through tile
  sampling, blending, shading and final RGB clamping. Use `dcamera` view/projection
  constructors for the double-precision camera. Preserve right-handed world axes,
  Y-up/-Z-forward view space, screen Y inversion, field of view and horizon picking.
  Cache camera transforms per basis; do not invert matrices per raster pixel.
  Choose types for actual operations rather than replacing every scalar or tuple.
  Check precision and singular-case behavior before replacing geographic formulas
  with approximate interpolation or rotation helpers.
  Egui screen geometry stays in `emath`; do not add conversions without a use.
- Use `wide` for independent f64 pixel lanes in CPU ray construction and sphere
  intersection. Preserve scalar evaluation order and geographic precision; keep
  short final batches from shading padded pixels or generating tile requests.
  Compare pixels and missing-tile priorities against pre-change fixtures before
  expanding batching to other formulas. Avoid unmeasured approximate math.
- Use safe bytemuck casts for byte-backed pixel layouts. RGBA arrays have byte
  alignment; a byte buffer is not automatically aligned for a SIMD vector. Keep
  channel order and padding explicit. Do not add unsafe casts or unsafe POD impls.
- Keep structured `globecraft_data::Error` causes until the presentation boundary.
  Serde settings/service models must retain tolerant field defaults and longitude-first
  coordinate arrays. Use GeoRust `kml` for KML decoding/writing; the private XML
  preparation pass skips empty Points and prevents truncated-container EOF loops.
  Keep marker coordinate order, fallback names and legacy bare-coordinate/outer
  fragment imports. Do not reintroduce a parallel handwritten KML parser.
  Treat geographic libraries as reference implementations for differential tests
  and benchmarks when useful; add runtime dependencies for demonstrated needs.
- The app owns one `ServiceRuntime`. Inject its handle and repaint callbacks into
  data; use pooled reqwest clients and async I/O. Keep CPU rasterization on Rayon,
  large decoding/projection on bounded blocking workers, and UI access on egui's
  thread. Completion must wake the UI, including the last background job.
- Before touching the frame coordinator, overlay caching, the tile caches, imagery on
  disk, startup warming, the name index or the file service (KML, screenshots), read
  "Frame, caching, overlay and file rules" in `docs/ARCHITECTURE.md`.
- UI translations live in `crates/globecraft-core/locales/{en,pt-BR,de,es,fr,ja}.ftl`.
  Add the same semantic ID and named variables to both catalogs. Use `Lang::text`
  for static labels and `Lang::format` for whole messages; do not assemble translated
  fragments in Rust. Preserve number precision and whitespace when changing message handling.
  Name IDs after the feature and message role, such as `settings-title`,
  `search-input-placeholder`, or `wayback-fallback-help`. Keep them concise and
  stable when wording changes. Do not generate IDs from translated sentences,
  repeat the feature name (`settings-settings`), or truncate prose into a key.
  Share an ID only when the meaning and usage match, not just the displayed text.
  See `docs/LOCALIZATION.md` for fallback, fixtures and contributor examples.

- GPU globe rendering is a beta. Refer to it that way in user-facing documentation
  and enablement diagnostics. GPU acceleration is optional: the CPU renderer remains
  available. Builds with the `gpu` feature use `auto` on every platform unless
  Settings → Graphics turns it off (`gpu_globe`); release downloads include it
  since v0.5.0 (`standard`). Each device passes the
  self-check against the CPU picture before its first frame, and the `gpu-start`
  marker keeps a start that crashed from repeating. `GLOBECRAFT_RENDERER=auto|gpu|cpu`
  overrides both. Keep adapter initialization,
  texture uploads, compute dispatch, waits and readback on the frame coordinator.
  Retain a CPU fallback on initialization/readback/device errors. Close and relief
  views are the GPU's too; views with the grid use the double-precision CPU path, and
  what the GPU leaves (tile seams, polar caps) gets precise CPU repair. Check GPU
  memory bounds, software adapters, device loss and render
  parity before widening hardware support. See `docs/features/GPU_RENDERER.md`.
  Changing egui's presentation backend alone does not accelerate rasterization.
- Performance claims need workload-specific evidence. Opt-in profiling uses a
  bounded background recorder; never write timing logs on UI/pixel paths, mix
  raster resolutions, or equate app-side texture submission with GPU execution.
  Test both default and profiling builds. Keep captures and temporary caches out
  of Git; retain concise aggregate evidence and report dropped events/outliers.

## Verification and reporting

Run from the repository root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo clippy --workspace --all-features --all-targets --locked -- -D warnings
cargo clippy -p globecraft --no-default-features --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo build --workspace --locked
```

- Test production behavior, never a copied implementation. Keep automated tests
  independent of public map services, local user settings, and caches.
- Preserve the original-renderer fixtures; do not regenerate expected output merely
  to make a failing regression test pass. See the fixture README for provenance.
- For UI/input/render changes, also run the desktop smoke checklist in
  `CONTRIBUTING.md`. Compiler success does not verify interactive behavior.
- Keep changes reviewable and explain boundaries, behavior changes, tests, and
  limitations. Never claim a platform, live service, packaging step, or GUI check
  passed unless it actually ran.
- Do not commit generated `target/` output, local settings, or unrelated user work.
  Stage explicit file groups; never force-push.
- The owner's own sessions work without pull requests: once the checks above pass, commit
  and push desktop work to `main` and phone work to `mobile/phase0`. Everyone else opens
  a pull request. Ask the owner before new dependencies, releases, tags and big refactors.
