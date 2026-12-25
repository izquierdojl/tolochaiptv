//! [`MpvVideoSurface`]: draws the video with the mpv render API in the UI's OpenGL context,
//! under the user interface (research.md R-02, R-04).

use std::ffi::{CStr, CString, c_void};
use std::num::NonZeroU32;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use glow::HasContext;
use libmpv2::Mpv;
use libmpv2::render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType};

use super::engine::Shared;
use crate::{
    EngineError, EngineEvent, FramebufferTarget, GlContextInfo, PhysicalSize, VideoSurface,
};

type ProcAddress = dyn Fn(&CStr) -> *const c_void;

/// The UI's `get_proc_address`, handed to mpv while its render context is created.
struct ProcLoader(*const ProcAddress);

fn resolve(loader: &ProcLoader, name: &str) -> *mut c_void {
    let Ok(name) = CString::new(name) else {
        return std::ptr::null_mut();
    };
    // SAFETY: mpv calls this only inside `mpv_render_context_create` (libmpv2 frees the init
    // parameters as soon as it returns), and `MpvVideoSurface::init` keeps the UI's
    // `get_proc_address` borrowed for that whole call.
    unsafe { (*loader.0)(&name).cast_mut() }
}

/// Draws the video of an [`super::MpvEngine`]. Lives on the UI render thread.
pub struct MpvVideoSurface {
    mpv: &'static Mpv,
    shared: Arc<Shared>,
    on_update: Arc<dyn Fn() + Send + Sync>,
    render: Option<RenderContext<'static>>,
    gl: Option<glow::Context>,
    rendered: bool,
    /// Debug builds: `TOLOCHA_VIDEO_CAPTURE` saves the composed window (video and interface)
    /// once, as PPM, some frames after the first one (validation without a screen grabber).
    capture: Option<Capture>,
}

#[derive(Debug)]
struct Capture {
    path: std::path::PathBuf,
    /// Frames still to render after the first one.
    frames_left: u32,
    started: bool,
    size: PhysicalSize,
}

impl std::fmt::Debug for MpvVideoSurface {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("MpvVideoSurface")
            .field("ready", &self.render.is_some())
            .finish_non_exhaustive()
    }
}

impl MpvVideoSurface {
    pub(super) fn new(
        mpv: &'static Mpv,
        shared: Arc<Shared>,
        on_update: Arc<dyn Fn() + Send + Sync>,
    ) -> Self {
        Self {
            mpv,
            shared,
            on_update,
            render: None,
            gl: None,
            rendered: false,
            capture: cfg!(debug_assertions)
                .then(|| std::env::var_os("TOLOCHA_VIDEO_CAPTURE"))
                .flatten()
                .map(|path| Capture {
                    path: path.into(),
                    frames_left: 50,
                    started: false,
                    size: PhysicalSize {
                        width: 0,
                        height: 0,
                    },
                }),
        }
    }
}

