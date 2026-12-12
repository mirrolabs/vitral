// SPDX-License-Identifier: AGPL-3.0-only
//
// Tells Vitral's sender where the windows are, so that a window moved on a
// monitor a device shows is copied by the device from where it was instead
// of being sent again (docs/window-moves-gnome.md); lists them with their
// titles, and moves one to a monitor, for a paired device to bring it to
// its screen (docs/bring-windows.md).
//
// It answers D-Bus methods on the session bus, and sends nothing by itself.
// It answers only Vitral's own vitral-display: the caller's process must
// run an executable listed in the file CALLERS, which vitral-display
// writes with its own path each time it starts; any other caller is
// refused with AccessDenied.
// GetWindows gives the frame rectangle of each window shown, topmost
// first; it keeps where each window was in the last moments, so that a
// picture taken a few milliseconds ago is matched with where the windows
// were then. ListWindows and TextFocus read; MoveWindow is the one method
// that changes anything: it moves the window it names, one GNOME lists
// for Alt+Tab, to a monitor that exists, as the user could.

import Gio from 'gi://Gio';
import GLib from 'gi://GLib';

import Meta from 'gi://Meta';
import Shell from 'gi://Shell';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const NAME = 'com.mirrolabs.Vitral.Windows';
const PATH = '/com/mirrolabs/Vitral/Windows';
const INTERFACE = `<node>
  <interface name="${NAME}">
    <!-- The windows shown, topmost first: identifier, then the frame's x, y,
         width and height in the compositor's coordinates, as the screen
         cast's "position" and "size" are; as they were at "at", in
         microseconds of the monotonic clock (that of the screen cast's
         timestamps), or as they are now for 0. -->
    <method name="GetWindows">
      <arg name="at" type="x" direction="in"/>
      <arg name="windows" type="a(tiiuu)" direction="out"/>
    </method>
    <!-- The windows Alt+Tab switches between, the most recently used first,
         at most 64: identifier, title, application, whether minimised, and
         the index of its monitor among "connectors", or -1. -->
    <method name="ListWindows">
      <arg name="connectors" type="as" direction="in"/>
      <arg name="windows" type="a(tssbi)" direction="out"/>
    </method>
    <!-- Moves window "id" of ListWindows to the monitor on "connector":
         shown again if minimised, kept within the monitor's work area,
         centred unless maximised, and activated. False if either is
         unknown. -->
    <method name="MoveWindow">
      <arg name="id" type="t" direction="in"/>
      <arg name="connector" type="s" direction="in"/>
      <arg name="moved" type="b" direction="out"/>
    </method>
    <!-- The index among "connectors" of the monitor of the focused window
         while a text field of it has the keyboard (its input method's
         focus), or -1. -->
    <method name="TextFocus">
      <arg name="connectors" type="as" direction="in"/>
      <arg name="monitor" type="i" direction="out"/>
    </method>
    <!-- Streams pointer coordinates, visibility, and a 16-bit shape sequence
         at up to 250 Hz over a local Unix datagram socket under
         $XDG_RUNTIME_DIR/vitral/. Pass an empty path to stop watching. -->
    <method name="WatchCursor">
      <arg name="path" type="s" direction="in"/>
      <arg name="watching" type="b" direction="out"/>
    </method>
    <!-- Returns the current cursor sprite as straight-alpha RGBA8888 pixels
         with hotspot and texture scale, or width=0 when no sprite is set. -->
    <method name="GetCursorSprite">
      <arg name="width" type="u" direction="out"/>
      <arg name="height" type="u" direction="out"/>
      <arg name="hot_x" type="i" direction="out"/>
      <arg name="hot_y" type="i" direction="out"/>
      <arg name="scale" type="d" direction="out"/>
      <arg name="stride" type="u" direction="out"/>
      <arg name="pixels" type="ay" direction="out"/>
    </method>
  </interface>
</node>`;
// How many places of each window are kept: a quarter of a second of a drag.
const KEPT = 16;
// The most windows ListWindows gives.
const LISTED = 64;
// The executables whose processes the extension answers, one absolute path
// per line (crates/vitral-display/src/extension/callers.rs).
const CALLERS = GLib.build_filenamev(
    [GLib.get_user_config_dir(), 'vitral', 'gnome-extension-callers']);
