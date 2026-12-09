//! Test helper: types key codes (linux/input-event-codes.h) into a test desktop.
//! `42+111` holds the first key while pressing the second. `@640,300` clicks there.
//! `wait` keeps the virtual keyboard and mouse connected.
//! Refuses to run against anything but the `rofinq-test` display, or a container or
//! virtual machine with the file `/rofinq-test`.

use std::io::Write;
use std::os::fd::AsFd;
use std::path::Path;
use std::time::Duration;

use smithay_client_toolkit::reexports::protocols_misc::zwp_virtual_keyboard_v1::client::{
    zwp_virtual_keyboard_manager_v1::ZwpVirtualKeyboardManagerV1,
    zwp_virtual_keyboard_v1::ZwpVirtualKeyboardV1,
};
use smithay_client_toolkit::reexports::protocols_wlr::virtual_pointer::v1::client::{
    zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1,
    zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1,
};
use wayland_client::globals::{GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_pointer::ButtonState;
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

/// The screen of the test desktops without KWin.
const SCREEN: (u32, u32) = (1600, 900);
const KEYMAP: &str = r#"xkb_keymap {
    xkb_keycodes { include "evdev+aliases(qwerty)" };
    xkb_types { include "complete" };
    xkb_compat { include "complete" };
    xkb_symbols { include "pc+us+inet(evdev)" };
};"#;

struct State;
impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
delegate_noop!(State: OrgKdeKwinFakeInput);
delegate_noop!(State: ignore WlSeat);
delegate_noop!(State: ZwpVirtualKeyboardManagerV1);
delegate_noop!(State: ZwpVirtualKeyboardV1);
delegate_noop!(State: ZwlrVirtualPointerManagerV1);
delegate_noop!(State: ZwlrVirtualPointerV1);

enum Input {
    Kwin(OrgKdeKwinFakeInput),
    /// Sway and Hyprland.
    Virtual(ZwpVirtualKeyboardV1, ZwlrVirtualPointerV1),
}

impl Input {
    fn new(globals: &GlobalList, queue: &mut EventQueue<State>) -> Self {
        let qh = queue.handle();
        if let Ok(input) = globals.bind::<OrgKdeKwinFakeInput, _, _>(&qh, 4..=4, ()) {
            input.authenticate("rofinq-test".into(), "testing".into());
            return Self::Kwin(input);
        }
        let seat: WlSeat = globals.bind(&qh, 1..=1, ()).unwrap();
        let keyboards: ZwpVirtualKeyboardManagerV1 = globals.bind(&qh, 1..=1, ()).unwrap();
        let pointers: ZwlrVirtualPointerManagerV1 = globals.bind(&qh, 1..=1, ()).unwrap();
        let keyboard = keyboards.create_virtual_keyboard(&seat, &qh, ());
        let path = std::env::temp_dir().join(format!("fakekey-{}", std::process::id()));
        let mut options = std::fs::File::options();
        let mut file = options.read(true).write(true).create_new(true).open(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        file.write_all(KEYMAP.as_bytes()).unwrap();
        file.write_all(&[0]).unwrap();
        keyboard.keymap(1, file.as_fd(), KEYMAP.len() as u32 + 1);
        let pointer = pointers.create_virtual_pointer(Some(&seat), &qh, ());
        queue.roundtrip(&mut State).unwrap();
        // The focused program has to get the new keymap first.
        std::thread::sleep(Duration::from_millis(50));
        Self::Virtual(keyboard, pointer)
    }

    /// `held` are all keys that are down after this.
    fn key(&self, code: u32, state: u32, held: &[u32]) {
        match self {
            Self::Kwin(input) => input.keyboard_key(code, state),
            Self::Virtual(keyboard, _) => {
                keyboard.key(0, code, state);
                let modifier = |code: &u32| match code {
                    42 => 1,   // Shift
                    29 => 4,   // Ctrl
                    56 => 8,   // Alt
                    125 => 64, // Meta
                    _ => 0,
                };
                keyboard.modifiers(held.iter().map(modifier).sum(), 0, 0, 0);
            }
        }
    }

    fn move_to(&self, x: u32, y: u32) {
        match self {
            Self::Kwin(input) => input.pointer_motion_absolute(x.into(), y.into()),
            Self::Virtual(_, pointer) => {
                pointer.motion_absolute(0, x, y, SCREEN.0, SCREEN.1);
                pointer.frame();
            }
        }
    }

    fn button(&self, down: bool) {
        match self {
            Self::Kwin(input) => input.button(0x110, down.into()),
            Self::Virtual(_, pointer) => {
                let state = if down { ButtonState::Pressed } else { ButtonState::Released };
                pointer.button(0, 0x110, state);
                pointer.frame();
            }
        }
    }
}

fn main() {
    let is_test = std::env::var("WAYLAND_DISPLAY").as_deref() == Ok("rofinq-test");
    assert!(is_test || Path::new("/rofinq-test").exists(), "this is not a test desktop");
    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<State>(&connection).unwrap();
    let input = Input::new(&globals, &mut queue);
    for chord in std::env::args().skip(1) {
        if chord == "wait" {
            loop {
                queue.blocking_dispatch(&mut State).unwrap();
            }
        }
        if let Some((x, y)) = chord.strip_prefix('@').and_then(|at| at.split_once(',')) {
            input.move_to(x.parse().unwrap(), y.parse().unwrap());
            queue.roundtrip(&mut State).unwrap();
            std::thread::sleep(Duration::from_millis(50));
            for down in [true, false] {
                input.button(down);
                queue.roundtrip(&mut State).unwrap();
            }
            continue;
        }
        let codes: Vec<u32> = chord.split('+').map(|code| code.parse().unwrap()).collect();
        let press = (0..codes.len()).map(|i| (codes[i], 1, &codes[..=i]));
        let release = (0..codes.len()).rev().map(|i| (codes[i], 0, &codes[..i]));
        for (code, state, held) in press.chain(release) {
            input.key(code, state, held);
            queue.roundtrip(&mut State).unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}