impl VideoSurface for MpvVideoSurface {
    fn init(&mut self, gl: &GlContextInfo<'_>) -> Result<(), EngineError> {
        let get_proc_address: &(dyn Fn(&CStr) -> *const c_void + '_) = gl.get_proc_address;
        // SAFETY: only the lifetime bound of the trait object changes; the pointer is used only
        // by `resolve`, during `create_render_context` below, while `gl` is still borrowed.
        let loader = ProcLoader(unsafe {
            std::mem::transmute::<*const (dyn Fn(&CStr) -> *const c_void + '_), *const ProcAddress>(
                get_proc_address,
            )
        });
        let mut render = self
            .mpv
            .create_render_context(vec![
                RenderParam::ApiType(RenderParamApiType::OpenGl),
                RenderParam::InitParams(OpenGLInitParams {
                    get_proc_address: resolve,
                    ctx: loader,
                }),
            ])
            .map_err(|err| {
                log::error!("mpv render context: {err}");
                EngineError::Internal
            })?;
        let on_update = Arc::clone(&self.on_update);
        render.set_update_callback(move || on_update());
        // SAFETY: the loader resolves functions of the context that is current on this thread
        // during this callback; the pointers stay valid as long as that context lives, and
        // `deinit` drops this context before the UI destroys it.
        let functions =
            unsafe { glow::Context::from_loader_function_cstr(|name| get_proc_address(name)) };
        self.gl = Some(functions);
        self.render = Some(render);
        self.shared.surface_attached.store(true, Ordering::SeqCst);
        log::info!("video surface ready");
        Ok(())
    }

    fn render(&mut self, fb: FramebufferTarget, size: PhysicalSize) {
        let (Some(render), Some(gl)) = (&self.render, &self.gl) else {
            return;
        };
        let width = i32::try_from(size.width).unwrap_or(i32::MAX);
        let height = i32::try_from(size.height).unwrap_or(i32::MAX);
        let saved = GlState::save(gl);
        let fbo = match fb.fbo {
            0 => saved.draw_framebuffer,
            fbo => i32::try_from(fbo).unwrap_or(0),
        };
        let result = render.render::<ProcLoader>(fbo, width, height, fb.flip_y);
        saved.restore(gl);
        if let Err(err) = result {
            log::warn!("mpv render failed: {err}");
            return;
        }
        self.rendered = true;
        if let Some(capture) = &mut self.capture {
            capture.size = size;
        }
        if self.shared.awaiting_frame.swap(false, Ordering::SeqCst) {
            if let Some(capture) = &mut self.capture {
                capture.started = true;
            }
            self.shared.emit(EngineEvent::FirstFrame {
                elapsed: self.shared.elapsed(),
            });
            self.shared.emit(EngineEvent::Playing);
        }
    }

    fn report_swap(&mut self) {
        if std::mem::take(&mut self.rendered)
            && let Some(render) = &self.render
        {
            render.report_swap();
            self.capture_frame();
        }
    }

    fn deinit(&mut self) {
        self.shared.surface_attached.store(false, Ordering::SeqCst);
        self.release();
        self.gl = None;
    }
}

impl Drop for MpvVideoSurface {
    fn drop(&mut self) {
        self.release();
    }
}

impl MpvVideoSurface {
    /// libmpv2 frees the callback before the context, and mpv may call it in between from a
    /// thread of its own. One that captures nothing has nothing to be freed.
    fn release(&mut self) {
        if let Some(mut render) = self.render.take() {
            render.set_update_callback(|| {});
        }
    }

    fn capture_frame(&mut self) {
        let (Some(capture), Some(gl)) = (&mut self.capture, &self.gl) else {
            return;
        };
        if !capture.started {
            return;
        }
        if capture.frames_left > 0 {
            capture.frames_left -= 1;
            return;
        }
        let PhysicalSize { width, height } = capture.size;
        let (Ok(w), Ok(h)) = (i32::try_from(width), i32::try_from(height)) else {
            return;
        };
        let mut pixels = vec![0u8; width as usize * height as usize * 4];
        // SAFETY: reads the bound framebuffer of the current context into a buffer of exactly
        // width × height RGBA pixels.
        unsafe {
            gl.pixel_store_i32(glow::PACK_ALIGNMENT, 1);
            gl.read_pixels(
                0,
                0,
                w,
                h,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut pixels)),
            );
        }
        let mut ppm = format!("P6\n{width} {height}\n255\n").into_bytes();
        // OpenGL rows go bottom to top.
        for row in pixels.chunks_exact(width as usize * 4).rev() {
            for px in row.as_chunks::<4>().0 {
                ppm.extend_from_slice(&px[..3]);
            }
        }
        match std::fs::write(&capture.path, ppm) {
            Ok(()) => log::info!("video capture saved"),
            Err(err) => log::warn!("video capture failed: {err}"),
        }
        self.capture = None;
    }
}

/// The OpenGL state mpv changes and the UI renderer expects unchanged.
struct GlState {
    draw_framebuffer: i32,
    read_framebuffer: i32,
    viewport: [i32; 4],
    scissor_box: [i32; 4],
    scissor_test: bool,
    blend: bool,
    blend_src_rgb: i32,
    blend_dst_rgb: i32,
    blend_src_alpha: i32,
    blend_dst_alpha: i32,
    blend_equation_rgb: i32,
    blend_equation_alpha: i32,
    depth_test: bool,
    stencil_test: bool,
    cull_face: bool,
    color_mask: [bool; 4],
    program: i32,
    active_texture: i32,
    texture_2d: i32,
    array_buffer: i32,
    vertex_array: Option<i32>,
    unpack_alignment: i32,
}

