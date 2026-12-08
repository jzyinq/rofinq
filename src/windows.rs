//! Lists and controls windows with KWin's private
//! `org_kde_plasma_window_management` protocol.
//!
//! Every function uses a connection of its own, which takes less than a
//! millisecond. Keeping one would mean reading window events all the time.

use std::collections::HashMap;

use anyhow::{Context, Result, bail};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle};
use wayland_protocols_plasma::plasma_window_management::client::{
    org_kde_plasma_window::{self, OrgKdePlasmaWindow},
    org_kde_plasma_window_management::{self, OrgKdePlasmaWindowManagement},
};

const ACTIVE: u32 = 0x1;
const SKIP_TASKBAR: u32 = 0x1000;
const SKIP_SWITCHER: u32 = 0x40000;

#[derive(Debug, Default)]
pub struct Window {
    pub id: String,
    pub title: String,
    pub app_id: String,
    pub icon: String,
    pub pid: u32,
    flags: u32,
}

#[derive(Default)]
struct State {
    windows: HashMap<String, Window>,
    /// Window ids from bottom to top.
    stacking: Vec<String>,
}

fn connect() -> Result<(OrgKdePlasmaWindowManagement, EventQueue<State>)> {
    let connection = Connection::connect_to_env().context("connecting to Wayland")?;
    let (globals, queue) = registry_queue_init::<State>(&connection)?;
    // Version 17 replaces the plain stacking-order event with an extra object.
    let manager = globals
        .bind(&queue.handle(), 13..=16, ())
        .context("this compositor does not offer KWin's window management protocol")?;
    Ok((manager, queue))
}

/// Open windows: the current one, then the others from top to bottom. That is
/// close to most recently used.
pub fn list() -> Result<Vec<Window>> {
    let (_manager, mut queue) = connect()?;
    let mut state = State::default();
    // First the window ids arrive, then the details of each window.
    queue.roundtrip(&mut state)?;
    queue.roundtrip(&mut state)?;
    let place = |window: &Window| state.stacking.iter().position(|id| *id == window.id);
    let mut windows: Vec<Window> = state.windows.into_values().collect();
    windows.retain(|w| w.flags & (SKIP_TASKBAR | SKIP_SWITCHER) == 0);
    windows.sort_by_key(|w| std::cmp::Reverse((w.flags & ACTIVE, place(w))));
    Ok(windows)
}

pub fn focus(id: &str) -> Result<()> {
    request(id, |window| window.set_state(ACTIVE, ACTIVE))
}

pub fn close(id: &str) -> Result<()> {
    request(id, OrgKdePlasmaWindow::close)
}

fn request(id: &str, request: impl Fn(&OrgKdePlasmaWindow)) -> Result<()> {
    let (manager, mut queue) = connect()?;
    let mut state = State::default();
    queue.roundtrip(&mut state)?;
    if !state.windows.contains_key(id) {
        bail!("that window is gone");
    }
    request(&manager.get_window_by_uuid(id.to_owned(), &queue.handle(), id.to_owned()));
    // KWin ignores requests that it has not read when the connection closes.
    queue.roundtrip(&mut state)?;
    Ok(())
}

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

impl Dispatch<OrgKdePlasmaWindowManagement, ()> for State {
    fn event(
        state: &mut Self,
        manager: &OrgKdePlasmaWindowManagement,
        event: org_kde_plasma_window_management::Event,
        (): &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window_management::Event;
        match event {
            Event::WindowWithUuid { uuid, .. } => {
                manager.get_window_by_uuid(uuid.clone(), qh, uuid.clone());
                state.windows.insert(uuid.clone(), Window { id: uuid, ..Default::default() });
            }
            Event::StackingOrderUuidChanged { uuids } => {
                state.stacking = uuids.split(';').map(str::to_owned).collect();
            }
            _ => {}
        }
    }
}

impl Dispatch<OrgKdePlasmaWindow, String> for State {
    fn event(
        state: &mut Self,
        _: &OrgKdePlasmaWindow,
        event: org_kde_plasma_window::Event,
        id: &String,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use org_kde_plasma_window::Event;
        let Some(window) = state.windows.get_mut(id) else { return };
        match event {
            Event::Unmapped => drop(state.windows.remove(id)),
            Event::TitleChanged { title } => window.title = title,
            Event::AppIdChanged { app_id } => window.app_id = app_id,
            Event::PidChanged { pid } => window.pid = pid,
            Event::ThemedIconNameChanged { name } => window.icon = name,
            Event::StateChanged { flags } => window.flags = flags,
            _ => {}
        }
    }
}
