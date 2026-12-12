// SPDX-License-Identifier: AGPL-3.0-only
//! Drawing with WebGL. The picture is kept in a texture of the output's size;
//! each changed area is uploaded as the receiver core holds it, XRGB8888 in
//! little-endian order, and the shader puts the colours in place: the CPU
//! converts nothing. Video layers drawn straight have a texture each, filled
//! by the decoder's pictures without leaving the GPU, drawn over the
//! picture at their place. The lossless picture is always drawn first, so a
//! video layer that is not ready yet never opens a black hole.

mod cursor;
mod mask;

use crate::convert::is_software;
use crate::shaders::{cas_amount, texel_step, FRAGMENT, VERTEX};
use std::collections::BTreeMap;
use vitral_proto::Rect;
use wasm_bindgen::JsCast;

use wasm_bindgen::prelude::*;
use web_sys::{
    Document, HtmlCanvasElement, WebGlBuffer, WebGlProgram, WebGlRenderingContext as Gl,
    WebGlShader, WebGlTexture, WebGlUniformLocation,
};

#[wasm_bindgen(raw_module = "./video.js")]
extern "C" {
    /// Puts a decoded picture in a texture, at the picture's size, and
    /// closes it.
    #[wasm_bindgen(js_name = uploadFrame)]
    fn upload_frame(gl: &Gl, texture: &WebGlTexture, frame: &JsValue);
}

/// The coded picture size of a `VideoFrame`, read before it is closed.
fn frame_size(frame: &JsValue, fallback: Rect) -> (u32, u32) {
    let prop = |name: &str| {
        js_sys::Reflect::get(frame, &name.into())
            .ok()
            .and_then(|v| v.as_f64())
            .filter(|&n| n >= 2.0 && n.is_finite())
            .map(|n| n as u32)
    };
    let w = prop("displayWidth")
        .or_else(|| prop("codedWidth"))
        .unwrap_or(fallback.w);
    let h = prop("displayHeight")
        .or_else(|| prop("codedHeight"))
        .unwrap_or(fallback.h);
    (w, h)
}

/// `UNMASKED_RENDERER_WEBGL` of the `WEBGL_debug_renderer_info` extension.
const UNMASKED_RENDERER: u32 = 0x9246;

/// The texture side WebGL must offer to be used: 4096 holds a 4K screen
/// (3840 by 2160) and the screens of tablets and phones. Some GPUs offer no
/// more in a browser (a tablet's Adreno 640: 4096), and were refused when
/// 8192 was asked, drawing on the slower 2D canvas. A larger output reloads
/// the page with the canvas renderer ([`reload_with_canvas`]).
pub const MIN_TEXTURE: u32 = 4096;

/// Reloads the page with the canvas renderer, keeping the address's
/// fragment, which names the sender: for an output larger than WebGL's
/// textures.
pub fn reload_with_canvas(window: &web_sys::Window) {
    let location = window.location();
    let fragment = location.hash().unwrap_or_default();
    let _ = location.replace(&format!("?renderer=2d{fragment}"));
}

/// A canvas drawn with WebGL.
pub struct Surface {
    gl: Gl,
    program: WebGlProgram,
    texture: WebGlTexture,
    place: Option<WebGlUniformLocation>,
    swapped: Option<WebGlUniformLocation>,
    blended: Option<WebGlUniformLocation>,
    masked: Option<WebGlUniformLocation>,
    mask_scale: Option<WebGlUniformLocation>,
    video_size: Option<WebGlUniformLocation>,
    video_texel: Option<WebGlUniformLocation>,
    sharpen: Option<WebGlUniformLocation>,
    _corners: WebGlBuffer,
    size: (u32, u32),
    max_texture: u32,
    /// Video layers drawn straight: texture, display place, and coded size.
    videos: BTreeMap<u32, (WebGlTexture, Rect, (u32, u32))>,
    /// Where video layers drawn straight show, if a mask says it.
    masks: BTreeMap<u32, mask::Mask>,
    /// The cursor's picture (RGBA, straight alpha) and size, drawn again
    /// over the videos where the picture includes it.
    cursor: Option<(WebGlTexture, (u32, u32))>,
    cursor_at: Option<(i32, i32)>,
    /// How many pixels of the picture each of the cursor's takes, its hot
    /// spot, around which it grows, and where that is on the picture's own
    /// pixels ([`Surface::zoom_cursor`]).
    cursor_zoom: (f32, (f32, f32), (f32, f32)),
}

