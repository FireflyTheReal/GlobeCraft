// The Rust globe for the iPadOS app (crates/globecraft-mobile/src/ffi.rs).
// Call everything from the main thread. Gestures are in points.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

typedef struct Globe Globe;

// Starts the globe with caches and settings below app_dir (UTF-8), for a device with
// memory_bytes of RAM (0: unknown), in language ("en", "pt-BR"; NULL: English).
// NULL on failure.
Globe *gc_globe_new(const char *app_dir, uint64_t memory_bytes, const char *language);
void gc_globe_free(Globe *globe);

// The view in pixels and the screen's pixels per point.
void gc_set_size(Globe *globe, uint32_t width, uint32_t height, float scale);

// One finger drag by (dx, dy) points.
void gc_pan(Globe *globe, float dx, float dy);
// Pinch by scale (> 1: fingers apart, closer) around (x, y) points.
void gc_pinch(Globe *globe, float scale, float x, float y);
// Two-finger turn, clockwise on screen, in degrees.
void gc_rotate(Globe *globe, float degrees);
// Lean toward the horizon by degrees (negative: back toward straight down).
void gc_tilt(Globe *globe, float degrees);
void gc_set_relief(Globe *globe, bool on);

// Once per display refresh. True when gc_frame holds a new frame.
bool gc_tick(Globe *globe);
// True while gc_tick should keep being called.
bool gc_busy(Globe *globe);
// The newest frame: premultiplied RGBA, rows of width * 4 bytes, valid until the next
// gc_tick or gc_globe_free. NULL (0 x 0) before the first frame.
const uint8_t *gc_frame(Globe *globe, uint32_t *width, uint32_t *height);
// Copies the statistics line (NUL-terminated, cut to fit) into out; returns its length.
size_t gc_stats(Globe *globe, char *out, size_t capacity);

// Everything else: runs the call `name` with `args` (a JSON object, may be NULL) and
// returns its JSON answer to free with gc_string_free, or NULL. Names: see
// crates/globecraft-mobile/src/calls.rs (layers, set_layers, basemaps, search,
// fly_to, set_location, locate, north_up, camera, look, motion_quality, time_offset,
// metered, trim_memory, pick, markers, labels, message, station_passes,
// download_region, cancel_download, download_status, share_text, open_link,
// open_kml, save_frame, clear_pin, stats).
char *gc_call(Globe *globe, const char *name, const char *args);
void gc_string_free(char *s);
// The frame's border segments: count floats, five per segment (x0, y0, x1, y1, kind:
// 0 country, 1 state, 2 municipal, 3 disputed), in points. Valid until gc_tick.
const float *gc_lines(Globe *globe, size_t *count);
// The wind's strokes moved on one step: count floats, eight per stroke (x0, y0, x1,
// y1 in points, red, green, blue, alpha 0-255). Valid until the next call.
const float *gc_wind(Globe *globe, size_t *count);
