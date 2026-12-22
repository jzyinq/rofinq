//! The overlay on the screen. An invisible surface covers the whole screen, so
//! that a click outside the window closes it, and the window is on top of that.
//!
//! Desktops without layer-shell, such as GNOME, get a transparent maximized
//! window instead.

use std::io::Read;
use std::os::unix::net::UnixListener;
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use smithay_client_toolkit as sctk;

use sctk::activation::{ActivationHandler, ActivationState, RequestData};
use sctk::compositor::{CompositorHandler, CompositorState, FrameCallbackData};
use sctk::data_device_manager::data_device::{DataDevice, DataDeviceHandler};
use sctk::data_device_manager::data_offer::{DataOfferHandler, DragOffer};
use sctk::data_device_manager::{
    DataDeviceManagerState, WritePipe, data_source::DataSourceHandler,
};
use sctk::dispatch2::Dispatch2;
use sctk::output::{OutputHandler, OutputState};
use sctk::reexports::calloop::channel::{self, Sender};
use sctk::reexports::calloop::generic::Generic;
use sctk::reexports::calloop::{EventLoop, Interest, LoopHandle, Mode, PostAction};
use sctk::reexports::calloop_wayland_source::WaylandSource;
use sctk::reexports::client::globals::registry_queue_init;
use sctk::reexports::client::protocol::wl_data_device::WlDataDevice;
use sctk::reexports::client::protocol::wl_data_device_manager::DndAction;
use sctk::reexports::client::protocol::wl_data_source::WlDataSource;
use sctk::reexports::client::protocol::wl_keyboard::WlKeyboard;
use sctk::reexports::client::protocol::wl_output::{Transform, WlOutput};
use sctk::reexports::client::protocol::wl_pointer::WlPointer;
use sctk::reexports::client::protocol::wl_seat::WlSeat;
use sctk::reexports::client::protocol::wl_shm::Format;
use sctk::reexports::client::protocol::wl_subsurface::WlSubsurface;
use sctk::reexports::client::protocol::wl_surface::WlSurface;
use sctk::reexports::client::{Connection, Proxy, QueueHandle};
use sctk::reexports::protocols::wp::fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1;
use sctk::reexports::protocols::wp::fractional_scale::v1::client::wp_fractional_scale_v1::{
    self, WpFractionalScaleV1,
};
use sctk::reexports::protocols::wp::viewporter::client::wp_viewport::WpViewport;
use sctk::reexports::protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use sctk::registry::{ProvidesRegistryState, RegistryState};
use sctk::seat::keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers, RawModifiers};
use sctk::seat::pointer::{BTN_LEFT, PointerEvent, PointerEventKind, PointerHandler};
use sctk::seat::{Capability, SeatHandler, SeatState};
use sctk::shell::WaylandSurface;
use sctk::shell::wlr_layer::{
    Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface,
    LayerSurfaceConfigure,
};
use sctk::shell::xdg::XdgShell;
use sctk::shell::xdg::window::{Window, WindowConfigure, WindowDecorations, WindowHandler};
use sctk::shm::slot::{Buffer, SlotPool};
use sctk::shm::{Shm, ShmHandler};
use sctk::subcompositor::SubcompositorState;

use crate::instance;
use crate::render::{Frame, Renderer};
use crate::session::{Outcome, Session};

/// Pasting more than this into a search field is a mistake.
const MAX_PASTE: u64 = 4096;

/// What covers the screen.
enum Cover {
    Layer(LayerSurface),
    Window(Window),
}

impl Cover {
    fn surface(&self) -> &WlSurface {
        match self {
            Self::Layer(layer) => layer.wl_surface(),
            Self::Window(window) => window.wl_surface(),
        }
    }
}

struct Overlay {
    connection: Connection,
    loop_handle: LoopHandle<'static, Overlay>,
    registry: RegistryState,
    outputs: OutputState,
    seats: SeatState,
    shm: Shm,
    pool: SlotPool,
    clipboard: Option<(DataDeviceManagerState, Option<DataDevice>)>,
    pasted: Sender<String>,

