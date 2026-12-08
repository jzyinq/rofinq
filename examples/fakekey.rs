//! Test helper: types key codes (linux/input-event-codes.h) into a nested KWin.
//! `42+111` holds the first key while pressing the second. `@640,300` clicks there.
//! Refuses to run against anything but the `rofinq-test` display.

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput;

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

fn main() {
    assert_eq!(std::env::var("WAYLAND_DISPLAY").as_deref(), Ok("rofinq-test"));
    let connection = Connection::connect_to_env().unwrap();
    let (globals, mut queue) = registry_queue_init::<State>(&connection).unwrap();
    let input: OrgKdeKwinFakeInput = globals.bind(&queue.handle(), 4..=4, ()).unwrap();
    input.authenticate("rofinq-test".into(), "testing".into());
    for chord in std::env::args().skip(1) {
        if let Some((x, y)) = chord.strip_prefix('@').and_then(|at| at.split_once(',')) {
            input.pointer_motion_absolute(x.parse().unwrap(), y.parse().unwrap());
            queue.roundtrip(&mut State).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(50));
            for state in [1, 0] {
                input.button(0x110, state);
                queue.roundtrip(&mut State).unwrap();
            }
            continue;
        }
        let codes: Vec<u32> = chord.split('+').map(|code| code.parse().unwrap()).collect();
        let press = codes.iter().map(|code| (*code, 1));
        let release = codes.iter().rev().map(|code| (*code, 0));
        for (code, state) in press.chain(release) {
            input.keyboard_key(code, state);
            queue.roundtrip(&mut State).unwrap();
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}
