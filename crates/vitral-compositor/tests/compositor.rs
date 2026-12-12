// SPDX-License-Identifier: AGPL-3.0-only
//! End to end: a Wayland client draws into the compositor, and the receiver at
//! the other end of an encrypted TCP link shows exactly those pixels. Input
//! sent by the receiver reaches the client, and popups appear next to their
//! window.
#![cfg(target_os = "linux")]

use std::io::Write;
use std::net::TcpListener;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::{Duration, Instant};

use vitral_proto::{buttons, Message};
use vitral_transport::MessageWriter;
use wayland_client::globals::registry_queue_init;
use wayland_client::protocol::{wl_compositor, wl_shm};
use wayland_client::Connection;
use wayland_protocols::wp::cursor_shape::v1::client::wp_cursor_shape_device_v1;
use wayland_protocols::xdg::shell::client::{xdg_positioner, xdg_wm_base};

mod support;

use support::client::*;
use support::*;

#[test]
fn a_window_drawn_by_a_client_reaches_the_receiver() {
    let mut s = open_session();

    // The first frame, then one with a block changed in the middle.
    let first: Vec<u32> = (0..W * H)
        .map(|i| i.wrapping_mul(2_654_435_761) & 0x00ff_ffff)
        .collect();
    let mut second = first.clone();
    for y in 10..20 {
        for x in 20..36 {
            second[(y * W + x) as usize] = 0x00ff_0000;
        }
    }
    let (file, bufs) = buffers(&s, &[first.clone(), second.clone()], (W, H));

    s.surface.attach(Some(&bufs[0]), 0, 0);
    s.surface.damage_buffer(0, 0, W as i32, H as i32);
    s.surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();
    wait_for(&s.shown, &first);

    s.surface.attach(Some(&bufs[1]), 0, 0);
    s.surface.damage_buffer(20, 10, 16, 10);
    s.surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();
    wait_for(&s.shown, &second);

    // The file is only read, never mapped: rewriting it in place and
    // committing again is picked up too.
    file.write_all_at(&bytes(&first), 0).unwrap();
    s.surface.attach(Some(&bufs[0]), 0, 0);
    s.surface.damage_buffer(0, 0, W as i32, H as i32);
    s.surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();
    wait_for(&s.shown, &first);
}

