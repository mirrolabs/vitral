// SPDX-License-Identifier: AGPL-3.0-only
//
// A KWin script that tells vitral-display, over D-Bus, which windows a user
// would switch between and which monitors there are, and moves the windows
// it asks for (docs/bring-windows.md). vitral-display loads it through
// KWin's scripting interface, with its own D-Bus name, object path and
// interface in place of the three names below, and unloads it when it ends.
//
// Four times a second it calls Tick on vitral-display: with the windows and
// monitors where they changed since the last call (else an empty string),
// and the moves it made since; the answer is the moves asked for. It stops
// once vitral-display no longer answers.

const SERVICE = "@SERVICE@";
const PATH = "@PATH@";
const INTERFACE = "@INTERFACE@";
// The most windows listed, as GNOME's extension lists.
const LISTED = 64;
// Ticks without an answer before the script stops: two seconds.
const PATIENCE = 8;

// Window identifiers, the most recently activated first.
let recent = [];
let sent = "";
let done = [];
let waiting = 0;
const timer = new QTimer();

function id(window) {
    return window.internalId.toString();
}

// The windows Alt+Tab switches between: normal windows and dialogs of
// their own, not those that ask to be left out of it.
function switchable(window) {
    const normal = window.normalWindow || (window.dialog && !window.transient);
    return normal && !window.skipSwitcher && !window.deleted;
}

function monitors() {
    const order = workspace.screenOrder || workspace.screens;
    return order.map(output => ({
        name: output.name,
        model: output.model || "",
    }));
}

function windows() {
    const stacked = workspace.stackingOrder.map(id).reverse();
    const rank = window => {
        const used = recent.indexOf(id(window));
        return used >= 0 ? used : 1000 + stacked.indexOf(id(window));
    };
    return workspace.windowList()
        .filter(switchable)
        .sort((a, b) => rank(a) - rank(b))
        .slice(0, LISTED)
        .map(window => ({
            id: id(window),
            title: window.caption || "",
            app: window.resourceClass || "",
            monitor: window.output ? window.output.name : "",
            minimized: window.minimized,
        }));
}

function maximized(window, before) {
    if (window.maximizeMode !== undefined)
        return window.maximizeMode === 3;
    const frame = window.frameGeometry;
    return frame.width >= before.width && frame.height >= before.height;
}

// Moves the window `key` to the monitor `name`, as the user could: shown
// again if minimised, onto the current virtual desktop, kept within the
// monitor's usable area and centred unless maximised, and activated.
function bring(key, name) {
    const window = workspace.windowList().find(w => id(w) === key && switchable(w));
    const output = workspace.screens.find(o => o.name === name);
    if (!window || !output)
        return false;
    if (window.minimized)
        window.minimized = false;
    if (!window.onAllDesktops)
        window.desktops = [workspace.currentDesktop];
    const before = workspace.clientArea(KWin.MaximizeArea, window);
    const whole = maximized(window, before);
    workspace.sendClientToScreen(window, output);
    if (!whole && !window.fullScreen) {
        const area = workspace.clientArea(KWin.MaximizeArea, output, workspace.currentDesktop);
        const frame = window.frameGeometry;
        const width = Math.min(frame.width, area.width);
        const height = Math.min(frame.height, area.height);
        window.frameGeometry = {
            x: area.x + Math.floor((area.width - width) / 2),
            y: area.y + Math.floor((area.height - height) / 2),
            width: width,
            height: height,
        };
    }
    workspace.activeWindow = window;
    return true;
}

function tick() {
    if (waiting > PATIENCE) {
        timer.stop();
        return;
    }
    const now = JSON.stringify({monitors: monitors(), windows: windows()});
    const changed = now !== sent;
    const report = JSON.stringify({state: changed ? JSON.parse(now) : null, done: done});
    done = [];
    waiting += 1;
    callDBus(SERVICE, PATH, INTERFACE, "Tick", report, answer => {
        waiting = 0;
        if (changed)
            sent = now;
        let asked = [];
        try {
            asked = JSON.parse(answer);
        } catch (e) {
            return;
        }
        for (const move of asked)
            done.push([move[0], bring(move[0], move[1])]);
    });
}

workspace.windowActivated.connect(window => {
    if (!window)
        return;
    recent = [id(window)].concat(recent.filter(key => key !== id(window))).slice(0, 256);
});

timer.interval = 250;
timer.timeout.connect(tick);
timer.start();
tick();