// How long CALLERS is taken as read, in microseconds: GetWindows is asked
// with each picture.
const CALLERS_KEPT = 1000000;
// How many callers found allowed are remembered, by unique bus name.
const ALLOWED_KEPT = 16;
// Minimum interval between position-only cursor datagrams (250 Hz), in us.
const CURSOR_STEP_US = 4000;
const CURSOR_DIR = GLib.build_filenamev([GLib.get_user_runtime_dir(), 'vitral']);
const DENIED = 'org.freedesktop.DBus.Error.AccessDenied';
const FAILED = 'org.freedesktop.DBus.Error.Failed';

export default class VitralWindows extends Extension {
    enable() {
        // For each window, its frames with when it took them, the oldest
        // first.
        this._places = new Map();
        // CALLERS as last read, when, and the paths it lists.
        this._callersText = null;
        this._callersRead = 0;
        this._callers = new Set();
        // The unique bus names of callers found allowed, oldest first.
        this._allowed = new Set();
        // High-rate cursor datagram watchers keyed by socket path.
        this._cursorWatchers = new Map();
        this._cursorSock = null;
        this._cursorBuf = new Uint8Array(20);
        this._cursorView = new DataView(this._cursorBuf.buffer);
        this._cursorTracker = null;
        this._cursorIds = [];
        this._cursorShapeSeq = 1;
        this._cursorTimerId = 0;
        this._cursorLastUs = 0;
        global.display.connectObject('window-created',
            (display, window) => this._follow(window), this);
        for (const actor of global.get_window_actors())
            this._follow(actor.meta_window);
        this._object = Gio.DBusExportedObject.wrapJSObject(INTERFACE, this);
        this._object.export(Gio.DBus.session, PATH);
        this._name = Gio.bus_own_name_on_connection(
            Gio.DBus.session, NAME, Gio.BusNameOwnerFlags.NONE, null, null);
    }

    disable() {
        this._stopCursorTracking();
        this._cursorWatchers?.clear();
        this._cursorWatchers = null;
        if (this._cursorSock) {
            this._cursorSock.close();
            this._cursorSock = null;
        }
        Gio.bus_unown_name(this._name);
        this._object.unexport();
        this._object = null;
        global.display.disconnectObject(this);
        for (const window of this._places.keys())
            window.disconnectObject(this);
        this._places = null;
        this._allowed = null;
    }

    _follow(window) {
        this._places.set(window, []);
        this._note(window, 0);
        window.connectObject(
            'position-changed', () => this._note(window, GLib.get_monotonic_time()),
            'size-changed', () => this._note(window, GLib.get_monotonic_time()),
            'unmanaged', () => {
                window.disconnectObject(this);
                this._places.delete(window);
            }, this);
    }

    _note(window, time) {
        const places = this._places.get(window);
        const frame = window.get_frame_rect();
        places.push([time, frame.x, frame.y, frame.width, frame.height]);
        if (places.length > KEPT)
            places.shift();
    }

    // The D-Bus methods: each answers once the caller is found allowed.
    GetWindowsAsync(params, invocation) {
        this._answer(invocation, () => this._getWindows(...params));
    }

    ListWindowsAsync(params, invocation) {
        this._answer(invocation, () => this._listWindows(...params));
    }

    MoveWindowAsync(params, invocation) {
        this._answer(invocation, () => this._moveWindow(...params));
    }

    TextFocusAsync(params, invocation) {
        this._answer(invocation, () => this._textFocus(...params));
    }