#[test]
fn input_reaches_the_window_and_popups_open_and_close() {
    let mut s = open_session();
    let window = vec![0x0020_4060; (W * H) as usize];
    let (_file, bufs) = buffers(&s, std::slice::from_ref(&window), (W, H));
    s.surface.attach(Some(&bufs[0]), 0, 0);
    s.surface.damage_buffer(0, 0, W as i32, H as i32);
    s.surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();
    wait_for(&s.shown, &window);

    // Pointer over the window, a click, and a key (KEY_A).
    let (x, y) = (ORIGIN.0 as i32 + 10, ORIGIN.1 as i32 + 7);
    send_input(
        &s.input,
        &[
            Message::PointerMotion { output: 0, x, y },
            Message::PointerButton {
                button: buttons::LEFT,
                pressed: true,
            },
            Message::PointerButton {
                button: buttons::LEFT,
                pressed: false,
            },
            Message::Key {
                key: 30,
                pressed: true,
            },
            Message::Key {
                key: 30,
                pressed: false,
            },
        ],
    );
    s.client.pump(&mut s.queue, |c| c.keys.len() == 2);
    assert_eq!(s.client.pointer_enter, Some((10.0, 7.0)));
    assert_eq!(
        s.client.buttons,
        [(buttons::LEFT, true), (buttons::LEFT, false)]
    );
    assert!(s.client.keyboard_focus);
    assert_eq!(s.client.keys, [(30, true), (30, false)]);

    // The client asks for the text cursor; the receiver is told its name.
    let pointer = s.client.pointer.clone().unwrap();
    let device = s.cursor_shape.get_pointer(&pointer, &s.qh, ());
    device.set_shape(
        s.client.pointer_serial.unwrap(),
        wp_cursor_shape_device_v1::Shape::Text,
    );
    s.queue.roundtrip(&mut s.client).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !s.cursors.lock().unwrap().iter().any(|n| n == "text") {
        assert!(Instant::now() < deadline, "the cursor shape never arrived");
        thread::sleep(Duration::from_millis(10));
    }

    // A popup, like a menu, anchored at (5, 5) of the window.
    const PW: u32 = 20;
    const PH: u32 = 12;
    let positioner = s.wm_base.create_positioner(&s.qh, ());
    positioner.set_size(PW as i32, PH as i32);
    positioner.set_anchor_rect(5, 5, 1, 1);
    positioner.set_anchor(xdg_positioner::Anchor::TopLeft);
    positioner.set_gravity(xdg_positioner::Gravity::BottomRight);
    let popup_surface = s.compositor.create_surface(&s.qh, ());
    let popup_xdg = s.wm_base.get_xdg_surface(&popup_surface, &s.qh, true);
    let _popup = popup_xdg.get_popup(Some(&s.xdg), &positioner, &s.qh, ());
    popup_surface.commit();
    s.client.pump(&mut s.queue, |c| c.popup_configured);

    let menu = vec![0x00ee_ee00; (PW * PH) as usize];
    let (_menu_file, menu_bufs) = buffers(&s, std::slice::from_ref(&menu), (PW, PH));
    popup_surface.attach(Some(&menu_bufs[0]), 0, 0);
    popup_surface.damage_buffer(0, 0, PW as i32, PH as i32);
    popup_surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();
    wait_for_block(&s.shown, (ORIGIN.0 + 5, ORIGIN.1 + 5), (PW, PH), &menu);

    // A click outside the popup closes it.
    send_input(
        &s.input,
        &[
            Message::PointerMotion {
                output: 0,
                x: 300,
                y: 220,
            },
            Message::PointerButton {
                button: buttons::LEFT,
                pressed: true,
            },
        ],
    );
    s.client.pump(&mut s.queue, |c| c.popup_done);
}

#[test]
fn subsurfaces_are_drawn_into_their_window() {
    let mut s = open_session();
    let subcompositor = s.subcompositor.clone();
    const SW: u32 = 16;
    const SH: u32 = 12;
    const AT: (u32, u32) = (10, 8);
    let window = vec![0x0020_4060; (W * H) as usize];
    let child = vec![0x00c0_3020; (SW * SH) as usize];
    let (_file, bufs) = buffers(&s, std::slice::from_ref(&window), (W, H));
    let (_child_file, child_bufs) = buffers(&s, std::slice::from_ref(&child), (SW, SH));

    // A synchronized subsurface: its content appears with the parent's commit.
    let child_surface = s.compositor.create_surface(&s.qh, ());
    let subsurface = subcompositor.get_subsurface(&child_surface, &s.surface, &s.qh, ());
    subsurface.set_position(AT.0 as i32, AT.1 as i32);
    child_surface.attach(Some(&child_bufs[0]), 0, 0);
    child_surface.damage_buffer(0, 0, SW as i32, SH as i32);
    child_surface.commit();
    s.surface.attach(Some(&bufs[0]), 0, 0);
    s.surface.damage_buffer(0, 0, W as i32, H as i32);
    s.surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();

    let mut expected = window.clone();
    for y in AT.1..AT.1 + SH {
        for x in AT.0..AT.0 + SW {
            expected[(y * W + x) as usize] = 0x00c0_3020;
        }
    }
    wait_for(&s.shown, &expected);

    // Moving the subsurface takes effect with the parent's next commit.
    subsurface.set_position(0, 0);
    s.surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();
    let mut moved = window.clone();
    for y in 0..SH {
        for x in 0..SW {
            moved[(y * W + x) as usize] = 0x00c0_3020;
        }
    }
    wait_for(&s.shown, &moved);
}