    cover: Cover,
    cover_viewport: WpViewport,
    backdrop: Option<Buffer>,
    window: WlSurface,
    window_position: WlSubsurface,
    window_viewport: WpViewport,
    keyboard: Option<WlKeyboard>,
    pointer: Option<WlPointer>,
    modifiers: Modifiers,

    renderer: Renderer,
    session: Session,
    /// Logical size of the screen, once known.
    size: Option<(u32, u32)>,
    scale: f32,
    frame: Option<Frame>,
    /// Less than one wheel step, left over from the last event.
    wheel: f64,
    redraw: bool,
    /// When the first frame was committed, to time how long it takes to appear.
    committed: Option<Instant>,
    focused: bool,
    shown: bool,
    /// `Some` ends the loop, with the key to run.
    done: Option<Option<String>>,
    failure: Option<anyhow::Error>,
}

/// Shows the overlay until the user is done. Returns the session and the key
/// to run, or `None` if it was cancelled.
pub fn run(
    connection: Connection,
    listener: UnixListener,
    shows: String,
    prepare: impl FnOnce() -> Result<(Renderer, Session)>,
    step: Instant,
) -> Result<(Session, Option<String>)> {
    let (globals, queue) = registry_queue_init(&connection)?;
    let qh: QueueHandle<Overlay> = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh)?;
    let subcompositor =
        SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh)?;
    let shm = Shm::bind(&globals, &qh)?;
    let viewporter: WpViewporter = globals.bind(&qh, 1..=1, NoEvents)?;

    let surface = compositor.create_surface(&qh);
    if let Ok(scales) = globals.bind::<WpFractionalScaleManagerV1, _, _>(&qh, 1..=1, NoEvents) {
        scales.get_fractional_scale(&surface, &qh, ScaleEvents);
    }
    let cover_viewport = viewporter.get_viewport(&surface, &qh, NoEvents);
    let (window_position, window) = subcompositor.create_subsurface(surface.clone(), &qh);
    let window_viewport = viewporter.get_viewport(&window, &qh, NoEvents);
    let cover = match LayerShell::bind(&globals, &qh) {
        Ok(shell) => {
            let layer =
                shell.create_layer_surface(&qh, surface, Layer::Overlay, Some("rofinq"), None);
            layer.set_anchor(Anchor::all());
            layer.set_exclusive_zone(-1);
            layer.set_keyboard_interactivity(KeyboardInteractivity::Exclusive);
            layer.commit();
            Cover::Layer(layer)
        }
        Err(_) => {
            let shell = XdgShell::bind(&globals, &qh)?;
            let window = shell.create_window(surface, WindowDecorations::None, &qh);
            window.set_title("rofinq");
            window.set_app_id("rofinq");
            // Fullscreen would be black around our window.
            window.set_maximized();
            window.commit();
            // Whoever started rofinq passes on the right to take the focus.
            if let (Ok(activation), Ok(token)) =
                (ActivationState::bind(&globals, &qh), std::env::var("XDG_ACTIVATION_TOKEN"))
            {
                activation.activate::<Overlay>(window.wl_surface(), token);
            }
            Cover::Window(window)
        }
    };
    connection.flush()?;
    let step = crate::timing("surface requested", step);

    let mut event_loop: EventLoop<Overlay> = EventLoop::try_new()?;
    let handle = event_loop.handle();
    WaylandSource::new(connection.clone(), queue)
        .insert(handle.clone())
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    listener.set_nonblocking(true)?;
    handle
        .insert_source(
            Generic::new(listener, Interest::READ, Mode::Level),
            move |_, listener, state| {
                if let Ok((stream, _)) = listener.accept()
                    && instance::answer(stream, &shows).is_ok()
                {
                    state.done = Some(None);
                }
                Ok(PostAction::Continue)
            },
        )
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let (pasted, receiver) = channel::channel::<String>();
    handle
        .insert_source(receiver, |event, _, state| {
            if let channel::Event::Msg(text) = event {
                state.session.insert(&text);
                state.redraw = true;
                state.restyle();
            }
        })
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let pool = SlotPool::new(4, &shm)?;
    let (renderer, session) = prepare()?;
    crate::timing("waited for items and fonts", step);
    let mut state = Overlay {
        connection,
        loop_handle: handle,
        registry: RegistryState::new(&globals),
        outputs: OutputState::new(&globals, &qh),
        seats: SeatState::new(&globals, &qh),
        shm,
        pool,
        clipboard: DataDeviceManagerState::bind(&globals, &qh).ok().map(|m| (m, None)),
        pasted,
        cover,
        cover_viewport,
        backdrop: None,
        window,
        window_position,
        window_viewport,
        keyboard: None,
        pointer: None,
        modifiers: Modifiers::default(),
        renderer,
        session,
        size: None,
        scale: 1.0,
        frame: None,
        wheel: 0.0,
        redraw: false,
        committed: None,
        focused: false,
        shown: false,
        done: None,
        failure: None,
    };

    // Hyprland only sends the clipboard at the moment we get the focus, so the device
    // has to exist before the first frame.
    let seat = state.seats.seats().next();
    if let (Some((manager, device)), Some(seat)) = (&mut state.clipboard, seat) {
        *device = Some(manager.get_data_device(&qh, &seat));
    }

    while state.done.is_none() {
        event_loop.dispatch(None::<Duration>, &mut state).context("lost the Wayland connection")?;
        if let Some(e) = state.failure.take() {
            return Err(e);
        }
        if state.redraw && state.done.is_none() {
            state.draw(&qh)?;
        }
    }

    // Hide first, so that the windows below are in charge again when the action runs.
    state.window_position.destroy();
    let Overlay { connection, session, cover, window, done, .. } = state;
    drop(cover);
    window.destroy();
    connection.roundtrip()?;
    Ok((session, done.flatten()))
}

