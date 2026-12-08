# Data fixtures

- `settings-v0.3.0.json`: a settings file written by the v0.3.0 release code
  (tag `v0.3.0`, `Settings::default()` with a customised theme, navigator, scroll
  direction, cache size, sidebar, folders, text sizes, line style and layers,
  serialised with `serde_json::to_string_pretty`). The test
  `settings_written_by_v0_3_0_keep_every_value` requires every value in it to
  survive loading and saving with the current version. Do not regenerate it with
  newer code: it stands for files users already have.
- `settings-v0.4.0.json`: a settings file written by the v0.4.0 release code
  (tag `v0.4.0`): `Settings::default()` with a JSON patch customising the sky,
  theme, navigation and start view, cache, sidebar, workspace panes, layers and
  terrain, assistant, folders, scales, rendering switches, units, line style,
  label sizes and the experience level, applied with `apply_json` and serialised
  with `serde_json::to_string_pretty` (values v0.4.0 refused stayed default).
  Checked by `settings_written_by_v0_4_0_keep_every_value`; do not regenerate.
- `settings-v0.5.0.json`: a settings file written by the v0.5.0 release code
  (tag `v0.5.0`): `Settings::default()` with `settings-v0.4.0.json` as a JSON patch
  plus the settings added in v0.5.0 customised (reduced motion, monochrome icons and
  their colour, compact ribbon, pane side, moved ribbon tools, quick tools, flat live
  objects, cloud resolution, layer opacities, the time-zone line and label size,
  offline, UTC times, keys in the keychain, the GPU globe off, HD render quality,
  motion resolutions, smooth relief off), applied with `apply_json` and serialised
  with `serde_json::to_string_pretty` (the left pane's values moved into the side
  pane, as v0.5.0 reads them). Checked by
  `settings_written_by_v0_5_0_keep_every_value`; do not regenerate.
- `settings-v0.6.0.json`: a settings file written by the v0.6.0 release code:
  `Settings::default()` with `settings-v0.5.0.json` as a JSON patch, then a second
  patch with what v0.6.0 added customised (the Coastlines layer and the other new
  layers, which are not kept but live ones, the plain basemap, the Tour pane open
  and chosen, the Pro screenshot quality), applied with `apply_json` and serialised
  with `serde_json::to_string_pretty`. Checked by
  `settings_written_by_v0_6_0_keep_every_value`; do not regenerate.
- `webcam-video-64x48.ts`: one second of ffmpeg's `testsrc` pattern (64 × 48, 5 frames
  per second, a key frame every 5), H.264 Main profile in MPEG-TS, made with ffmpeg 6.1.1:
  `ffmpeg -f lavfi -i testsrc=size=64x48:rate=5 -t 1 -c:v libx264 -profile:v main
  -pix_fmt yuv420p -g 5 -f mpegts webcam-video-64x48.ts`. The webcam video tests demux
  and decode it; any short H.264 MPEG-TS would do.
- `webcam-video-64x48-init.mp4` and `webcam-video-64x48.m4s`: the same second of
  `testsrc` (with B-frames) as HLS in fragmented MP4, made with ffmpeg 6.1.1:
  `ffmpeg -f lavfi -i testsrc=size=64x48:rate=5 -t 1 -c:v libx264 -profile:v main
  -pix_fmt yuv420p -g 5 -bf 2 -f hls -hls_segment_type fmp4 -hls_time 2
  -hls_fmp4_init_filename init.mp4 -hls_segment_filename 'seg%d.m4s' out.m3u8`, the
  two files renamed. The fragmented MP4 tests read and decode them.
- `glm-goes18-20263421242.nc`: NOAA's GOES-18 Geostationary Lightning Mapper L2 file
  of 8 Dec 2026 12:42:20–12:42:40 UTC, unchanged from
  `noaa-goes18/GLM-L2-LCFA/2026/342/12/OR_GLM-L2-LCFA_G18_s20263421242200_e20263421242400_c20263421242414.nc`
  (US government data). A quiet one (165 KB); the lightning tests read its flashes.
