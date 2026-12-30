//! JNI functions for the Android app's `app.globecraft.mobile.GlobeNative`, and the
//! frame's way onto the screen: copied into a `HardwareBuffer` the app draws as a
//! picture, in the same pass as the mesh and the names over it. (Through a `Surface` a
//! frame reached the screen by itself, and what belongs to it a refresh later.)
//!
//! shortcut: a CPU copy per frame (about 10 MB at 1080 × 2400); have the GPU draw into
//! the buffer itself if the copy ever matters.

use crate::Globe;
use jni_sys::{
    JNIEnv, jboolean, jclass, jdouble, jfloat, jfloatArray, jint, jintArray, jlong, jobject,
    jshortArray, jsize, jstring,
};
use ndk_sys::{
    AHardwareBuffer_Desc, AHardwareBuffer_UsageFlags, AHardwareBuffer_describe,
    AHardwareBuffer_fromHardwareBuffer, AHardwareBuffer_lock, AHardwareBuffer_unlock,
};
use std::ffi::{CStr, CString};

struct Host {
    globe: Globe,
}

/// Copies the newest frame to `target`, `width` × `height` pixels with `stride` bytes a
/// row. The frame fills its top left; one more column and row repeat its edge, for the
/// scaler. Answers the frame's width and height as the two halves of a number.
///
/// # Safety
/// `target` is valid for writes of `stride` × `height` bytes, `stride` at least 4 ×
/// `width`.
unsafe fn copy_frame(
    frame: &crate::Frame,
    target: *mut u8,
    (width, height, stride): (usize, usize, usize),
) -> jint {
    let (w, h) = (frame.width.min(width), frame.height.min(height));
    if frame.pixels.len() < frame.width * frame.height * 4 || w == 0 || h == 0 {
        return 0;
    }
    for y in 0..height.min(h + 1) {
        let row = &frame.pixels[y.min(h - 1) * frame.width * 4..][..w * 4];
        // SAFETY: row `y` of the target holds `width` pixels, at least `w`, and one more
        // where `w < width`.
        unsafe {
            let to = target.add(y * stride);
            std::ptr::copy_nonoverlapping(row.as_ptr(), to, w * 4);
            if w < width {
                std::ptr::copy_nonoverlapping(row[(w - 1) * 4..].as_ptr(), to.add(w * 4), 4);
            }
        }
    }
    ((w as jint) << 16) | h as jint
}

fn log(message: &str) {
    let (Ok(tag), Ok(text)) = (CString::new("GlobeCraft"), CString::new(message)) else {
        return;
    };
    // SAFETY: two NUL-terminated strings; 4 is ANDROID_LOG_INFO.
    unsafe { ndk_sys::__android_log_write(4, tag.as_ptr(), text.as_ptr()) };
}

/// # Safety
/// `handle` is 0 or a value `create` returned and `destroy` has not freed.
unsafe fn host<'a>(handle: jlong) -> Option<&'a mut Host> {
    // SAFETY: the caller's contract.
    unsafe { (handle as *mut Host).as_mut() }
}

/// # Safety
/// `env` is the calling thread's JNI environment and `s` a live Java string.
unsafe fn string(env: *mut JNIEnv, s: jstring) -> Option<String> {
    if s.is_null() {
        return None;
    }
    // SAFETY: the caller's contract; the characters are released before returning.
    unsafe {
        let functions = &**env;
        let chars = (functions.GetStringUTFChars?)(env, s, std::ptr::null_mut());
        if chars.is_null() {
            return None;
        }
        let text = CStr::from_ptr(chars).to_str().ok().map(str::to_owned);
        (functions.ReleaseStringUTFChars?)(env, s, chars);
        text
    }
}

/// Sends Rust panics to the run log and to logcat: the default hook writes to stderr,
/// which Android drops, so a panicking background task would fail without a trace.
fn log_panics() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        globecraft_data::run_log::install_panic_hook();
        let default = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            log(&format!("panic: {info}"));
            default(info);
        }));
    });
}

