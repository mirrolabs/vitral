// SPDX-License-Identifier: AGPL-3.0-only
//! The programs the picture is drawn with: one for each kind of drawing
//! ([`Kind`]), so that what needs one texture fetch a pixel, the exact
//! picture over the whole canvas at every present, runs no code of the
//! upscaler or of the masks.

use web_sys::{WebGlProgram, WebGlRenderingContext as Gl, WebGlShader, WebGlUniformLocation};

use super::Refused;
use crate::shaders::{fragment, Kind, VERTEX};

/// A linked program and where its uniforms are; `None` for those its kind
/// does not have.
pub(super) struct Program {
    program: WebGlProgram,
    pub(super) place: Option<WebGlUniformLocation>,
    pub(super) swapped: Option<WebGlUniformLocation>,
    pub(super) blended: Option<WebGlUniformLocation>,
    pub(super) masked: Option<WebGlUniformLocation>,
    pub(super) mask_scale: Option<WebGlUniformLocation>,
    pub(super) video_size: Option<WebGlUniformLocation>,
    pub(super) video_texel: Option<WebGlUniformLocation>,
    pub(super) sharpen: Option<WebGlUniformLocation>,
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

/// The programs of a surface.
pub(super) struct Programs {
    /// Of the exact picture, the cursor and a video shown whole.
    pub(super) plain: Program,
    /// Of a video shown in the tiles its mask names.
    pub(super) masked: Program,
    /// Of a video coded smaller than it shows.
    pub(super) scaled: Program,
}

impl Programs {
    /// Compiles and links the three programs.
    pub(super) fn new(gl: &Gl) -> Result<Box<Self>, Refused> {
        Ok(Box::new(Self {
            scaled: Program::new(gl, Kind::Scaled)?,
            masked: Program::new(gl, Kind::Masked)?,
            plain: Program::new(gl, Kind::Plain)?,
        }))
    }
}

impl Program {
    /// The program of `kind`, its corners at attribute 0, the picture on
    /// texture unit 0 and a video's mask on unit 1. It is the program in
    /// use when this returns.
    fn new(gl: &Gl, kind: Kind) -> Result<Self, Refused> {
        let program = gl.create_program().ok_or(Refused::Failed("no program"))?;
        gl.attach_shader(&program, &shader(gl, Gl::VERTEX_SHADER, VERTEX)?);
        gl.attach_shader(&program, &shader(gl, Gl::FRAGMENT_SHADER, &fragment(kind))?);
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
        let at = |name: &str| gl.get_uniform_location(&program, name);
        gl.uniform1i(at("picture").as_ref(), 0);
        gl.uniform1i(at("mask").as_ref(), 1);
        Ok(Self {
            place: at("place"),
            swapped: at("swapped"),
            blended: at("blended"),
            masked: at("masked"),
            mask_scale: at("mask_scale"),
            video_size: at("video_size"),
            video_texel: at("video_texel"),
            sharpen: at("sharpen"),
            program,
        })
    }

    /// Draws with this program from now on, over `place`: its bottom-left
    /// and top-right corners, in the canvas's coordinates from -1 to 1; a
    /// texture of XRGB8888 in little-endian order if `swapped`.
    pub(super) fn draw_at(&self, gl: &Gl, place: (f32, f32, f32, f32), swapped: bool) {
        gl.use_program(Some(&self.program));
        gl.uniform4f(self.place.as_ref(), place.0, place.1, place.2, place.3);
        gl.uniform1i(self.swapped.as_ref(), i32::from(swapped));
    }
}