impl Overlay {
    fn draw(&mut self, qh: &QueueHandle<Self>) -> Result<()> {
        let Some((width, height)) = self.size else { return Ok(()) };
        self.redraw = false;
        let scale = self.scale;
        let screen =
            ((width as f32 * scale).round() as u32, (height as f32 * scale).round() as u32);
        // Only the drawing is larger. Surfaces and clicks still use the display's scale.
        let zoom = self.session.zoom((width, height));
        let frame = self.renderer.render(&self.session.view(), screen, scale * zoom);
        let step = Instant::now();
        (self.session.first, self.session.page) = (frame.first, frame.page);
        self.session.columns = frame.columns;

        // Surfaces start at and cover whole logical pixels, so add what is missing.
        let logical = |n: i32| (n as f32 / scale).floor() as i32;
        let (x, y) = (logical(frame.x), logical(frame.y));
        let offset = |physical: i32, logical: i32| {
            (physical - (logical as f32 * scale).round() as i32).max(0)
        };
        let (dx, dy) = (offset(frame.x, x), offset(frame.y, y));
        let extent = |n: u32| (n as f32 / scale).ceil().max(1.0);
        let (pixels_x, pixels_y) = (frame.pixmap.width(), frame.pixmap.height());
        let (w, h) = (extent(pixels_x + dx as u32), extent(pixels_y + dy as u32));
        let (buffer_w, buffer_h) = ((w * scale).round() as i32, (h * scale).round() as i32);

        let (buffer, canvas) =
            self.pool.create_buffer(buffer_w, buffer_h, buffer_w * 4, Format::Argb8888)?;
        canvas.fill(0);
        let row_length = (pixels_x as usize).min((buffer_w - dx) as usize) * 4;
        let source = frame.pixmap.data().chunks_exact(pixels_x as usize * 4);
        let target = canvas.chunks_exact_mut(buffer_w as usize * 4).skip(dy as usize);
        for (target, source) in target.zip(source) {
            let target = &mut target[dx as usize * 4..][..row_length];
            for (target, source) in
                target.as_chunks_mut::<4>().0.iter_mut().zip(source.as_chunks::<4>().0)
            {
                target.copy_from_slice(&[source[2], source[1], source[0], source[3]]);
            }
        }
        self.window_position.set_position(x, y);
        self.window_viewport.set_destination(w as i32, h as i32);
        buffer.attach_to(&self.window)?;
        self.window.damage_buffer(0, 0, buffer_w, buffer_h);
        self.window.commit();

        if self.backdrop.is_none() {
            let (backdrop, canvas) = self.pool.create_buffer(1, 1, 4, Format::Argb8888)?;
            canvas.fill(0);
            backdrop.attach_to(self.cover.surface())?;
            self.backdrop = Some(backdrop);
            let surface = self.cover.surface();
            surface.frame(qh, FrameCallbackData(surface.clone()));
        }
        self.cover_viewport.set_destination(width as i32, height as i32);
        self.cover.surface().damage_buffer(0, 0, 1, 1);
        // Also applies what the window surface committed.
        self.cover.surface().commit();
        self.frame = Some(frame);
        let committed = crate::timing("frame: copied and committed", step);
        // Only the first frame matters for how long rofinq takes to appear.
        self.committed.get_or_insert(committed);
        Ok(())
    }