/// Hands the app's Context to rustls-platform-verifier, which reqwest uses to check server
/// certificates with Android's own trust store. Without it every TLS handshake panics.
///
/// # Safety
/// `env` is the calling thread's JNI environment and `context` a live
/// android.content.Context local reference of this native call.
unsafe fn trust_android_certificates(env: *mut JNIEnv, context: jobject) -> Result<(), String> {
    // SAFETY: the caller's contract; the reference stays owned by the JVM's call frame.
    let mut unowned = unsafe { jni::EnvUnowned::from_raw(env.cast()) };
    let outcome = unowned
        .with_env(|env| {
            // SAFETY: the caller's contract; no other wrapper owns this reference.
            let context = unsafe { jni::objects::JObject::from_raw(env, context.cast()) };
            rustls_platform_verifier::android::init_with_env(env, context)
        })
        .into_outcome();
    match outcome {
        jni::Outcome::Ok(()) => Ok(()),
        jni::Outcome::Err(error) => Err(error.to_string()),
        jni::Outcome::Panic(_) => Err("panicked".to_owned()),
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_create(
    env: *mut JNIEnv,
    _class: jclass,
    context: jobject,
    app_dir: jstring,
    memory_bytes: jlong,
    language: jstring,
) -> jlong {
    log_panics();
    // SAFETY: called by the JVM with its environment, a Context and a String argument.
    if let Err(error) = unsafe { trust_android_certificates(env, context) } {
        log(&format!("certificate checks could not start: {error}"));
        return 0;
    }
    // SAFETY: as above.
    let Some(dir) = (unsafe { string(env, app_dir) }) else {
        return 0;
    };
    // SAFETY: as above.
    let language = unsafe { string(env, language) }.unwrap_or_else(|| "en".to_owned());
    match Globe::new(dir.into(), memory_bytes.max(0) as u64, &language) {
        Ok(globe) => Box::into_raw(Box::new(Host { globe })) as jlong,
        Err(error) => {
            log(&format!("globe failed to start: {error}"));
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_destroy(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) {
    if handle != 0 {
        // SAFETY: from `Box::into_raw` in `create`; Kotlin drops its handle after this.
        drop(unsafe { Box::from_raw(handle as *mut Host) });
    }
}

/// Copies the newest frame into `buffer` (RGBA, writable by the CPU): its width << 16 |
/// its height, or 0 when it could not be written.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_frame(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    buffer: jobject,
) -> jint {
    let usage = AHardwareBuffer_UsageFlags::AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN;
    // SAFETY: `handle` from `create`; `buffer` is a live android.hardware.HardwareBuffer,
    // which the native one belongs to; between lock and unlock its pixels are ours.
    unsafe {
        let Some(host) = host(handle) else {
            return 0;
        };
        let native = AHardwareBuffer_fromHardwareBuffer(env.cast(), buffer.cast());
        if native.is_null() {
            return 0;
        }
        let mut is: AHardwareBuffer_Desc = std::mem::zeroed();
        AHardwareBuffer_describe(native, &mut is);
        let mut pixels = std::ptr::null_mut();
        if AHardwareBuffer_lock(native, usage.0 as u64, -1, std::ptr::null(), &mut pixels) != 0
            || pixels.is_null()
        {
            return 0;
        }
        let size = (
            is.width as usize,
            is.height as usize,
            is.stride as usize * 4,
        );
        let shown = copy_frame(host.globe.frame(), pixels.cast(), size);
        AHardwareBuffer_unlock(native, std::ptr::null_mut());
        shown
    }
}

/// As `frame`, into a direct `ByteBuffer` of `width` × `height` pixels: for devices
/// without such buffers.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_frameInto(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    buffer: jobject,
    width: jint,
    height: jint,
) -> jint {
    // SAFETY: `handle` from `create`; `buffer` is a live direct ByteBuffer, whose size is
    // checked before anything is written.
    unsafe {
        let (Some(host), Some(address), Some(capacity)) = (
            host(handle),
            (**env).GetDirectBufferAddress,
            (**env).GetDirectBufferCapacity,
        ) else {
            return 0;
        };
        let (width, height) = (width.max(0) as usize, height.max(0) as usize);
        let pixels = address(env, buffer);
        if pixels.is_null() || (capacity(env, buffer).max(0) as usize) < width * height * 4 {
            return 0;
        }
        copy_frame(
            host.globe.frame(),
            pixels.cast(),
            (width, height, width * 4),
        )
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_setSize(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    width: jint,
    height: jint,
    scale: jfloat,
) {
    // SAFETY: `handle` from `create`.
    if let Some(host) = unsafe { host(handle) } {
        host.globe
            .set_size(width.max(1) as usize, height.max(1) as usize, scale);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_pan(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    dx: jfloat,
    dy: jfloat,
) {
    // SAFETY: `handle` from `create`.
    if let Some(host) = unsafe { host(handle) } {
        host.globe.pan(dx, dy);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_pinch(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    scale: jfloat,
    x: jfloat,
    y: jfloat,
) {
    // SAFETY: `handle` from `create`.
    if let Some(host) = unsafe { host(handle) } {
        host.globe.pinch(scale, x, y);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_rotate(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    degrees: jfloat,
) {
    // SAFETY: `handle` from `create`.
    if let Some(host) = unsafe { host(handle) } {
        host.globe.rotate(degrees);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_tilt(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    degrees: jfloat,
) {
    // SAFETY: `handle` from `create`.
    if let Some(host) = unsafe { host(handle) } {
        host.globe.tilt(degrees);
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_setRelief(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    on: jboolean,
) {
    // SAFETY: `handle` from `create`.
    if let Some(host) = unsafe { host(handle) } {
        host.globe.set_relief(on != 0);
    }
}

/// `tick`'s answer: keep ticking.
const TICK_BUSY: jint = 1;
/// `tick`'s answer: a new frame is ready, with all that lies over it.
const TICK_NEW_FRAME: jint = 2;

/// One display refresh: asks for a frame if needed, takes a finished one. Returns
/// `TICK_BUSY` and `TICK_NEW_FRAME` as bits.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_tick(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) -> jint {
    // SAFETY: `handle` from `create`.
    let Some(host) = (unsafe { host(handle) }) else {
        return 0;
    };
    let mut answer = 0;
    if host.globe.tick() {
        answer |= TICK_NEW_FRAME;
    }
    if host.globe.busy() {
        answer |= TICK_BUSY;
    }
    answer
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_stats(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) -> jstring {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        java_string(env, &host.globe.stats())
    }
}

/// The run log's last part, for sharing (`Globe::log_tail`).
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_log(
    env: *mut JNIEnv,
    _class: jclass,
) -> jstring {
    // SAFETY: `env` is the calling thread's environment, given by the JVM.
    unsafe { java_string(env, &Globe::log_tail()) }
}

/// A Java string of `text`, made from UTF-16 (names in every script, emoji too:
/// `NewStringUTF` reads modified UTF-8 and cannot take them).
///
/// # Safety
/// `env` is the calling thread's JNI environment.
unsafe fn java_string(env: *mut JNIEnv, text: &str) -> jstring {
    let units: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: the caller's contract; `units` outlives the call, which copies it.
    unsafe {
        match (**env).NewString {
            Some(new) => new(env, units.as_ptr(), units.len() as jsize),
            None => std::ptr::null_mut(),
        }
    }
}

/// `Globe::call`: runs `name` with JSON `args`; its answer, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_call(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    name: jstring,
    args: jstring,
) -> jstring {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment and
    // `name`, `args` live strings or null.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        let Some(name) = string(env, name) else {
            return std::ptr::null_mut();
        };
        let args = string(env, args).unwrap_or_default();
        match host.globe.call(&name, &args) {
            Some(answer) => java_string(env, &answer),
            None => std::ptr::null_mut(),
        }
    }
}

/// The wind's strokes, moved on one step (`wind::STROKE_FLOATS` floats each), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_wind(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        float_array(env, &host.globe.wind_strokes())
    }
}

/// The land's edge against the sky (`Globe::land_edge`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_landEdge(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        float_array(env, host.globe.land_edge().edge())
    }
}

/// The mountains' outlines (`Globe::outlines`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_outlines(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        float_array(env, &host.globe.outlines())
    }
}

/// Street view's photo or a piece of it (`Globe::street_picture`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_streetPicture(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    piece: jint,
) -> jintArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        int_array(env, &host.globe.street_picture(piece))
    }
}

/// The pieces of street view's photo to hold (`Globe::street_pieces`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_streetPieces(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    yaw: jdouble,
    pitch: jdouble,
    field: jdouble,
    width: jfloat,
    height: jfloat,
) -> jintArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        let seen = crate::Seen {
            yaw_deg: yaw,
            pitch_deg: pitch,
            field_deg: field,
            width,
            height,
        };
        int_array(env, &host.globe.street_pieces(seen))
    }
}

