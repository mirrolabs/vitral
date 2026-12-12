// SPDX-License-Identifier: AGPL-3.0-only
//! Bindings to `www/video.js` (WebCodecs `VideoDecoder` wrapper).

use js_sys::Uint8ClampedArray;
use wasm_bindgen::prelude::*;

#[wasm_bindgen(raw_module = "./video.js")]
extern "C" {
    /// Calls back with the codecs the browser decodes: bit n for protocol
    /// codec n, bit 8 + n where it decodes it in 4:4:4 in hardware.
    #[wasm_bindgen(js_name = probeCodecs)]
    pub(super) fn probe_codecs(callback: &js_sys::Function);

    /// What the decoders said since last asked, for the sender's log.
    #[wasm_bindgen(js_name = takeNotes)]
    pub(super) fn take_notes() -> js_sys::Array;

    pub(super) type VideoLayer;

    #[wasm_bindgen(constructor)]
    pub(super) fn new(
        codec: u8,
        yuv444: bool,
        width: u32,
        height: u32,
        on_picture: &js_sys::Function,
        on_error: &js_sys::Function,
    ) -> VideoLayer;

    /// Gives a frame to the decoder: its timestamp, which its picture will
    /// carry, or a negative number if it was not given.
    #[wasm_bindgen(method)]
    pub(super) fn decode(this: &VideoLayer, keyframe: bool, data: &[u8]) -> f64;

    /// Hands over only pictures of frames decoded from now on: those of
    /// frames given while the layer was hidden, which a decoder may still
    /// hold, are older than the picture shown and are closed unseen.
    #[wasm_bindgen(method, js_name = showFromNow)]
    pub(super) fn show_from_now(this: &VideoLayer);

    /// The decoded picture `frame` as RGBA bytes of the layer's size;
    /// closes it.
    #[wasm_bindgen(method)]
    pub(super) fn picture(this: &VideoLayer, frame: &JsValue) -> Uint8ClampedArray;

    #[wasm_bindgen(method)]
    pub(super) fn close(this: &VideoLayer);

    /// Reconfigures the decoder for a new coded size on the same display layer.
    #[wasm_bindgen(method)]
    pub(super) fn resize(this: &VideoLayer, width: u32, height: u32);

    /// How long the decoder took for the picture it last handed over, in
    /// milliseconds, from the frame given to the picture.
    #[wasm_bindgen(method, getter)]
    pub(super) fn took(this: &VideoLayer) -> f64;

    /// The most frames that waited in the decoder since last asked.
    #[wasm_bindgen(method, js_name = takePeak)]
    pub(super) fn take_peak(this: &VideoLayer) -> u32;

    /// True once a 4:4:4 layer's hardware decoder could not start or kept
    /// failing: it has no software fallback.
    #[wasm_bindgen(method, getter)]
    pub(super) fn unusable(this: &VideoLayer) -> bool;
}