    WatchCursorAsync(params, invocation) {
        this._answer(invocation, () => this._watchCursor(invocation.get_sender(), ...params));
    }

    GetCursorSpriteAsync(_params, invocation) {
        this._answer(invocation, () => this._getCursorSprite(), true);
    }

    // Answers `invocation` with what `answer` returns (sync or Promise) if its
    // caller is allowed, and refuses it otherwise. When `multi` is true, the
    // return value is already an array matching the method's multiple out args.
    _answer(invocation, answer, multi = false) {
        this._isAllowed(invocation.get_sender()).then(async allowed => {
            if (!allowed) {
                invocation.return_dbus_error(DENIED,
                    'Vitral\'s window list answers only Vitral');
                return;
            }
            const out = invocation.get_method_info().out_args
                .map(arg => arg.signature).join('');
            try {
                const value = await answer();
                const tuple = multi ? value : [value];
                invocation.return_value(new GLib.Variant(`(${out})`, tuple));
            } catch (e) {
                // Also where the extension was disabled meanwhile.
                invocation.return_dbus_error(FAILED, String(e));
            }
        });
    }

    // True if the process of the unique bus name `sender` runs one of the
    // executables CALLERS lists, as /proc/<pid>/exe names it.
    async _isAllowed(sender) {
        const callers = this._readCallers();
        if (!sender || !this._allowed)
            return false;
        if (this._allowed.has(sender))
            return true;
        const text = this._callersText;
        let exe;
        try {
            exe = GLib.file_read_link(`/proc/${await this._pid(sender)}/exe`);
        } catch (e) {
            return false;
        }
        if (!callers.has(exe))
            return false;
        // Not remembered when CALLERS changed meanwhile, or the extension
        // was disabled.
        if (this._allowed && this._callersText === text) {
            this._allowed.add(sender);
            if (this._allowed.size > ALLOWED_KEPT)
                this._allowed.delete(this._allowed.values().next().value);
        }
        return true;
    }

    // The paths CALLERS lists, read again at most once per CALLERS_KEPT.
    // A change forgets the callers found allowed.
    _readCallers() {
        const now = GLib.get_monotonic_time();
        if (this._callersText !== null && now - this._callersRead < CALLERS_KEPT)
            return this._callers;
        this._callersRead = now;
        let text = '';
        try {
            text = new TextDecoder().decode(GLib.file_get_contents(CALLERS)[1]);
        } catch (e) {
            // No file: no caller is allowed.
        }
        if (text !== this._callersText) {
            this._callersText = text;
            this._callers = new Set(text.split('\n').filter(line => line.startsWith('/')));
            this._allowed?.clear();
        }
        return this._callers;
    }

    // The process ID of the unique bus name `sender`, as the bus says.
    _pid(sender) {
        return new Promise((resolve, reject) => {
            Gio.DBus.session.call('org.freedesktop.DBus', '/org/freedesktop/DBus',
                'org.freedesktop.DBus', 'GetConnectionUnixProcessID',
                new GLib.Variant('(s)', [sender]), new GLib.VariantType('(u)'),
                Gio.DBusCallFlags.NONE, -1, null, (connection, result) => {
                    try {
                        resolve(connection.call_finish(result).deepUnpack()[0]);
                    } catch (e) {
                        reject(e);
                    }
                });
        });
    }

    _getWindows(at) {
        // The window actors are in stacking order, the bottom one first;
        // menus and tooltips among them.
        return global.get_window_actors()
            .filter(actor => actor.visible && !actor.meta_window.minimized)
            .reverse()
            .map(actor => {
                const window = actor.meta_window;
                const frame = window.get_frame_rect();
                let place = [frame.x, frame.y, frame.width, frame.height];
                const places = this._places.get(window) ?? [];
                if (at > 0 && places.length > 0) {
                    const then = places.findLast(p => p[0] <= at) ?? places[0];
                    place = then.slice(1);
                }
                return [window.get_id(), ...place];
            });
    }