/// Street view's photo as it is looked at (`Globe::street_mesh`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_streetMesh(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    piece: jint,
    yaw: jdouble,
    pitch: jdouble,
    field: jdouble,
    width: jfloat,
    height: jfloat,
    gone: jdouble,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        let seen = crate::Seen {
            yaw_deg: yaw,
            pitch_deg: pitch,
            field_deg: field,
            width,
            height,
        };
        float_array(env, &host.globe.street_mesh(piece, seen, gone))
    }
}

/// Street view's photo as an eye sees it in a viewer (`Globe::street_eye`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_streetEye(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    piece: jint,
    right: jboolean,
    yaw: jdouble,
    pitch: jdouble,
    roll: jdouble,
    width: jfloat,
    height: jfloat,
    per_mm: jfloat,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        let head = crate::Head {
            seen: crate::Seen {
                yaw_deg: yaw,
                pitch_deg: pitch,
                field_deg: 90.0,
                width,
                height,
            },
            roll_deg: roll,
            per_mm,
        };
        float_array(env, &host.globe.street_eye(piece, right != JNI_FALSE, head))
    }
}

/// The plan of the streets around the photo (`Globe::street_plan`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_streetPlan(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        float_array(env, &host.globe.street_plan())
    }
}

/// The arrows on the street (`Globe::street_arrows`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_streetArrows(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    yaw: jdouble,
    pitch: jdouble,
    field: jdouble,
    width: jfloat,
    height: jfloat,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        let seen = crate::Seen {
            yaw_deg: yaw,
            pitch_deg: pitch,
            field_deg: field,
            width,
            height,
        };
        float_array(env, &host.globe.street_arrows(seen))
    }
}

