// SPDX-License-Identifier: AGPL-3.0-only
// Where the computer's sound plays. The computer plays its sound on one
// device at a time, the one its user chose: the corner menu's "Sound here"
// and its pin (menu.js) say where it is, and move it here, or mute it here
// (spec section 5.18), through toggleSound(); onSound() tells them where it
// is each time it changes.
//
// Persists the user's choice in localStorage so reloading the page remembers
// that sound was enabled here and resumes playback automatically (or on the
// very first tap/key if the browser's autoplay policy suspends AudioContext).

import { TEXTS } from './texts.js';

const TEXT = TEXTS.sound;

const ELSEWHERE = 0;
const HERE = 1;
const MUTED = 2;
const OFF = 3;
const STORAGE_KEY = 'vitral.sound.wanted';

let link = null;
let state = null;
let context = null;
let workletLoading = false;
let autoAskedLink = null;
let gestureArmed = false;

// What was played, for tests (scripts/audio-test.cjs).
self.vitralSound = { state: null, name: '', stats: null };

function loadWanted() {
  try {
    return localStorage.getItem(STORAGE_KEY) === '1';
  } catch (_) {
    return false;
  }
}

function saveWanted(wanted) {
  try {
    localStorage.setItem(STORAGE_KEY, wanted ? '1' : '0');
  } catch (_) {
    // Private browsing or blocked storage: ignore.
  }
}

// A port for the link side; the sound's controls show once the link side
// says where the sound is.
export function soundPort() {
  const channel = new MessageChannel();
  link = channel.port1;
  autoAskedLink = null;
  link.onmessage = (event) => {
    const m = event.data;
    if (typeof m.owner === 'number') show(m.owner, m.name);
  };
  // A worklet made before the link side started gets a new port to it.
  if (context) connectWorklet();
  return channel.port2;
}

// What listens to where the sound is (onSound).
const listeners = new Set();

/**
 * Calls `listener(sound)` now and each time where the sound plays changes:
 * `sound` says whether the computer has sound for this device at all
 * (`available`), whether it plays here (`here`, and `playing` once the
 * browser plays it), is muted here (`muted`), and where else it plays
 * (`name`), with a `label` that says it.
 */
export function onSound(listener) {
  listeners.add(listener);
  listener(now());
}

function now() {
  const playing = context?.state === 'running';
  const name = self.vitralSound.name || '';
  const label =
    state === HERE ? (playing ? TEXT.here : TEXT.tap)
      : state === MUTED ? TEXT.muted
        : name ? TEXT.on(name) : TEXT.play;
  return {
    available: state !== OFF && state !== null,
    here: state === HERE,
    playing: state === HERE && playing,
    muted: state === MUTED,
    name: state === ELSEWHERE ? name : '',
    label,
  };
}

// If autoplay suspended AudioContext after a page reload, unlock playback on
// the very first tap, click, or remote keypress anywhere on the screen.
function armGestureResume() {
  if (gestureArmed || typeof window === 'undefined') return;
  gestureArmed = true;
  const unlock = () => {
    gestureArmed = false;
    window.removeEventListener('pointerdown', unlock, true);
    window.removeEventListener('keydown', unlock, true);
    if (!loadWanted() || state === OFF || state === null) return;
    startContext();
    if (state !== HERE) {
      link?.postMessage({ want: true });
    }
  };
  window.addEventListener('pointerdown', unlock, { capture: true, passive: true });
  window.addEventListener('keydown', unlock, { capture: true, passive: true });
}

function show(owner, name) {
  if (typeof owner !== 'number') return;
  state = owner;
  self.vitralSound.state = owner;
  self.vitralSound.name = name;
  // Restore sound automatically after page reload when the user previously enabled it.
  if (owner !== OFF && loadWanted()) {
    if (owner !== HERE && link && autoAskedLink !== link) {
      autoAskedLink = link;
      link.postMessage({ want: true });
    }
    if (!context || context.state !== 'running') {
      startContext();
      if (!context || context.state !== 'running') {
        armGestureResume();
      }
    }
  }
  const sound = now();
  for (const listener of listeners) listener(sound);
}

function loadWorklet(ctx) {
  if (workletLoading || self.vitralSound.node) return;
  workletLoading = true;
  ctx.audioWorklet.addModule('audio-worklet.js').then(() => {
    workletLoading = false;
    if (ctx !== context || ctx.state === 'closed') return;
    const node = new AudioWorkletNode(ctx, 'vitral-audio', {
      numberOfInputs: 0,
      outputChannelCount: [2],
    });
    node.port.onmessage = (e) => {
      if (e.data.stats) self.vitralSound.stats = e.data.stats;
    };
    node.connect(ctx.destination);
    self.vitralSound.node = node;
    connectWorklet();
  }, (e) => {
    workletLoading = false;
    console.warn(`vitral: audio worklet: ${e}`);
  });
}

// Made in the tap itself (or restored on reload), then resumed if stopped.
function startContext() {
  if (!context || context.state === 'closed') {
    self.vitralSound.node = null;
    workletLoading = false;
    const Context = self.AudioContext || self.webkitAudioContext;
    if (!Context) return;
    context = new Context({ latencyHint: 'interactive', sampleRate: 48000 });
    context.onstatechange = () => show(state, self.vitralSound.name);
  }
  loadWorklet(context);
  if (context.state !== 'running') {
    context.resume().then(
      () => show(state, self.vitralSound.name),
      () => armGestureResume(),
    );
  }
}

// A channel between the worklet and the link side, which decodes.
function connectWorklet() {
  const node = self.vitralSound.node;
  if (!node || !link) return;
  const channel = new MessageChannel();
  node.port.postMessage({ link: channel.port1 }, [channel.port1]);
  link.postMessage({ worklet: channel.port2 }, [channel.port2]);
}

/**
 * Moves the sound here, or mutes it here when it plays here: called in a
 * tap, in which the browser lets the page start playing.
 */
export function toggleSound() {
  const wasRunning = context?.state === 'running' && !!self.vitralSound.node;
  startContext();
  if (state === HERE) {
    // Heard now: a tap while the AudioContext is suspended wakes playback
    // instead of muting.
    if (!wasRunning) {
      saveWanted(true);
      show(state, self.vitralSound.name);
      return;
    }
    saveWanted(false);
    link?.postMessage({ want: false });
  } else if (state !== OFF && state !== null) {
    saveWanted(true);
    link?.postMessage({ want: true });
  }
}

if (typeof document !== 'undefined') {
  document.addEventListener('visibilitychange', () => {
    if (!document.hidden && context && context.state !== 'running' && context.state !== 'closed') {
      context.resume().then(() => show(state, self.vitralSound.name), () => {});
    }
  });
}
