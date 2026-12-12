// SPDX-License-Identifier: AGPL-3.0-only
// The pointer of a display: drawn by the receivers, not in its pictures.
//
// Written from Microsoft's reference pages for IddCxMonitorSetupHardwareCursor,
// IDARG_IN_SETUP_HWCURSOR, IDDCX_CURSOR_CAPS and IddCxMonitorQueryHardwareCursor;
// the names and values of IDDCX_XOR_CURSOR_SUPPORT, which has no page of its
// own, are those its declaration in the Driver Kit's IddCx.h gives.
//
// By default the system draws the pointer into a display's pictures (a
// software cursor) whenever a mode is committed on its path. A display that
// says it has a cursor of its own (a hardware cursor) is spared that: the
// system then leaves the pointer out and only signals an event when it moves
// or changes. Vitral's sender reads the pointer from the system and sends it
// to the receivers apart, so every move over a display no longer makes a
// picture to compose, record and code. The driver never reads the cursor
// (IddCxMonitorQueryHardwareCursor is for drivers that draw it); the event
// is only there because the system asks for one.

#include "driver.h"

namespace vitral {

namespace {

// The sizes offered, the largest first: Windows' largest pointer is 256
// pixels a side. A size the system refuses is tried smaller; a pointer
// larger than the size accepted is drawn by the system, as before.
constexpr UINT kSizes[] = {256, 128, 64};

}  // namespace

HANDLE MakeCursorEvent() {
    // Automatic reset, so that a signal no one waits for does not linger.
    return CreateEventW(nullptr, FALSE, FALSE, nullptr);
}

bool SetUpCursor(IDDCX_MONITOR monitor, HANDLE cursor_event) {
    if (cursor_event == nullptr) {
        return false;
    }
    for (const UINT size : kSizes) {
        IDARG_IN_SETUP_HWCURSOR setup = {};
        setup.CursorInfo.Size = sizeof(setup.CursorInfo);
        // Masked-color cursors (and monochrome ones, which the system turns
        // into masked-color ones) are taken as they are, as alpha ones are:
        // no kind of pointer falls back to being drawn into the pictures.
        setup.CursorInfo.ColorXorCursorSupport = IDDCX_XOR_CURSOR_SUPPORT_FULL;
        setup.CursorInfo.AlphaCursorSupport = TRUE;
        setup.CursorInfo.MaxX = size;
        setup.CursorInfo.MaxY = size;
        setup.hNewCursorDataAvailable = cursor_event;
        if (NT_SUCCESS(IddCxMonitorSetupHardwareCursor(monitor, &setup))) {
            return true;
        }
    }
    return false;
}

}  // namespace vitral