/// The bright satellites over a place (`Globe::sky_craft`), or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_skyCraft(
    env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
    lat: jdouble,
    lon: jdouble,
    height_m: jdouble,
    unix: jdouble,
    city_mcd: jdouble,
) -> jfloatArray {
    // SAFETY: `handle` from `create`; `env` is the calling thread's environment.
    unsafe {
        let Some(host) = host(handle) else {
            return std::ptr::null_mut();
        };
        let watcher = globecraft_render::night_sky::Watcher {
            through_ground: false,
            lat,
            lon,
            height_m,
            unix,
            city_mcd,
            gain: 0.0,
        };
        float_array(env, &host.globe.sky_craft(&watcher))
    }
}

/// The night sky over a place (`night::night_sky`), or null. It needs no globe: any
/// thread may ask.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_nightSky(
    env: *mut JNIEnv,
    _class: jclass,
    lat: jdouble,
    lon: jdouble,
    height_m: jdouble,
    unix: jdouble,
    city_mcd: jdouble,
    gain: jdouble,
    through_ground: jboolean,
    land: jfloatArray,
) -> jintArray {
    let watcher = globecraft_render::night_sky::Watcher {
        through_ground: through_ground != 0,
        lat,
        lon,
        height_m,
        unix,
        city_mcd,
        gain,
    };
    // SAFETY: `env` is the calling thread's environment.
    unsafe { int_array(env, &crate::night_sky(&watcher, &land_of(env, land))) }
}

/// The stars only a glass shows, about a direction (`night::faint_stars`), or null. It
/// needs no globe either.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_faintStars(
    env: *mut JNIEnv,
    _class: jclass,
    lat: jdouble,
    lon: jdouble,
    height_m: jdouble,
    unix: jdouble,
    city_mcd: jdouble,
    gain: jdouble,
    through_ground: jboolean,
    land: jfloatArray,
    bearing: jfloat,
    up: jfloat,
    radius: jdouble,
) -> jintArray {
    let watcher = globecraft_render::night_sky::Watcher {
        through_ground: through_ground != 0,
        lat,
        lon,
        height_m,
        unix,
        city_mcd,
        gain,
    };
    let about = globecraft_render::night_sky::Direction { bearing, up };
    // SAFETY: `env` is the calling thread's environment.
    unsafe {
        let land = land_of(env, land);
        int_array(env, &crate::faint_stars(&watcher, &land, about, radius))
    }
}

/// A body's disc drawn near (`night::close_up`), or null. It needs no globe either.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_closeUp(
    env: *mut JNIEnv,
    _class: jclass,
    lat: jdouble,
    lon: jdouble,
    unix: jdouble,
    body: jint,
    side: jint,
) -> jintArray {
    let (Ok(body), Ok(side)) = (usize::try_from(body), usize::try_from(side)) else {
        return std::ptr::null_mut();
    };
    // SAFETY: `env` is the calling thread's environment.
    unsafe { int_array(env, &crate::close_up(lat, lon, unix, body, side)) }
}