    fn report_shown(&self) {
        if self.focused && self.shown {
            let committed = self.committed.unwrap_or_else(Instant::now);
            crate::timing("shown with keyboard focus", committed);
        }
    }

    fn key(&mut self, event: &KeyEvent) {
        let plain = !(self.modifiers.ctrl || self.modifiers.alt || self.modifiers.logo);
        let text = event.utf8.as_deref().filter(|_| plain);
        let step = Instant::now();
        let outcome = self.session.press(&self.key_name(event.keysym), text);
        crate::timing("key handled", step);
        self.handle(outcome);
        self.restyle();
    }

    /// Shows the look of a selected theme item at once.
    fn restyle(&mut self) {
        if let Some(sheet) = self.session.preview() {
            self.renderer.set_sheet(sheet);
            self.redraw = true;
        }
    }

    fn handle(&mut self, outcome: Outcome) {
        match outcome {
            Outcome::Nothing => {}
            Outcome::Redraw => self.redraw = true,
            Outcome::Cancel => self.done = Some(None),
            Outcome::Run(key) => self.done = Some(Some(key)),
            Outcome::Apply(key) => {
                if let Some(sheet) = self.session.apply(&key) {
                    self.renderer.set_sheet(sheet);
                }
                self.redraw = true;
                if self.session.finished {
                    self.done = Some(None);
                }
            }
            Outcome::Paste => self.paste(),
        }
    }

    /// Must name keys the same way as `normalize_key` in config.rs.
    fn key_name(&self, key: Keysym) -> String {
        let name = match key {
            Keysym::Return | Keysym::KP_Enter => "Enter".into(),
            Keysym::Tab | Keysym::ISO_Left_Tab => "Tab".into(),
            Keysym::space | Keysym::KP_Space => "Space".into(),
            Keysym::Delete | Keysym::KP_Delete => "Delete".into(),
            Keysym::BackSpace => "Backspace".into(),
            Keysym::Insert | Keysym::KP_Insert => "Insert".into(),
            Keysym::Home | Keysym::KP_Home => "Home".into(),
            Keysym::End | Keysym::KP_End => "End".into(),
            Keysym::Page_Up | Keysym::KP_Page_Up => "PageUp".into(),
            Keysym::Page_Down | Keysym::KP_Page_Down => "PageDown".into(),
            Keysym::Left | Keysym::KP_Left => "Left".into(),
            Keysym::Right | Keysym::KP_Right => "Right".into(),
            Keysym::Up | Keysym::KP_Up => "Up".into(),
            Keysym::Down | Keysym::KP_Down => "Down".into(),
            Keysym::Escape => "Escape".into(),
            key if (Keysym::F1.raw()..=Keysym::F12.raw()).contains(&key.raw()) => {
                format!("F{}", key.raw() - Keysym::F1.raw() + 1)
            }
            key => match key.key_char() {
                Some(c) if c.is_ascii_alphanumeric() => c.to_ascii_uppercase().to_string(),
                _ => return String::new(),
            },
        };
        let Modifiers { ctrl, alt, shift, logo, .. } = self.modifiers;
        let held = [(ctrl, "Ctrl+"), (alt, "Alt+"), (shift, "Shift+"), (logo, "Meta+")];
        held.iter().filter(|(held, _)| *held).map(|(_, name)| *name).collect::<String>() + &name
    }

