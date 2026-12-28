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
- `settings-v0.7.0.json`: a settings file written by the v0.7.0 release code:
  `Settings::default()` with `settings-v0.6.0.json` as a JSON patch, then a second
  patch with what v0.7.0 added customised (the field of view, the wind's height, webcam
  services, regional terrain and building models switched from their defaults, the
  buildings' photographs off, Surface and Seafloor on, every value of the LiDAR view,
  the Legend pane open), applied with `apply_json` and serialised with
  `serde_json::to_string_pretty`. Checked by
  `settings_written_by_v0_7_0_keep_every_value`; do not regenerate.
- `settings-v0.8.0.json`: a settings file written by the v0.8.0 release code:
  `Settings::default()` with `settings-v0.7.0.json` as a JSON patch, then a second
  patch with what v0.8.0 added customised (high contrast, the names and landing sites of
  other worlds off, conversations not kept, the counted ribbon defaults, the Sun pane
  open), applied with `apply_json` and serialised with
  `serde_json::to_string_pretty`. Checked by
  `settings_written_by_v0_8_0_keep_every_value`; do not regenerate.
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
- 3D Tiles building contents, one small tile of each national model, unchanged, for
  `building_models` (decoding and cutting into buildings):
  - `3dbag-t-8-528-448.glb`: 3D BAG v2025.09.03, LoD2.2
    (`data.3dbag.nl/v20250903/cesium3dtiles/lod22/t/8/528/448.glb`; glb with
    EXT_meshopt_compression and KHR_mesh_quantization), © 3D BAG by tudelft3d and
    3DGI, CC BY 4.0. 23 KB.
  - `basemap-de-6-19-55.glb`: basemap.de LoD2 buildings at height zero
    (`sgx.geodatenzentrum.de/gdz_basemapde_3d_gebaeude/lod2_4326_null_data/content/6_19_55.glb`;
    glb with EXT_structural_metadata naming each roof's and wall's building),
    © basemap.de / BKG, CC BY 4.0. 4 KB.
  - `swissbuildings3d-9-323-61.b3dm`: swisstopo swissBUILDINGS3D
    (`3d.geo.admin.ch/ch.swisstopo.swissbuildings3d.3d/v1/20261116/sb2_0/9/323/61.b3dm`;
    b3dm with RTC_CENTER, KHR_draco_mesh_compression), © swisstopo, free use with
    credit. 4 KB.
  - `plateau-toshima-data4.b3dm`: PLATEAU Toshima ward LoD2 without textures, 2025
    (`assets.cms.plateau.reearth.io/assets/00/c773a5-1b08-48bc-9f65-958952afd4db/13116_toshima-ku_pref_2025_citygml_1_op_bldg_3dtiles_13116_toshima-ku_lod2_no_texture/data/data4.b3dm`;
    b3dm with CESIUM_RTC, KHR_draco_mesh_compression, gml_id in the batch table),
    MLIT Japan, CC BY 4.0. 97 KB.
  All fetched 2026-12-09.