/// Lets go of the maps the discs were drawn from: some 40 MB.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_forgetMaps(
    _env: *mut JNIEnv,
    _class: jclass,
) {
    globecraft_render::close_up::forget_maps();
}

/// The land the app keeps (`landEdge`); flat for null.
///
/// # Safety
/// `env` is the calling thread's environment, `array` one of its arrays or null.
unsafe fn land_of(env: *mut JNIEnv, array: jfloatArray) -> globecraft_render::horizon::Land {
    let mut edge = Vec::new();
    // SAFETY: as promised; as much is copied as the array and `edge` hold.
    unsafe {
        let functions = &**env;
        if !array.is_null()
            && let (Some(length), Some(get)) =
                (functions.GetArrayLength, functions.GetFloatArrayRegion)
        {
            edge = vec![0.0; length(env, array).max(0) as usize];
            get(env, array, 0, edge.len() as jsize, edge.as_mut_ptr());
        }
    }
    globecraft_render::horizon::Land::new(edge)
}

/// `values` as a Java array, or null.
///
/// # Safety
/// `env` is the calling thread's environment.
unsafe fn int_array(env: *mut JNIEnv, values: &[i32]) -> jintArray {
    // SAFETY: as promised; the array is as long as what is copied into it.
    unsafe {
        let functions = &**env;
        let (Some(new), Some(set)) = (functions.NewIntArray, functions.SetIntArrayRegion) else {
            return std::ptr::null_mut();
        };
        let array = new(env, values.len() as jsize);
        if !array.is_null() && !values.is_empty() {
            set(env, array, 0, values.len() as jsize, values.as_ptr());
        }
        array
    }
}

/// `values` as a Java array, or null.
///
/// # Safety
/// `env` is the calling thread's environment.
unsafe fn float_array(env: *mut JNIEnv, values: &[f32]) -> jfloatArray {
    // SAFETY: as the caller promises; the array is as long as what is copied into it.
    unsafe {
        let functions = &**env;
        let (Some(new), Some(set)) = (functions.NewFloatArray, functions.SetFloatArrayRegion)
        else {
            return std::ptr::null_mut();
        };
        let array = new(env, values.len() as jsize);
        if !array.is_null() && !values.is_empty() {
            set(env, array, 0, values.len() as jsize, values.as_ptr());
        }
        array
    }
}

/// How many parts the mesh over the globe has.
#[unsafe(no_mangle)]
pub extern "system" fn Java_app_globecraft_mobile_GlobeNative_meshParts(
    _env: *mut JNIEnv,
    _class: jclass,
    handle: jlong,
) -> jint {
    // SAFETY: `handle` from `create`.
    unsafe { host(handle) }.map_or(0, |host| host.globe.mesh().parts.len() as jint)
}

/// A JNI function handing over one list of a part of the mesh, or null.
macro_rules! mesh_list {
    ($name:ident, $array:ty, $new:ident, $set:ident, $list:ident) => {
        #[unsafe(no_mangle)]
        pub extern "system" fn $name(
            env: *mut JNIEnv,
            _class: jclass,
            handle: jlong,
            part: jint,
        ) -> $array {
            // SAFETY: `handle` from `create`; `env` is the calling thread's environment;
            // the new array is as long as the list copied into it.
            unsafe {
                let list = host(handle)
                    .and_then(|host| host.globe.mesh().parts.get(part.max(0) as usize))
                    .map(|part| &part.$list);
                let (Some(list), Some(new), Some(set)) = (list, (**env).$new, (**env).$set) else {
                    return std::ptr::null_mut();
                };
                let array = new(env, list.len() as jsize);
                if !array.is_null() {
                    set(env, array, 0, list.len() as jsize, list.as_ptr());
                }
                array
            }
        }
    };
}
mesh_list!(
    Java_app_globecraft_mobile_GlobeNative_meshPositions,
    jfloatArray,
    NewFloatArray,
    SetFloatArrayRegion,
    positions
);
mesh_list!(
    Java_app_globecraft_mobile_GlobeNative_meshColours,
    jintArray,
    NewIntArray,
    SetIntArrayRegion,
    colours
);
mesh_list!(
    Java_app_globecraft_mobile_GlobeNative_meshIndices,
    jshortArray,
    NewShortArray,
    SetShortArrayRegion,
    indices
);