impl GlState {
    fn save(gl: &glow::Context) -> Self {
        // SAFETY: plain state queries on the context that is current on this (render) thread.
        unsafe {
            let mut viewport = [0; 4];
            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);
            let mut scissor_box = [0; 4];
            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor_box);
            let color_mask = gl.get_parameter_bool_array::<4>(glow::COLOR_WRITEMASK);
            Self {
                draw_framebuffer: gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING),
                read_framebuffer: gl.get_parameter_i32(glow::READ_FRAMEBUFFER_BINDING),
                viewport,
                scissor_box,
                scissor_test: gl.is_enabled(glow::SCISSOR_TEST),
                blend: gl.is_enabled(glow::BLEND),
                blend_src_rgb: gl.get_parameter_i32(glow::BLEND_SRC_RGB),
                blend_dst_rgb: gl.get_parameter_i32(glow::BLEND_DST_RGB),
                blend_src_alpha: gl.get_parameter_i32(glow::BLEND_SRC_ALPHA),
                blend_dst_alpha: gl.get_parameter_i32(glow::BLEND_DST_ALPHA),
                blend_equation_rgb: gl.get_parameter_i32(glow::BLEND_EQUATION_RGB),
                blend_equation_alpha: gl.get_parameter_i32(glow::BLEND_EQUATION_ALPHA),
                depth_test: gl.is_enabled(glow::DEPTH_TEST),
                stencil_test: gl.is_enabled(glow::STENCIL_TEST),
                cull_face: gl.is_enabled(glow::CULL_FACE),
                color_mask,
                program: gl.get_parameter_i32(glow::CURRENT_PROGRAM),
                active_texture: gl.get_parameter_i32(glow::ACTIVE_TEXTURE),
                texture_2d: gl.get_parameter_i32(glow::TEXTURE_BINDING_2D),
                array_buffer: gl.get_parameter_i32(glow::ARRAY_BUFFER_BINDING),
                vertex_array: (gl.version().major >= 3)
                    .then(|| gl.get_parameter_i32(glow::VERTEX_ARRAY_BINDING)),
                unpack_alignment: gl.get_parameter_i32(glow::UNPACK_ALIGNMENT),
            }
        }
    }

    fn restore(&self, gl: &glow::Context) {
        fn id(value: i32) -> Option<NonZeroU32> {
            u32::try_from(value).ok().and_then(NonZeroU32::new)
        }
        fn enable(gl: &glow::Context, cap: u32, on: bool) {
            // SAFETY: state change on the context current on this thread.
            unsafe {
                if on {
                    gl.enable(cap);
                } else {
                    gl.disable(cap);
                }
            }
        }
        let unsigned = |v: i32| u32::try_from(v).unwrap_or(0);
        // SAFETY: restores values queried from this same context in `save`.
        unsafe {
            gl.bind_framebuffer(
                glow::DRAW_FRAMEBUFFER,
                id(self.draw_framebuffer).map(glow::NativeFramebuffer),
            );
            gl.bind_framebuffer(
                glow::READ_FRAMEBUFFER,
                id(self.read_framebuffer).map(glow::NativeFramebuffer),
            );
            let [x, y, w, h] = self.viewport;
            gl.viewport(x, y, w, h);
            let [x, y, w, h] = self.scissor_box;
            gl.scissor(x, y, w, h);
            gl.blend_func_separate(
                unsigned(self.blend_src_rgb),
                unsigned(self.blend_dst_rgb),
                unsigned(self.blend_src_alpha),
                unsigned(self.blend_dst_alpha),
            );
            gl.blend_equation_separate(
                unsigned(self.blend_equation_rgb),
                unsigned(self.blend_equation_alpha),
            );
            let [r, g, b, a] = self.color_mask;
            gl.color_mask(r, g, b, a);
            gl.use_program(id(self.program).map(glow::NativeProgram));
            gl.active_texture(unsigned(self.active_texture));
            gl.bind_texture(
                glow::TEXTURE_2D,
                id(self.texture_2d).map(glow::NativeTexture),
            );
            gl.bind_buffer(
                glow::ARRAY_BUFFER,
                id(self.array_buffer).map(glow::NativeBuffer),
            );
            if let Some(vao) = self.vertex_array {
                gl.bind_vertex_array(id(vao).map(glow::NativeVertexArray));
            }
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, self.unpack_alignment);
        }
        enable(gl, glow::SCISSOR_TEST, self.scissor_test);
        enable(gl, glow::BLEND, self.blend);
        enable(gl, glow::DEPTH_TEST, self.depth_test);
        enable(gl, glow::STENCIL_TEST, self.stencil_test);
        enable(gl, glow::CULL_FACE, self.cull_face);
    }
}
