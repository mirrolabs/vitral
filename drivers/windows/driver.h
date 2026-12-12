// SPDX-License-Identifier: AGPL-3.0-only
// Vitral's display driver: an indirect display driver (IddCx, user mode)
// whose displays Vitral shows on other devices. What its parts share.

#pragma once

#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <wudfwdm.h>
#include <wdf.h>
#include <iddcx.h>

#include <array>
#include <atomic>
#include <memory>
#include <mutex>
#include <thread>
#include <vector>

#include "control.h"

namespace vitral {

// Connectors the adapter has: more than displays at once, so that one on its
// way out never holds up the next.
inline constexpr UINT kConnectors = kMaxDisplays * 2;

// A display mode: its size and pictures a second.
struct Mode {
    UINT32 width;
    UINT32 height;
    UINT32 refresh;

    bool operator==(const Mode& other) const {
        return width == other.width && height == other.height && refresh == other.refresh;
    }
};

// True if a display may have `mode` (control.h's limits).
bool Valid(const Mode& mode);
// The modes a display offers, its preferred one first (modes.cpp).
std::vector<Mode> ModesFor(const Mode& preferred);
// A mode as the system describes it to a monitor, or to a target (modes.cpp):
// the same signal, with VESA's reduced blanking. `mode` is one Valid() takes.
IDDCX_MONITOR_MODE MonitorMode(const Mode& mode, IDDCX_MONITOR_MODE_ORIGIN origin);
IDDCX_TARGET_MODE TargetMode(const Mode& mode);

// The EDID of a display (edid.cpp): 128 bytes naming it, with a serial number
// taken from its identifier, so that Windows tells displays apart.
using Edid = std::array<BYTE, 128>;
Edid MakeEdid(const GUID& id, const char* name, size_t name_length);

// The swapchain worker of one display (frames.cpp). The system composes the
// display's pictures into a swapchain and waits for each to be taken; Vitral
// records the display with Windows Graphics Capture instead, so the worker
// takes each picture and lets it go at once, on a thread of its own, as the
// assign callback must return quickly.
class Frames {
public:
    // Makes a Direct3D device on the graphics card `render`, gives it to
    // `swapchain` and starts the worker, which then owns the swapchain and
    // deletes it when it ends. Null if any step failed: the swapchain is
    // then still the system's.
    static std::unique_ptr<Frames> Start(IDDCX_SWAPCHAIN swapchain, const LUID& render,
                                         HANDLE next_surface);
    // Asks the worker to stop and waits for it: within one wait for a
    // picture (kWaitMs in frames.cpp), and with the swapchain deleted.
    ~Frames();
    // The same, for a swapchain the system has deleted already, which the
    // worker then leaves alone: when a monitor object is cleaned up, its
    // swapchain, a child object, has been cleaned up before it.
    static void Orphan(std::unique_ptr<Frames> frames);
    Frames(const Frames&) = delete;
    Frames& operator=(const Frames&) = delete;

private:
    Frames(IDDCX_SWAPCHAIN swapchain, HANDLE next_surface);
    void Run();

    IDDCX_SWAPCHAIN swapchain_;
    HANDLE next_surface_;
    // The Direct3D device given to the swapchain, held until the swapchain
    // is deleted.
    IUnknown* device_;
    std::atomic<bool> stop_{false};
    // Whether the worker deletes the swapchain as it ends (not if orphaned).
    std::atomic<bool> delete_{true};
    std::thread thread_;
};

// The pointer of a display (cursor.cpp). An event for the system to signal
// when the pointer moves or changes; null if none could be made.
HANDLE MakeCursorEvent();
// Has the system leave the pointer out of `monitor`'s pictures (a hardware
// cursor), signalling `cursor_event` instead; false if it keeps drawing it.
// Called each time the display gets a swapchain: a mode committed on its
// path brings the system's own drawing back.
bool SetUpCursor(IDDCX_MONITOR monitor, HANDLE cursor_event);

// One display: the context of its IDDCX_MONITOR (monitors.cpp).
struct Display {
    GUID id{};
    UINT connector = 0;
    Mode preferred{};
    std::vector<Mode> modes;
    Edid edid{};
    IDDCX_MONITOR monitor = nullptr;
    // Removed: on its way out, its connector still taken.
    bool departing = false;
    LUID adapter{};
    UINT target = 0;
    // The event the system signals when the pointer moves or changes
    // (SetUpCursor); closed with the Display.
    HANDLE cursor_event = nullptr;
    // Its swapchain worker while the system has given it one, under
    // `frames_lock`: the system's callbacks for this monitor (assign,
    // unassign, and the monitor object's clean-up, which deletes the
    // Display) and StopAll touch it.
    std::mutex frames_lock;
    std::unique_ptr<Frames> frames;
};

// The driver's adapter, once the system has made it (driver.cpp).
void AdapterReady(IDDCX_ADAPTER adapter);

// Adds, removes and finds displays (monitors.cpp).
NTSTATUS Add(const AddDisplay& wanted, AddedDisplay& added);
NTSTATUS Remove(const GUID& id);
void RemoveAll();
NTSTATUS SetRenderAdapter(const LUID& render);
// Stops every display's worker, each deleting its swapchain, as the device
// leaves its working state for good (driver.cpp): before the system deletes
// the adapter's monitors, and their swapchains with them.
void StopAll();
// Forgets every display, as the device goes: the system deletes them.
void Forget();

}  // namespace vitral

// The callbacks the system makes (driver.cpp, monitors.cpp).
EVT_WDF_DRIVER_DEVICE_ADD VitralDeviceAdd;
EVT_WDF_DEVICE_D0_ENTRY VitralDeviceD0Entry;
EVT_WDF_DEVICE_D0_EXIT VitralDeviceD0Exit;
EVT_IDD_CX_DEVICE_IO_CONTROL VitralDeviceIoControl;
EVT_IDD_CX_ADAPTER_INIT_FINISHED VitralAdapterInitFinished;
EVT_IDD_CX_ADAPTER_COMMIT_MODES VitralAdapterCommitModes;
EVT_IDD_CX_PARSE_MONITOR_DESCRIPTION VitralParseMonitorDescription;
EVT_IDD_CX_MONITOR_GET_DEFAULT_DESCRIPTION_MODES VitralMonitorGetDefaultDescriptionModes;
EVT_IDD_CX_MONITOR_QUERY_TARGET_MODES VitralMonitorQueryTargetModes;
EVT_IDD_CX_MONITOR_ASSIGN_SWAPCHAIN VitralMonitorAssignSwapChain;
EVT_IDD_CX_MONITOR_UNASSIGN_SWAPCHAIN VitralMonitorUnassignSwapChain;

// What a monitor object holds: its display, deleted with the object.
struct VitralMonitorContext {
    vitral::Display* display;
};
WDF_DECLARE_CONTEXT_TYPE(VitralMonitorContext);
