// Lets rofinq list, focus and close windows, which GNOME does not allow programs
// to do. src/windows/gnome.rs is the other side of this.

import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const INTERFACE = `
<node>
  <interface name="io.github.jzyinq.rofinq.Windows">
    <method name="List"><arg type="s" direction="out"/></method>
    <method name="Focus"><arg type="s" direction="in"/><arg type="b" direction="out"/></method>
    <method name="Close"><arg type="s" direction="in"/><arg type="b" direction="out"/></method>
  </interface>
</node>`;

const isOurs = window => window.get_wm_class() === 'rofinq';

export default class RofinqExtension extends Extension {
    enable() {
        this._dbus = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._dbus.export(Gio.DBus.session, '/io/github/jzyinq/rofinq');
        // rofinq is a window like any other, but should not appear in the dock.
        global.display.connectObject('window-created', (_display, window) => {
            if (isOurs(window))
                window.hide_from_window_list?.();
            else if (!window.get_wm_class())
                window.connectObject('notify::wm-class', () => {
                    if (isOurs(window))
                        window.hide_from_window_list?.();
                }, this);
        }, this);
    }

    disable() {
        global.display.disconnectObject(this);
        this._windows().forEach(window => window.disconnectObject(this));
        this._dbus.unexport();
        this._dbus = null;
    }

    // Most recently used first.
    _windows() {
        return global.display.get_tab_list(Meta.TabList.NORMAL_ALL, null).filter(w => !isOurs(w));
    }

    _find(id) {
        return this._windows().find(window => `${window.get_id()}` === id);
    }

    List() {
        const tracker = Shell.WindowTracker.get_default();
        return JSON.stringify(this._windows().map(window => {
            const app = tracker.get_window_app(window);
            return {
                id: `${window.get_id()}`,
                title: window.get_title() ?? '',
                app_id: window.get_wm_class() ?? '',
                icon: app?.get_app_info()?.get_string('Icon') ?? '',
                pid: Math.max(window.get_pid(), 0),
            };
        }));
    }

    Focus(id) {
        const window = this._find(id);
        if (window)
            Main.activateWindow(window);
        return !!window;
    }

    Close(id) {
        const window = this._find(id);
        window?.delete(global.get_current_time());
        return !!window;
    }
}
