// SPDX-License-Identifier: AGPL-3.0-only
// Reading the computer's QR code with the camera, in the page: the page kept
// on a home screen connects to a computer whose address changed without
// leaving it. The camera is asked for only when the button is pressed; its
// pictures are read on this device (computerInPicture, in Rust) and go
// nowhere. Where there is no camera, or the page is not secure, there is no
// button. The overlay shows one button at a time: while it offers its own
// action (`.take-back`, src/page/overlay.rs), the scanner is a quiet link
// under that action instead.

import { TEXTS } from './texts.js';

const TEXT = TEXTS.scan;

export function offerScan(computerInPicture) {
  if (!window.isSecureContext || !navigator.mediaDevices?.getUserMedia) return;
  const button = document.getElementById('scan');
  if (!button) return;
  button.textContent = TEXT.button;
  button.hidden = false;
  button.addEventListener('click', () => scan(computerInPicture));
  const overlay = document.getElementById('overlay');
  if (!overlay) return;
  // The overlay is redrawn whole for each status, so the observer checks
  // each redraw before it is painted.
  const follow = () => {
    const action = overlay.querySelector('.take-back');
    button.hidden = Boolean(action);
    if (!action || overlay.querySelector('.scan-other')) return;
    const other = document.createElement('button');
    other.type = 'button';
    other.className = 'scan-other';
    other.textContent = TEXT.other;
    other.addEventListener('click', () => scan(computerInPicture));
    action.after(other);
  };
  new MutationObserver(follow).observe(overlay, { childList: true });
  follow();
}

async function scan(computerInPicture) {
  const view = document.createElement('div');
  view.id = 'scanner';
  const video = document.createElement('video');
  video.muted = true;
  video.playsInline = true;
  video.setAttribute('playsinline', '');
  const hint = document.createElement('p');
  hint.textContent = TEXT.hint;
  const cancel = document.createElement('button');
  cancel.className = 'pill';
  cancel.textContent = TEXT.cancel;
  view.append(video, hint, cancel);
  document.body.append(view);
  let stream;
  let done = false;
  const close = () => {
    done = true;
    stream?.getTracks().forEach((track) => track.stop());
    view.remove();
  };
  cancel.addEventListener('click', close);
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      video: { facingMode: { ideal: 'environment' } },
      audio: false,
    });
  } catch {
    hint.textContent = TEXT.denied;
    return;
  }
  if (done) {
    stream.getTracks().forEach((track) => track.stop());
    return;
  }
  video.srcObject = stream;
  await video.play().catch(() => {});
  const canvas = document.createElement('canvas');
  const context = canvas.getContext('2d', { willReadFrequently: true });
  const look = () => {
    if (done) return;
    const scale = Math.min(1, 720 / Math.max(video.videoWidth, video.videoHeight, 1));
    const width = Math.round(video.videoWidth * scale);
    const height = Math.round(video.videoHeight * scale);
    if (width > 0 && height > 0) {
      canvas.width = width;
      canvas.height = height;
      context.drawImage(video, 0, 0, width, height);
      const picture = context.getImageData(0, 0, width, height);
      const found = computerInPicture(new Uint8Array(picture.data.buffer), width, height);
      if (found) {
        close();
        // The page starts again with this computer, and keeps it.
        if (location.hash === found) location.reload();
        else location.hash = found;
        return;
      }
    }
    setTimeout(look, 150);
  };
  look();
}