/// A texture for pictures of `filter`ed size.
fn texture(gl: &Gl, filter: u32) -> Result<WebGlTexture, Refused> {
    let texture = gl.create_texture().ok_or(Refused::Failed("no texture"))?;
    gl.bind_texture(Gl::TEXTURE_2D, Some(&texture));
    for (name, value) in [
        (Gl::TEXTURE_MIN_FILTER, filter),
        (Gl::TEXTURE_MAG_FILTER, filter),
        (Gl::TEXTURE_WRAP_S, Gl::CLAMP_TO_EDGE),
        (Gl::TEXTURE_WRAP_T, Gl::CLAMP_TO_EDGE),
    ] {
        gl.tex_parameteri(Gl::TEXTURE_2D, name, value as i32);
    }
    Ok(texture)
}

/// Why WebGL is not used.
#[derive(Debug, PartialEq, Eq)]
pub enum Refused {
    /// The browser offers no WebGL.
    Unavailable,
    /// WebGL runs on the processor, which is slower than the canvas.
    Software(String),
    /// The GPU's textures are too small for every output.
    SmallTextures(u32),
    /// Setting WebGL up failed.
    Failed(&'static str),
}

fn shader(gl: &Gl, kind: u32, source: &str) -> Result<WebGlShader, Refused> {
    let shader = gl.create_shader(kind).ok_or(Refused::Failed("no shader"))?;
    gl.shader_source(&shader, source);
    gl.compile_shader(&shader);
    let compiled = gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false);
    compiled
        .then_some(shader)
        .ok_or(Refused::Failed("a shader did not compile"))
}

fn context(canvas: &HtmlCanvasElement, hints: &js_sys::Object) -> Option<Gl> {
    canvas
        .get_context_with_context_options("webgl", hints)
        .ok()
        .flatten()
        .and_then(|c| c.dyn_into().ok())
}

/// The largest texture side `gl` allows, if it runs on a GPU or
/// `allow_software`.
fn check(gl: &Gl, allow_software: bool) -> Result<u32, Refused> {
    let renderer = gl
        .get_extension("WEBGL_debug_renderer_info")
        .ok()
        .flatten()
        .and_then(|_| gl.get_parameter(UNMASKED_RENDERER).ok())
        .or_else(|| gl.get_parameter(Gl::RENDERER).ok())
        .and_then(|v| v.as_string())
        .unwrap_or_default();
    if !allow_software && is_software(&renderer) {
        return Err(Refused::Software(renderer));
    }
    let max_texture = gl
        .get_parameter(Gl::MAX_TEXTURE_SIZE)
        .ok()
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as u32;
    if max_texture < MIN_TEXTURE {
        return Err(Refused::SmallTextures(max_texture));
    }
    Ok(max_texture)
}

/// Whether WebGL should draw, tried on a canvas of its own: a canvas that
/// once had a WebGL context can never have a 2D one.
pub fn probe(document: &Document, allow_software: bool) -> Result<(), Refused> {
    let canvas: HtmlCanvasElement = document
        .create_element("canvas")
        .ok()
        .and_then(|c| c.dyn_into().ok())
        .ok_or(Refused::Unavailable)?;
    let gl =
        context(&canvas, &js_sys::Object::new()).ok_or_else(|| remember(Refused::Unavailable))?;
    check(&gl, allow_software).map(|_| ()).map_err(remember)
}

