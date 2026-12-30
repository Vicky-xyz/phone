pub mod color;
pub mod dsp;
pub mod lyrics;
pub mod sort;

use jni::objects::{JByteArray, JClass, JFloatArray, JIntArray, JString};
use jni::sys::{jboolean, jfloat, jfloatArray, jint, jintArray, jlong, jstring, JNI_TRUE};
use jni::JNIEnv;
use std::collections::HashMap;

fn get_str(env: &mut JNIEnv, s: JString) -> String {
    env.get_string(&s).map(|js| js.into()).unwrap_or_default()
}

fn to_jstr(env: &mut JNIEnv, s: &str) -> jstring {
    env.new_string(s)
        .map(|js| js.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

#[no_mangle]
pub extern "system" fn Java_com_moon_player_MoonCore_nativeSortAndFilter(
    mut env: JNIEnv,
    _class: JClass,
    songs_json: JString,
    plays_json: JString,
    query: JString,
    mode: jint,
    desc: jboolean,
    folder_view: jboolean,
) -> jstring {
    let sj = get_str(&mut env, songs_json);
    let pj = get_str(&mut env, plays_json);
    let q = get_str(&mut env, query);

    let songs: Vec<sort::SongMeta> = serde_json::from_str(&sj).unwrap_or_default();
    let plays: HashMap<String, i32> = serde_json::from_str(&pj).unwrap_or_default();
    let ordered = sort::filter_and_sort(
        &songs,
        &plays,
        &q,
        mode,
        desc == JNI_TRUE,
        folder_view == JNI_TRUE,
    );
    let out = serde_json::to_string(&ordered).unwrap_or_else(|_| "[]".to_string());
    to_jstr(&mut env, &out)
}

#[no_mangle]
pub extern "system" fn Java_com_moon_player_MoonCore_nativeParseLrc(
    mut env: JNIEnv,
    _class: JClass,
    raw: JString,
) -> jstring {
    let input = get_str(&mut env, raw);
    let parsed = lyrics::parse_lrc(&input);
    let out = serde_json::to_string(&parsed).unwrap_or_else(|_| "[]".to_string());
    to_jstr(&mut env, &out)
}

#[no_mangle]
pub extern "system" fn Java_com_moon_player_MoonCore_nativeLyricKey(
    mut env: JNIEnv,
    _class: JClass,
    uri: JString,
) -> jstring {
    let input = get_str(&mut env, uri);
    let key = lyrics::lyric_key(&input);
    to_jstr(&mut env, &key)
}

#[no_mangle]
pub extern "system" fn Java_com_moon_player_MoonCore_nativeDominantColor(
    env: JNIEnv,
    _class: JClass,
    pixels: JIntArray,
) -> jint {
    let len = env.get_array_length(&pixels).unwrap_or(0) as usize;
    let mut buf = vec![0i32; len];
    if len > 0 {
        let _ = env.get_int_array_region(&pixels, 0, &mut buf);
    }
    color::dominant_color(&buf)
}

#[no_mangle]
pub extern "system" fn Java_com_moon_player_MoonCore_nativeProcessFft(
    env: JNIEnv,
    _class: JClass,
    fft: JByteArray,
    smooth: JFloatArray,
) -> jfloatArray {
    let flen = env.get_array_length(&fft).unwrap_or(0) as usize;
    let mut fbuf = vec![0i8; flen];
    if flen > 0 {
        let _ = env.get_byte_array_region(&fft, 0, &mut fbuf);
    }
    let slen = env.get_array_length(&smooth).unwrap_or(0) as usize;
    let mut sbuf = vec![0.0f32; slen];
    if slen > 0 {
        let _ = env.get_float_array_region(&smooth, 0, &mut sbuf);
    }
    let res = dsp::process_fft(&fbuf, &mut sbuf);
    if slen > 0 {
        let _ = env.set_float_array_region(&smooth, 0, &sbuf);
    }
    match env.new_float_array(res.len() as i32) {
        Ok(arr) => {
            let _ = env.set_float_array_region(&arr, 0, &res);
            arr.into_raw()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_moon_player_MoonCore_nativeInterpolateEq(
    env: JNIEnv,
    _class: JClass,
    preset_idx: jint,
    num_bands: jint,
    min_mb: jint,
    max_mb: jint,
) -> jintArray {
    let res = dsp::interpolate_eq(
        preset_idx.max(0) as usize,
        num_bands.max(0) as usize,
        min_mb,
        max_mb,
    );
    match env.new_int_array(res.len() as i32) {
        Ok(arr) => {
            let _ = env.set_int_array_region(&arr, 0, &res);
            arr.into_raw()
        }
        Err(_) => std::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "system" fn Java_com_moon_player_MoonCore_nativeComputeVolume(
    _env: JNIEnv,
    _class: JClass,
    pos_ms: jlong,
    dur_ms: jlong,
    fade_ms: jlong,
    sleep_left_ms: jlong,
    is_playing: jboolean,
) -> jfloat {
    dsp::compute_volume(pos_ms, dur_ms, fade_ms, sleep_left_ms, is_playing == JNI_TRUE)
}
