//! Video under the interface (research.md R-02): a [`VideoSurface`] draws into the window's
//! OpenGL framebuffer right before Slint draws the interface on top of it. The player view is
//! transparent where the video shows.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use slint::ComponentHandle;
use tolocha_player::{FramebufferTarget, GlApi, GlContextInfo, PhysicalSize, VideoSurface};

type Waiter = Box<dyn FnOnce()>;

/// Turns the video layer on and off; it only draws while the player is shown.
#[derive(Clone, Default)]
pub struct VideoLayer {
    active: Rc<Cell<bool>>,
    /// The renderer finished its setup (with or without video).
    settled: Rc<Cell<bool>>,
    frames: Rc<Cell<u32>>,
    first_frame: Rc<RefCell<Option<Waiter>>>,
    waiters: Rc<RefCell<Vec<Waiter>>>,
}

impl std::fmt::Debug for VideoLayer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VideoLayer")
            .field("active", &self.active.get())
            .field("settled", &self.settled.get())
            .finish_non_exhaustive()
    }
}

impl VideoLayer {
    /// Runs `f` once the renderer is set up: the engine must not open a stream before the
    /// surface exists, or it plays without picture. `f` always runs later, on the event loop,
    /// never inside this call: callers may hold the UI state, which `f` usually needs.
    pub fn when_ready(&self, f: impl FnOnce() + 'static) {
        if self.settled.get() {
            slint::Timer::single_shot(std::time::Duration::ZERO, f);
        } else {
            self.waiters.borrow_mut().push(Box::new(f));
        }
    }

    fn settle(&self) {
        self.settled.set(true);
        let waiters = std::mem::take(&mut *self.waiters.borrow_mut());
        if !waiters.is_empty() {
            // Outside the rendering callback, on the next turn of the event loop.
            slint::Timer::single_shot(std::time::Duration::ZERO, move || {
                for waiter in waiters {
                    waiter();
                }
            });
        }
    }

    /// Runs `f` on the event loop once the window has drawn its first frame.
    pub fn on_first_frame(&self, f: impl FnOnce() + 'static) {
        *self.first_frame.borrow_mut() = Some(Box::new(f));
    }

    /// Frames the window drew since the last call, for the diagnostic fps counter (SC-006).
    pub fn take_frames(&self) -> u32 {
        self.frames.take()
    }

    pub fn set_active(&self, active: bool) {
        self.active.set(active);
    }
    pub fn is_active(&self) -> bool {
        self.active.get()
    }
}

/// Asks for a redraw from any thread, without queueing more than one request at a time.
pub fn redraw_requester<C: ComponentHandle + 'static>(
    component: &C,
) -> impl Fn() + Send + Sync + 'static {
    let weak = component.as_weak();
    let pending = Arc::new(AtomicBool::new(false));
    move || {
        if pending.swap(true, Ordering::AcqRel) {
            return;
        }
        let weak = weak.clone();
        let flag = Arc::clone(&pending);
        let queued = slint::invoke_from_event_loop(move || {
            flag.store(false, Ordering::Release);
            if let Some(component) = weak.upgrade() {
                component.window().request_redraw();
            }
        });
        if queued.is_err() {
            pending.store(false, Ordering::Release);
        }
    }
}

/// Hooks `surface` into the window's rendering. Without an OpenGL renderer (software
/// rendering), the surface is never initialized and the video is not shown.
pub fn attach<C: ComponentHandle + 'static>(
    component: &C,
    mut surface: Box<dyn VideoSurface>,
) -> Result<VideoLayer, slint::SetRenderingNotifierError> {
    let layer = VideoLayer::default();
    let active = Rc::clone(&layer.active);
    let notify = layer.clone();
    let weak = component.as_weak();
    let mut ready = false;
    component
        .window()
        .set_rendering_notifier(move |state, api| match state {
            slint::RenderingState::RenderingSetup => {
                if let slint::GraphicsAPI::NativeOpenGL { get_proc_address } = api {
                    let info = GlContextInfo {
                        api: GlApi::OpenGl,
                        get_proc_address,
                    };
                    match surface.init(&info) {
                        Ok(()) => ready = true,
                        Err(err) => log::error!("video surface unavailable: {err}"),
                    }
                } else {
                    log::warn!("the renderer is not OpenGL: video cannot be shown");
                }
                notify.settle();
            }
            slint::RenderingState::BeforeRendering if ready && active.get() => {
                if let Some(component) = weak.upgrade() {
                    let size = component.window().size();
                    surface.render(
                        FramebufferTarget {
                            fbo: 0,
                            flip_y: true,
                        },
                        PhysicalSize {
                            width: size.width,
                            height: size.height,
                        },
                    );
                }
            }
            slint::RenderingState::AfterRendering => {
                notify.frames.set(notify.frames.get().saturating_add(1));
                if let Some(f) = notify.first_frame.borrow_mut().take() {
                    slint::Timer::single_shot(std::time::Duration::ZERO, f);
                }
                if ready {
                    surface.report_swap();
                }
            }
            slint::RenderingState::RenderingTeardown if ready => {
                surface.deinit();
                ready = false;
            }
            _ => {}
        })?;
    Ok(layer)
}