#[test]
fn dragging_a_window_moves_its_layer() {
    let mut s = open_session();
    let window: Vec<u32> = (0..W * H).map(|i| 0x0010_2030 + i).collect();
    let (_file, bufs) = buffers(&s, std::slice::from_ref(&window), (W, H));
    s.surface.attach(Some(&bufs[0]), 0, 0);
    s.surface.damage_buffer(0, 0, W as i32, H as i32);
    s.surface.commit();
    s.queue.roundtrip(&mut s.client).unwrap();
    wait_for(&s.shown, &window);

    // Press on the window, as on a title bar, and let the client ask to move.
    let (x, y) = (ORIGIN.0 as i32 + 5, ORIGIN.1 as i32 + 5);
    send_input(
        &s.input,
        &[
            Message::PointerMotion { output: 0, x, y },
            Message::PointerButton {
                button: buttons::LEFT,
                pressed: true,
            },
        ],
    );
    s.client.pump(&mut s.queue, |c| !c.buttons.is_empty());
    s.toplevel._move(&s.seat, s.client.button_serial.unwrap());
    s.queue.roundtrip(&mut s.client).unwrap();

    // The window follows the pointer until the button is released, without
    // the client drawing anything.
    send_input(
        &s.input,
        &[
            Message::PointerMotion {
                output: 0,
                x: x + 40,
                y: y + 30,
            },
            Message::PointerButton {
                button: buttons::LEFT,
                pressed: false,
            },
            Message::PointerMotion {
                output: 0,
                x: x + 90,
                y: y + 90,
            },
        ],
    );
    wait_for_block(&s.shown, (ORIGIN.0 + 40, ORIGIN.1 + 30), (W, H), &window);
    // After the release, the last motion does not move it any further.
    thread::sleep(Duration::from_millis(300));
    wait_for_block(&s.shown, (ORIGIN.0 + 40, ORIGIN.1 + 30), (W, H), &window);
}

#[test]
fn windows_survive_the_receiver_and_reach_the_next_one() {
    let runtime = tempfile::tempdir().unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let (shown, input, _) = receive_once(listener.try_clone().unwrap());
    let (_compositor, socket) = start_compositor(&addr, runtime.path());

    let conn = Connection::from_socket(UnixStream::connect(&socket).unwrap()).unwrap();
    let (globals, mut queue) = registry_queue_init::<Client>(&conn).unwrap();
    let qh = queue.handle();
    let compositor: wl_compositor::WlCompositor = globals.bind(&qh, 4..=6, ()).unwrap();
    let shm: wl_shm::WlShm = globals.bind(&qh, 1..=1, ()).unwrap();
    let wm_base: xdg_wm_base::XdgWmBase = globals.bind(&qh, 1..=5, ()).unwrap();
    let surface = compositor.create_surface(&qh, ());
    let xdg = wm_base.get_xdg_surface(&surface, &qh, false);
    let _toplevel = xdg.get_toplevel(&qh, ());
    surface.commit();
    let mut client = Client::default();
    client.pump(&mut queue, |c| c.configured);

    let window: Vec<u32> = (0..W * H).map(|i| 0x0030_1000 + i).collect();
    let mut file = tempfile::tempfile().unwrap();
    file.write_all(&bytes(&window)).unwrap();
    let pool = shm.create_pool(file.as_fd(), (W * H * 4) as i32, &qh, ());
    let buffer = pool.create_buffer(
        0,
        W as i32,
        H as i32,
        (W * 4) as i32,
        wl_shm::Format::Xrgb8888,
        &qh,
        (),
    );
    surface.attach(Some(&buffer), 0, 0);
    surface.damage_buffer(0, 0, W as i32, H as i32);
    surface.commit();
    queue.roundtrip(&mut client).unwrap();
    wait_for(&shown, &window);

    // The receiver leaves, as a reloaded web page does. The client keeps
    // running, and the next receiver gets its window without any redraw.
    let second = receive_once(listener);
    input.lock().unwrap().as_mut().unwrap().close().unwrap();
    queue.roundtrip(&mut client).unwrap();
    wait_for(&second.0, &window);
    queue.roundtrip(&mut client).unwrap();
}