    fn paste(&self) {
        let device = self.clipboard.as_ref().and_then(|(_, device)| device.as_ref());
        let Some(offer) = device.and_then(|d| d.data().selection_offer()) else { return };
        let known = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"];
        let format = offer.with_mime_types(|types| {
            known.into_iter().find(|known| types.iter().any(|t| t == known))
        });
        let Some(Ok(mut pipe)) = format.map(|f| offer.receive(f.into())) else { return };
        let _ = self.connection.flush();
        // The other program may take its time.
        let pasted = self.pasted.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            if pipe.by_ref().take(MAX_PASTE).read_to_end(&mut bytes).is_ok() {
                let _ = pasted.send(String::from_utf8_lossy(&bytes).trim().to_owned());
            }
        });
    }
}

impl PointerHandler for Overlay {
    fn pointer_frame(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlPointer,
        events: &[PointerEvent],
    ) {
        for event in events {
            let Some(frame) = &self.frame else { return };
            match event.kind {
                PointerEventKind::Press { button: BTN_LEFT, .. } => {
                    let (mut x, mut y) = event.position;
                    if event.surface == self.window {
                        x += (f64::from(frame.x) / f64::from(self.scale)).floor();
                        y += (f64::from(frame.y) / f64::from(self.scale)).floor();
                    }
                    let at = [x, y].map(|n| (n * f64::from(self.scale)) as i32);
                    let hit = |area: &[i32; 4]| {
                        (area[0]..area[2]).contains(&at[0]) && (area[1]..area[3]).contains(&at[1])
                    };
                    if let Some((item, _)) = frame.rows.iter().find(|(_, area)| hit(area)) {
                        self.session.select(*item);
                        self.redraw = true;
                        // Like Enter, if it does something.
                        if self.session.has_key("Enter") {
                            let outcome = self.session.press("Enter", None);
                            self.handle(outcome);
                        }
                        self.restyle();
                        return;
                    } else if !hit(&frame.window) {
                        self.done = Some(None);
                    }
                }
                PointerEventKind::Axis { vertical, .. } => {
                    self.wheel += if vertical.value120 != 0 {
                        f64::from(vertical.value120) / 120.0
                    } else {
                        vertical.absolute / 15.0
                    };
                    let lines = self.wheel.trunc();
                    self.wheel -= lines;
                    if lines != 0.0 {
                        self.session.scroll(lines as isize);
                        self.redraw = true;
                        self.restyle();
                    }
                }
                _ => {}
            }
        }
    }
}

impl KeyboardHandler for Overlay {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
        _: &[u32],
        _: &[Keysym],
    ) {
        self.focused = true;
        self.report_shown();
    }

    fn leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: &WlSurface,
        _: u32,
    ) {
        self.focused = false;
        // An overlay keeps the keyboard, but a window loses it to others.
        if matches!(self.cover, Cover::Window(_)) && self.done.is_none() {
            self.done = Some(None);
        }
    }

    fn press_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if self.done.is_none() {
            self.key(&event);
        }
    }

    fn repeat_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        event: KeyEvent,
    ) {
        if self.done.is_none() {
            self.key(&event);
        }
    }

    fn release_key(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        _: KeyEvent,
    ) {
    }

    fn update_modifiers(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlKeyboard,
        _: u32,
        modifiers: Modifiers,
        _: RawModifiers,
        _: u32,
    ) {
        self.modifiers = modifiers;
    }
}

impl SeatHandler for Overlay {
    fn seat_state(&mut self) -> &mut SeatState {
        &mut self.seats
    }

    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}

    fn new_capability(
        &mut self,
        _: &Connection,
        qh: &QueueHandle<Self>,
        seat: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard if self.keyboard.is_none() => {
                let repeat = Box::new(|state: &mut Self, _: &WlKeyboard, event: KeyEvent| {
                    if state.done.is_none() {
                        state.key(&event);
                    }
                });
                let handle = self.loop_handle.clone();
                match self.seats.get_keyboard_with_repeat(qh, &seat, None, handle, repeat) {
                    Ok(keyboard) => self.keyboard = Some(keyboard),
                    Err(e) => self.failure = Some(anyhow::Error::new(e).context("keyboard")),
                }
                // Usually there already, unless the keyboard belongs to another seat.
                if let Some((manager, device)) = &mut self.clipboard
                    && self.seats.seats().next().as_ref() != Some(&seat)
                {
                    *device = Some(manager.get_data_device(qh, &seat));
                }
            }
            Capability::Pointer if self.pointer.is_none() => {
                self.pointer = self.seats.get_pointer(qh, &seat).ok();
            }
            _ => {}
        }
    }

    fn remove_capability(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: WlSeat,
        capability: Capability,
    ) {
        match capability {
            Capability::Keyboard => drop(self.keyboard.take().map(|k| k.release())),
            Capability::Pointer => drop(self.pointer.take().map(|p| p.release())),
            _ => {}
        }
    }

    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlSeat) {}
}

