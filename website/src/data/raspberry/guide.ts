// SPDX-License-Identifier: CC-BY-4.0
/*
 * The Raspberry Pi guide's structure and commands, the same in every
 * language: which icon, illustration and commands go with each item of the
 * copy (./types.ts). The facts come from docs/raspberry-pi.md,
 * docs/raspberry-pi-sender.md, docs/usb.md and the scripts they name.
 */
import { SITE_URL, type Lang } from '../site';
import { wasmBindgenVersion } from './repo';
export { piGuidePath, piGuideUrl } from './paths';

/** Languages with a PDF of the guide in public/guides (made by
 *  scripts/raspberry-guide-pdf.cjs); the others print the page to PDF. */
export const PDF_LANGS: readonly Lang[] = ['es', 'en'];
export const pdfPath = (lang: Lang) => `/guides/vitral-raspberry-pi-${lang}.pdf`;

/** The sender's address in the examples, as the docs give it. */
const SENDER = 'http://192.168.1.10:7421';

export const CMD = {
  aptScreen: 'sudo apt install chromium curl',
  getScript: `curl -fsSLO ${SITE_URL}/scripts/raspberry-pi.sh`,
  runScript: `bash raspberry-pi.sh ${SENDER}`,
  blanking: 'sudo raspi-config nonint do_blanking 1',
  reboot: 'sudo reboot',
  usbApt: 'sudo apt install dnsmasq-base',
  usbGet: `curl -fsSLO ${SITE_URL}/scripts/usb-gadget.sh`,
  usbRun: 'sudo bash usb-gadget.sh && sudo reboot',
  usbScript: `bash raspberry-pi.sh http://10.55.0.2:7421 ${SENDER}`,
  raspiConfig: 'sudo raspi-config',
  aptBuild:
    'sudo apt install build-essential clang pkg-config libpipewire-0.3-dev \\\n' +
    '    libgstreamer1.0-dev libgstreamer-plugins-base1.0-dev \\\n' +
    '    gstreamer1.0-plugins-good gstreamer1.0-plugins-bad',
  rustup: "curl --proto '=https' -sSf https://sh.rustup.rs | sh",
  cargoEnv: '. "$HOME/.cargo/env"',
  clone: 'git clone https://github.com/mirrolabs/vitral && cd vitral',
  build: 'cargo build --release --bin vitral-display',
  wasmTarget: 'rustup target add wasm32-unknown-unknown',
  wasmBindgen: `cargo install wasm-bindgen-cli --version ${wasmBindgenVersion()}`,
  buildWeb: 'scripts/build-web.sh',
  run: 'target/release/vitral-display --web 0.0.0.0:7421',
  address: 'hostname -I',
  copyRc: 'mkdir -p ~/.config/labwc && cp -n /etc/xdg/labwc/rc.xml ~/.config/labwc/',
  keybinds:
    '<keybind key="W-A-S-F11"><action name="VirtualOutputAdd" output_name="VITRAL-1" /></keybind>\n' +
    '<keybind key="W-A-S-F12"><action name="VirtualOutputRemove" output_name="VITRAL-1" /></keybind>',
  reconfigure: 'labwc --reconfigure',
  encoders: 'target/release/vitral-display --list-video-encoders',
  videoSoftware: 'target/release/vitral-display --web 0.0.0.0:7421 --video software',
  videoOff: 'target/release/vitral-display --web 0.0.0.0:7421 --video off',
} as const;
export type CmdKey = keyof typeof CMD;

/** Commands typed in a shell get a prompt; a file's lines do not. */
export const NO_PROMPT: readonly CmdKey[] = ['keybinds'];

export type IconName =
  | 'board' | 'power' | 'sd' | 'hdmi' | 'network' | 'phone' | 'tv' | 'terminal' | 'copy' | 'download'
  | 'print' | 'check' | 'usb' | 'keyboard' | 'cursor' | 'touch' | 'devices' | 'refresh' | 'info';
export type ArtKind = 'flash' | 'plug' | 'terminal' | 'address' | 'boot' | 'pair' | 'desktop' | 'build' | 'qr';

export interface StepPlan {
  art: ArtKind;
  cmds: readonly CmdKey[];
}

export const SCREEN = {
  need: ['board', 'power', 'sd', 'hdmi', 'network'] as const,
  steps: [
    { art: 'flash', cmds: [] },
    { art: 'plug', cmds: [] },
    { art: 'terminal', cmds: ['aptScreen'] },
    { art: 'address', cmds: [] },
    { art: 'terminal', cmds: ['getScript', 'runScript'] },
    { art: 'boot', cmds: ['blanking', 'reboot'] },
    { art: 'pair', cmds: [] },
  ] satisfies StepPlan[],
  tips: ['keyboard', 'refresh', 'check'] as const,
  usb: ['usbApt', 'usbGet', 'usbRun', 'usbScript'] as const,
};

export const PHONE = {
  need: ['board', 'power', 'sd', 'network', 'phone'] as const,
  steps: [
    { art: 'desktop', cmds: ['raspiConfig'] },
    { art: 'terminal', cmds: ['aptBuild', 'rustup', 'cargoEnv'] },
    { art: 'build', cmds: ['clone', 'build'] },
    { art: 'build', cmds: ['wasmTarget', 'wasmBindgen', 'buildWeb'] },
    { art: 'terminal', cmds: ['run'] },
    { art: 'qr', cmds: ['address'] },
    { art: 'pair', cmds: [] },
  ] satisfies StepPlan[],
  works: ['tv', 'cursor', 'touch', 'devices'] as const,
  monitor: ['copyRc', 'keybinds', 'reconfigure'] as const,
  video: [['encoders'], ['videoSoftware'], ['videoOff']] as const,
};