thread_local! {
    /// Why WebGL was last refused, for the sender's log ([`why_not`]).
    static REFUSED: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

/// Notes why WebGL is refused, and passes the refusal on.
fn remember(refused: Refused) -> Refused {
    let why = match &refused {
        Refused::Unavailable => "the browser offers no WebGL".to_string(),
        Refused::Software(renderer) => format!("WebGL runs on the processor ({renderer})"),
        Refused::SmallTextures(n) => {
            format!("the GPU's textures reach {n} pixels, not {MIN_TEXTURE}")
        }
        Refused::Failed(what) => format!("WebGL could not be set up: {what}"),
    };
    REFUSED.with(|r| *r.borrow_mut() = Some(why));
    refused
}

/// Why the page draws with a 2D canvas (`rgba`), for the sender's log: the
/// address `search` asked for it, or WebGL was refused, and why; empty with
/// WebGL.
pub fn why_not(rgba: bool, search: &str) -> String {
    if !rgba {
        return String::new();
    }
    if search.contains("renderer=2d") {
        return "?renderer=2d is in the address (asked, or WebGL could not take the \
                picture's size)"
            .into();
    }
    REFUSED
        .with(|r| r.borrow().clone())
        .unwrap_or_else(|| "no reason known".into())
}

impl Surface {
    /// WebGL on `canvas`, after [`probe`] accepted it. `hints` are the
    /// context's attributes.
    pub fn new(canvas: &HtmlCanvasElement, hints: &js_sys::Object) -> Result<Self, Refused> {
        Self::make(canvas, hints).map_err(remember)
    }

    fn make(canvas: &HtmlCanvasElement, hints: &js_sys::Object) -> Result<Self, Refused> {
        let gl = context(canvas, hints).ok_or(Refused::Unavailable)?;
        let max_texture = check(&gl, true)?;
        // Black until the first picture is drawn, whatever the browser
        // gives a new drawing buffer.
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        let program = gl.create_program().ok_or(Refused::Failed("no program"))?;
        gl.attach_shader(&program, &shader(&gl, Gl::VERTEX_SHADER, VERTEX)?);
        gl.attach_shader(&program, &shader(&gl, Gl::FRAGMENT_SHADER, FRAGMENT)?);
        gl.bind_attrib_location(&program, 0, "corner");
        gl.link_program(&program);
        if !gl
            .get_program_parameter(&program, Gl::LINK_STATUS)
            .as_bool()
            .unwrap_or(false)
        {
            return Err(Refused::Failed("the program did not link"));
        }
        gl.use_program(Some(&program));

        // Two triangles over the whole canvas.
        let corners = gl.create_buffer().ok_or(Refused::Failed("no buffer"))?;
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&corners));
        let points: [f32; 8] = [-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, 1.0, 1.0];
        let bytes: Vec<u8> = points.iter().flat_map(|f| f.to_le_bytes()).collect();
        gl.buffer_data_with_u8_array(Gl::ARRAY_BUFFER, &bytes, Gl::STATIC_DRAW);
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 2, Gl::FLOAT, false, 0, 0);

        let texture = texture(&gl, Gl::LINEAR)?;
        gl.pixel_storei(Gl::UNPACK_ALIGNMENT, 4);
        let place = gl.get_uniform_location(&program, "place");
        let swapped = gl.get_uniform_location(&program, "swapped");
        let blended = gl.get_uniform_location(&program, "blended");
        let masked = gl.get_uniform_location(&program, "masked");
        let mask_scale = gl.get_uniform_location(&program, "mask_scale");
        let video_size = gl.get_uniform_location(&program, "video_size");
        let video_texel = gl.get_uniform_location(&program, "video_texel");
        let sharpen = gl.get_uniform_location(&program, "sharpen");
        // The picture on texture unit 0, a video's mask on unit 1.
        gl.uniform1i(gl.get_uniform_location(&program, "picture").as_ref(), 0);
        gl.uniform1i(gl.get_uniform_location(&program, "mask").as_ref(), 1);
        Ok(Self {
            gl,
            program,
            texture,
            place,
            swapped,
            blended,
            masked,
            mask_scale,
            video_size,
            video_texel,
            sharpen,
            _corners: corners,
            size: (0, 0),
            max_texture,
            videos: BTreeMap::new(),
            masks: BTreeMap::new(),
            cursor: None,
            cursor_at: None,
            cursor_zoom: (1.0, (0.0, 0.0), (0.0, 0.0)),
        })
    }

    /// Makes the picture `width` by `height`, black. False if the GPU's
    /// textures are too small for it.
    pub fn resize(&mut self, width: u32, height: u32) -> bool {
        if width > self.max_texture || height > self.max_texture {
            return false;
        }
        let gl = &self.gl;
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.texture));
        let black = vec![0u8; width as usize * height as usize * 4];
        let _ = gl.tex_image_2d_with_i32_and_i32_and_i32_and_format_and_type_and_opt_u8_array(
            Gl::TEXTURE_2D,
            0,
            Gl::RGBA as i32,
            width as i32,
            height as i32,
            0,
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            Some(&black),
        );
        gl.viewport(0, 0, width as i32, height as i32);
        gl.clear(Gl::COLOR_BUFFER_BIT);
        self.size = (width, height);
        for (texture, _, _) in std::mem::take(&mut self.videos).into_values() {
            gl.delete_texture(Some(&texture));
        }
        for mask in std::mem::take(&mut self.masks).into_values() {
            gl.delete_texture(Some(&mask.texture));
        }
        true
    }

    /// Shows a decoded picture of video layer `layer` at `area`, straight
    /// from the decoder, and closes it.
    pub fn show_video(&mut self, layer: u32, area: Rect, frame: &JsValue) {
        let texture = match self.videos.remove(&layer) {
            Some((texture, _, _)) => texture,
            None => match texture(&self.gl, Gl::LINEAR) {
                Ok(t) => t,
                Err(_) => return,
            },
        };
        let coded = frame_size(frame, area);
        upload_frame(&self.gl, &texture, frame);
        self.videos.insert(layer, (texture, area, coded));
    }

    /// Video layer `layer` moved to `area`.
    pub fn place_video(&mut self, layer: u32, area: Rect) {
        if let Some((_, place, _)) = self.videos.get_mut(&layer) {
            *place = area;
        }
    }

    /// Video layer `layer` is no longer drawn straight.
    pub fn drop_video(&mut self, layer: u32) {
        if let Some((texture, _, _)) = self.videos.remove(&layer) {
            self.gl.delete_texture(Some(&texture));
        }
        self.set_video_mask(layer, 0, 0, 0, &[]);
    }

    /// Puts `pixels` (XRGB8888 in little-endian order, `area.w` by `area.h`)
    /// at `area` of the picture. The pixels go from the JavaScript array to
    /// the GPU, never through this module's memory.
    pub fn draw(&self, area: Rect, pixels: &js_sys::Uint8Array) {
        let gl = &self.gl;
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.texture));
        let _ = gl.tex_sub_image_2d_with_i32_and_i32_and_u32_and_type_and_opt_array_buffer_view(
            Gl::TEXTURE_2D,
            0,
            area.x as i32,
            area.y as i32,
            area.w as i32,
            area.h as i32,
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            Some(pixels),
        );
    }

    /// Presents the current picture, video layers, and GPU cursor.
    pub fn present(&self) {
        self.show();
    }

    /// Draws the lossless picture, then the videos over it, then the cursor.
    /// The picture is never cut out under a video: until a decoded picture
    /// arrives, and if a decoder fails, the desktop already there stays.
    fn show(&self) {
        let gl = &self.gl;
        gl.use_program(Some(&self.program));
        gl.uniform4f(self.place.as_ref(), -1.0, -1.0, 1.0, 1.0);
        gl.uniform1i(self.swapped.as_ref(), 1);
        gl.uniform1f(self.sharpen.as_ref(), 0.0);
        gl.bind_texture(Gl::TEXTURE_2D, Some(&self.texture));
        gl.disable(Gl::SCISSOR_TEST);
        gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);
        let (w, h) = (self.size.0.max(1) as f32, self.size.1.max(1) as f32);
        gl.uniform1i(self.swapped.as_ref(), 0);
        for (layer, (texture, r, coded)) in &self.videos {
            let (x0, x1) = (
                r.x as f32 / w * 2.0 - 1.0,
                (r.x + r.w) as f32 / w * 2.0 - 1.0,
            );
            let (top, bottom) = (
                1.0 - r.y as f32 / h * 2.0,
                1.0 - (r.y + r.h) as f32 / h * 2.0,
            );
            gl.uniform4f(self.place.as_ref(), x0, bottom, x1, top);
            let amount = cas_amount(*coded, *r);
            if amount > 0.0 {
                let (tx, ty) = texel_step(*coded);
                gl.uniform2f(self.video_size.as_ref(), coded.0 as f32, coded.1 as f32);
                gl.uniform2f(self.video_texel.as_ref(), tx, ty);
                gl.uniform1f(self.sharpen.as_ref(), amount);
            }
            let mask = self.masks.get(layer);
            if let Some(mask) = mask {
                // Only the tiles its mask names.
                gl.active_texture(Gl::TEXTURE1);
                gl.bind_texture(Gl::TEXTURE_2D, Some(&mask.texture));
                gl.active_texture(Gl::TEXTURE0);
                let (sx, sy) = mask.scale(*r);
                gl.uniform2f(self.mask_scale.as_ref(), sx, sy);
                gl.uniform1i(self.masked.as_ref(), 1);
            }
            gl.bind_texture(Gl::TEXTURE_2D, Some(texture));
            gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);
            if mask.is_some() {
                gl.uniform1i(self.masked.as_ref(), 0);
            }
            if amount > 0.0 {
                gl.uniform1f(self.sharpen.as_ref(), 0.0);
            }
        }
        self.show_cursor();
    }

    /// The picture as shown, RGBA, top row first; for tests.
    pub fn read(&self) -> Vec<u8> {
        let (w, h) = self.size;
        self.show();
        let mut flipped = vec![0u8; w as usize * h as usize * 4];
        let _ = self.gl.read_pixels_with_opt_u8_array(
            0,
            0,
            w as i32,
            h as i32,
            Gl::RGBA,
            Gl::UNSIGNED_BYTE,
            Some(&mut flipped),
        );
        // WebGL reads from the bottom row up.
        let row = w as usize * 4;
        flipped.chunks_exact(row).rev().flatten().copied().collect()
    }

    /// True once the browser took the GPU away, as when a tablet sleeps.
    pub fn lost(&self) -> bool {
        self.gl.is_context_lost()
    }
}