    // The windows Alt+Tab switches between, on every workspace, the most
    // recently used first.
    _switchable() {
        return global.display.get_tab_list(Meta.TabList.NORMAL, null);
    }

    // The monitor index of each connector, -1 for one GNOME does not have.
    _indices(connectors) {
        const manager = global.backend.get_monitor_manager();
        return connectors.map(c => manager.get_monitor_for_connector(c));
    }

    _listWindows(connectors) {
        const indices = this._indices(connectors);
        const tracker = Shell.WindowTracker.get_default();
        return this._switchable().slice(0, LISTED).map(window => {
            const app = tracker.get_window_app(window)?.get_name() ??
                window.get_wm_class() ?? '';
            const monitor = window.get_monitor();
            return [window.get_id(), window.get_title() ?? '', app, window.minimized,
                monitor < 0 ? -1 : indices.indexOf(monitor)];
        });
    }

    _moveWindow(id, connector) {
        const index = global.backend.get_monitor_manager().get_monitor_for_connector(connector);
        const window = this._switchable().find(w => w.get_id() === id);
        if (index < 0 || !window)
            return false;
        if (window.minimized)
            window.unminimize();
        window.move_to_monitor(index);
        // GNOME 49 and later have is_maximized(), 45-48 get_maximized().
        const maximized = window.is_maximized?.() ?? window.get_maximized() !== 0;
        if (!maximized && !window.is_fullscreen()) {
            const area = window.get_work_area_for_monitor(index);
            const frame = window.get_frame_rect();
            const width = Math.min(frame.width, area.width);
            const height = Math.min(frame.height, area.height);
            window.move_resize_frame(true,
                area.x + Math.floor((area.width - width) / 2),
                area.y + Math.floor((area.height - height) / 2), width, height);
        }
        Main.activateWindow(window);
        return true;
    }

    _textFocus(connectors) {
        const window = global.display.focus_window;
        if (!Main.inputMethod.currentFocus || !window)
            return -1;
        return this._indices(connectors).indexOf(window.get_monitor());
    }

    _watchCursor(sender, path) {
        if (!path) {
            for (const [key, entry] of this._cursorWatchers) {
                if (entry.sender === sender)
                    this._cursorWatchers.delete(key);
            }
            if (this._cursorWatchers.size === 0)
                this._stopCursorTracking();
            return true;
        }
        const prefix = `${CURSOR_DIR}/`;
        if (!path.startsWith(prefix) || path.includes('..') || path.length > 256)
            return false;
        if (!this._cursorSock) {
            this._cursorSock = Gio.Socket.new(
                Gio.SocketFamily.UNIX, Gio.SocketType.DATAGRAM, Gio.SocketProtocol.DEFAULT);
            this._cursorSock.set_blocking(false);
        }
        if (this._cursorWatchers.size >= ALLOWED_KEPT && !this._cursorWatchers.has(path))
            this._cursorWatchers.delete(this._cursorWatchers.keys().next().value);
        this._cursorWatchers.set(path, {sender, addr: Gio.UnixSocketAddress.new(path)});
        this._startCursorTracking();
        this._sendCursorNow();
        return true;
    }

    _resolveCursorTracker() {
        // GNOME 48 and later expose the CursorTracker on Meta.Backend, 45-47 on
        // Meta.CursorTracker.
        return this._cursorTracker ?? global.backend.get_cursor_tracker?.() ??
            Meta.CursorTracker.get_for_display(global.display);
    }

    _startCursorTracking() {
        if (this._cursorTracker)
            return;
        const tracker = this._resolveCursorTracker();
        if (!tracker)
            return;
        this._cursorTracker = tracker;
        this._cursorIds = [
            tracker.connect('position-invalidated', () => this._scheduleCursor(false)),
            tracker.connect('visibility-changed', () => this._scheduleCursor(true)),
            tracker.connect('cursor-changed', () => {
                this._cursorShapeSeq = (this._cursorShapeSeq % 0xffff) + 1;
                this._scheduleCursor(true);
            }),
        ];
    }

