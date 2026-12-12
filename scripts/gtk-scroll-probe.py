#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-only
#
# A full-screen GTK 4 window that scrolls both ways and prints where its
# content is each time it moves: `scroll MS X Y`, MS on GLib's monotonic
# clock, X and Y in the window's logical pixels. scripts/touch-drag-test.cjs
# reads it to measure how far a finger dragged on a device scrolls a GTK
# program, and whether it goes on (kinetic scrolling) once the finger lifts.
#
# Needs PyGObject with GTK 4 (python3-gi, gir1.2-gtk-4.0).

import sys

import gi

gi.require_version("Gtk", "4.0")
from gi.repository import GLib, Gtk  # noqa: E402


def activate(app):
    window = Gtk.ApplicationWindow(application=app, title="gtk-scroll-probe")
    scrolled = Gtk.ScrolledWindow()
    scrolled.set_kinetic_scrolling(True)
    content = Gtk.DrawingArea()
    content.set_content_width(200000)
    content.set_content_height(200000)
    scrolled.set_child(content)
    window.set_child(scrolled)
    across, down = scrolled.get_hadjustment(), scrolled.get_vadjustment()

    def moved(_adjustment):
        ms = GLib.get_monotonic_time() / 1000
        print(f"scroll {ms:.1f} {across.get_value():.1f} {down.get_value():.1f}", flush=True)

    across.connect("value-changed", moved)
    down.connect("value-changed", moved)
    window.fullscreen()
    window.present()
    print("ready", flush=True)


app = Gtk.Application(application_id="org.vitral.GtkScrollProbe")
app.connect("activate", activate)
sys.exit(app.run([]))