impl LayerShellHandler for Overlay {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &LayerSurface) {
        self.done = Some(None);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &LayerSurface,
        configure: LayerSurfaceConfigure,
        _: u32,
    ) {
        if self.size != Some(configure.new_size) {
            self.size = Some(configure.new_size);
            self.redraw = true;
        }
    }
}

impl WindowHandler for Overlay {
    fn request_close(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &Window) {
        self.done = Some(None);
    }

    fn configure(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &Window,
        configure: WindowConfigure,
        _: u32,
    ) {
        let size = match configure.new_size {
            (Some(width), Some(height)) => (width.get(), height.get()),
            _ => configure.suggested_bounds.unwrap_or((1280, 800)),
        };
        if self.size != Some(size) {
            self.size = Some(size);
            self.redraw = true;
        }
    }
}

// Only uses the token that rofinq was started with.
impl ActivationHandler for Overlay {
    type RequestUdata = ();
    fn new_token(&mut self, _: String, _: &RequestData<()>) {}
}

/// For objects that never send anything.
struct NoEvents;

impl<I: Proxy> Dispatch2<I, Overlay> for NoEvents {
    fn event(&self, _: &mut Overlay, _: &I, _: I::Event, _: &Connection, _: &QueueHandle<Overlay>) {
    }
}

struct ScaleEvents;

impl Dispatch2<WpFractionalScaleV1, Overlay> for ScaleEvents {
    fn event(
        &self,
        state: &mut Overlay,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<Overlay>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            let scale = scale as f32 / 120.0;
            if scale > 0.0 && scale != state.scale {
                state.scale = scale;
                state.redraw = true;
            }
        }
    }
}

impl CompositorHandler for Overlay {
    fn scale_factor_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: i32,
    ) {
    }
    fn transform_changed(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: Transform,
    ) {
    }
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlSurface, _: u32) {
        self.shown = true;
        self.report_shown();
    }
    fn surface_enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
    fn surface_leave(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlSurface,
        _: &WlOutput,
    ) {
    }
}

impl OutputHandler for Overlay {
    fn output_state(&mut self) -> &mut OutputState {
        &mut self.outputs
    }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: WlOutput) {}
}

impl ShmHandler for Overlay {
    fn shm_state(&mut self) -> &mut Shm {
        &mut self.shm
    }
}

// Only the clipboard is used, not drag and drop.
impl DataDeviceHandler for Overlay {
    fn enter(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataDevice,
        _: f64,
        _: f64,
        _: &WlSurface,
    ) {
    }
    fn leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn motion(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice, _: f64, _: f64) {}
    fn selection(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
    fn drop_performed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataDevice) {}
}

impl DataOfferHandler for Overlay {
    fn source_actions(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
    fn selected_action(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &mut DragOffer,
        _: DndAction,
    ) {
    }
}

impl DataSourceHandler for Overlay {
    fn accept_mime(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: Option<String>,
    ) {
    }
    fn send_request(
        &mut self,
        _: &Connection,
        _: &QueueHandle<Self>,
        _: &WlDataSource,
        _: String,
        _: WritePipe,
    ) {
    }
    fn cancelled(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_dropped(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn dnd_finished(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource) {}
    fn action(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &WlDataSource, _: DndAction) {}
}

impl ProvidesRegistryState for Overlay {
    fn registry(&mut self) -> &mut RegistryState {
        &mut self.registry
    }
    sctk::registry_handlers![OutputState, SeatState];
}

sctk::delegate_registry!(Overlay);
sctk::delegate_dispatch2!(Overlay);