    _stopCursorTracking() {
        if (this._cursorTimerId) {
            GLib.source_remove(this._cursorTimerId);
            this._cursorTimerId = 0;
        }
        if (this._cursorTracker) {
            for (const id of this._cursorIds)
                this._cursorTracker.disconnect(id);
            this._cursorIds = [];
            this._cursorTracker = null;
        }
    }

    _getCursorSprite() {
        const empty = [0, 0, 0, 0, 1.0, 0, new Uint8Array(0)];
        const tracker = this._resolveCursorTracker();
        const sprite = tracker?.get_sprite?.();
        if (!sprite)
            return Promise.resolve(empty);
        const w = sprite.get_width();
        const h = sprite.get_height();
        if (w <= 0 || h <= 0 || w > 256 || h > 256)
            return Promise.resolve(empty);
        const [hotX, hotY] = tracker.get_hot();
        const scale = tracker.get_scale?.() ?? 1.0;
        const stream = Gio.MemoryOutputStream.new_resizable();
        return new Promise(resolve => {
            Shell.Screenshot.composite_to_stream(
                sprite, 0, 0, -1, -1, 1.0, null, 0, 0, 1.0, stream, (_obj, res) => {
                    try {
                        const pb = Shell.Screenshot.composite_to_stream_finish(res);
                        stream.close(null);
                        if (!pb || pb.get_n_channels() !== 4)
                            return resolve(empty);
                        return resolve([
                            pb.get_width(), pb.get_height(), hotX, hotY,
                            scale, pb.get_rowstride(), pb.read_pixel_bytes().toArray(),
                        ]);
                    } catch (_e) {
                        try { stream.close(null); } catch (_) {}
                        return resolve(empty);
                    }
                });
        });
    }

    _scheduleCursor(immediate) {
        if (!this._cursorWatchers || this._cursorWatchers.size === 0)
            return;
        const now = GLib.get_monotonic_time();
        if (immediate || now - this._cursorLastUs >= CURSOR_STEP_US) {
            if (this._cursorTimerId) {
                GLib.source_remove(this._cursorTimerId);
                this._cursorTimerId = 0;
            }
            this._sendCursorNow();
            return;
        }
        if (!this._cursorTimerId) {
            this._cursorTimerId = GLib.timeout_add(GLib.PRIORITY_HIGH_IDLE, 4, () => {
                this._cursorTimerId = 0;
                this._sendCursorNow();
                return GLib.SOURCE_REMOVE;
            });
        }
    }

    _sendCursorNow() {
        if (!this._cursorTracker || !this._cursorSock || !this._cursorWatchers?.size)
            return;
        const [pt] = this._cursorTracker.get_pointer();
        const visible = this._cursorTracker.get_pointer_visible() ? 1 : 0;
        const flags = (visible | ((this._cursorShapeSeq & 0xffff) << 16)) >>> 0;
        this._cursorView.setFloat64(0, pt.x, true);
        this._cursorView.setFloat64(8, pt.y, true);
        this._cursorView.setUint32(16, flags, true);
        this._cursorLastUs = GLib.get_monotonic_time();
        for (const [path, entry] of this._cursorWatchers) {
            try {
                this._cursorSock.send_to(entry.addr, this._cursorBuf, null);
            } catch (e) {
                // Socket vanished or peer closed: drop dead watcher.
                if (e.matches?.(Gio.IOErrorEnum, Gio.IOErrorEnum.WOULD_BLOCK))
                    continue;
                this._cursorWatchers.delete(path);
            }
        }
        if (this._cursorWatchers.size === 0)
            this._stopCursorTracking();
    }
}
