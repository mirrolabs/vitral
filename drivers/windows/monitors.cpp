// SPDX-License-Identifier: AGPL-3.0-only
// The displays: added and removed as programs ask (driver.cpp), and
// described to the system as it asks for their modes and gives them
// swapchains.
//
// Two locks. `g_ops` lets one add or remove run at a time, and is held while
// the system is called. `g_data` guards the list the system's own callbacks
// read, and is never held while calling the system, which may call back.
// A display's object is the system's: its context, the Display, is deleted
// with it (CleanUp), after it has left the list.

#include "driver.h"

#include <algorithm>
#include <cstring>
#include <mutex>

namespace vitral {

namespace {

std::mutex g_ops;
std::mutex g_data;
std::vector<Display*> g_displays;
IDDCX_ADAPTER g_adapter = nullptr;
LUID g_render = {};
bool g_has_render = false;

// The modes of a display whose EDID is not one of ours.
const Mode kFallback = {1920, 1080, 60};

// Takes `display` out of the list.
void Unlist(Display* display) {
    std::lock_guard<std::mutex> data(g_data);
    g_displays.erase(std::remove(g_displays.begin(), g_displays.end(), display),
                     g_displays.end());
}

// The first connector no display holds; kConnectors if none. Under g_data.
UINT FreeConnector() {
    for (UINT connector = 0; connector < kConnectors; ++connector) {
        const bool taken = std::any_of(g_displays.begin(), g_displays.end(),
                                       [connector](const Display* d) {
                                           return d->connector == connector;
                                       });
        if (!taken) {
            return connector;
        }
    }
    return kConnectors;
}

void CleanUp(WDFOBJECT object) {
    VitralMonitorContext* context = WdfObjectGet_VitralMonitorContext(object);
    Display* display = context->display;
    if (display == nullptr) {
        return;
    }
    context->display = nullptr;
    // Unlisted first, so that StopAll no longer reaches it.
    Unlist(display);
    std::unique_ptr<Frames> frames;
    {
        std::lock_guard<std::mutex> lock(display->frames_lock);
        frames = std::move(display->frames);
    }
    // A worker still here had no unassign: the system has cleaned up its
    // swapchain, a child of this monitor, already; the worker stops without
    // deleting it again.
    if (frames != nullptr) {
        Frames::Orphan(std::move(frames));
    }
    if (display->cursor_event != nullptr) {
        CloseHandle(display->cursor_event);
    }
    delete display;
}

// Fills `out` with `modes`, as the system asks: their count when it gives no
// room, else all of them, or that the room is too small.
template <typename T, typename F>
NTSTATUS Fill(const std::vector<Mode>& modes, UINT room, T* out, UINT& count, F describe) {
    count = static_cast<UINT>(modes.size());
    if (room == 0) {
        return STATUS_SUCCESS;
    }
    if (room < count) {
        return STATUS_BUFFER_TOO_SMALL;
    }
    for (UINT index = 0; index < count; ++index) {
        out[index] = describe(modes[index]);
    }
    return STATUS_SUCCESS;
}

}  // namespace

void AdapterReady(IDDCX_ADAPTER adapter) {
    LUID render = {};
    bool has_render = false;
    {
        std::lock_guard<std::mutex> data(g_data);
        g_adapter = adapter;
        render = g_render;
        has_render = g_has_render;
    }
    if (has_render) {
        IDARG_IN_ADAPTERSETRENDERADAPTER set = {};
        set.PreferredRenderAdapter = render;
        IddCxAdapterSetRenderAdapter(adapter, &set);
    }
}

NTSTATUS SetRenderAdapter(const LUID& render) {
    std::lock_guard<std::mutex> ops(g_ops);
    IDDCX_ADAPTER adapter = nullptr;
    {
        std::lock_guard<std::mutex> data(g_data);
        g_render = render;
        g_has_render = true;
        adapter = g_adapter;
    }
    if (adapter != nullptr) {
        IDARG_IN_ADAPTERSETRENDERADAPTER set = {};
        set.PreferredRenderAdapter = render;
        IddCxAdapterSetRenderAdapter(adapter, &set);
    }
    return STATUS_SUCCESS;
}

NTSTATUS Add(const AddDisplay& wanted, AddedDisplay& added) {
    const Mode mode = {wanted.width, wanted.height, wanted.refresh};
    if (!Valid(mode)) {
        return STATUS_INVALID_PARAMETER;
    }
    std::lock_guard<std::mutex> ops(g_ops);
    IDDCX_ADAPTER adapter = nullptr;
    auto display = std::make_unique<Display>();
    {
        std::lock_guard<std::mutex> data(g_data);
        if (g_adapter == nullptr) {
            return STATUS_DEVICE_NOT_READY;
        }
        adapter = g_adapter;
        size_t live = 0;
        for (const Display* d : g_displays) {
            if (d->departing) {
                continue;
            }
            if (IsEqualGUID(d->id, wanted.id)) {
                added = {d->adapter, d->target, 1};
                return STATUS_SUCCESS;
            }
            ++live;
        }
        display->connector = FreeConnector();
        if (live >= kMaxDisplays || display->connector >= kConnectors) {
            return STATUS_INSUFFICIENT_RESOURCES;
        }
        display->id = wanted.id;
        display->preferred = mode;
        display->modes = ModesFor(mode);
        display->edid = MakeEdid(wanted.id, wanted.name, sizeof(wanted.name));
        display->cursor_event = MakeCursorEvent();
        // Listed before the system is told, which reads its EDID meanwhile.
        g_displays.push_back(display.get());
    }

    IDDCX_MONITOR_INFO info = {};
    info.Size = sizeof(info);
    info.MonitorType = DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INDIRECT_WIRED;
    info.ConnectorIndex = display->connector;
    info.MonitorDescription.Size = sizeof(info.MonitorDescription);
    info.MonitorDescription.Type = IDDCX_MONITOR_DESCRIPTION_TYPE_EDID;
    info.MonitorDescription.DataSize = static_cast<UINT>(display->edid.size());
    info.MonitorDescription.pData = display->edid.data();
    info.MonitorContainerId = wanted.id;

    WDF_OBJECT_ATTRIBUTES attributes;
    WDF_OBJECT_ATTRIBUTES_INIT_CONTEXT_TYPE(&attributes, VitralMonitorContext);
    attributes.EvtCleanupCallback = CleanUp;
    IDARG_IN_MONITORCREATE create = {};
    create.ObjectAttributes = &attributes;
    create.pMonitorInfo = &info;
    IDARG_OUT_MONITORCREATE created = {};
    NTSTATUS status = IddCxMonitorCreate(adapter, &create, &created);
    if (!NT_SUCCESS(status)) {
        Unlist(display.get());
        if (display->cursor_event != nullptr) {
            CloseHandle(display->cursor_event);
        }
        return status;
    }
    // From here the monitor object owns the display.
    Display* owned = display.release();
    owned->monitor = created.MonitorObject;
    WdfObjectGet_VitralMonitorContext(created.MonitorObject)->display = owned;

    IDARG_OUT_MONITORARRIVAL arrival = {};
    status = IddCxMonitorArrival(created.MonitorObject, &arrival);
    if (!NT_SUCCESS(status)) {
        WdfObjectDelete(created.MonitorObject);
        return status;
    }
    {
        std::lock_guard<std::mutex> data(g_data);
        owned->adapter = arrival.OsAdapterLuid;
        owned->target = arrival.OsTargetId;
    }
    added = {arrival.OsAdapterLuid, arrival.OsTargetId, 0};
    return STATUS_SUCCESS;
}

NTSTATUS Remove(const GUID& id) {
    std::lock_guard<std::mutex> ops(g_ops);
    IDDCX_MONITOR monitor = nullptr;
    {
        std::lock_guard<std::mutex> data(g_data);
        for (Display* d : g_displays) {
            if (!d->departing && IsEqualGUID(d->id, id)) {
                d->departing = true;
                monitor = d->monitor;
                break;
            }
        }
    }
    if (monitor == nullptr) {
        return STATUS_NOT_FOUND;
    }
    return IddCxMonitorDeparture(monitor);
}

void RemoveAll() {
    std::lock_guard<std::mutex> ops(g_ops);
    std::vector<IDDCX_MONITOR> monitors;
    {
        std::lock_guard<std::mutex> data(g_data);
        for (Display* d : g_displays) {
            if (!d->departing) {
                d->departing = true;
                monitors.push_back(d->monitor);
            }
        }
    }
    for (IDDCX_MONITOR monitor : monitors) {
        IddCxMonitorDeparture(monitor);
    }
}

void StopAll() {
    std::vector<std::unique_ptr<Frames>> stopping;
    {
        std::lock_guard<std::mutex> data(g_data);
        for (Display* d : g_displays) {
            std::lock_guard<std::mutex> lock(d->frames_lock);
            if (d->frames != nullptr) {
                stopping.push_back(std::move(d->frames));
            }
        }
    }
    // Each worker stops and deletes its swapchain, outside the locks.
    stopping.clear();
}

void Forget() {
    std::lock_guard<std::mutex> data(g_data);
    g_displays.clear();
    g_adapter = nullptr;
}

}  // namespace vitral

using namespace vitral;

_Use_decl_annotations_
NTSTATUS VitralParseMonitorDescription(const IDARG_IN_PARSEMONITORDESCRIPTION* in,
                                       IDARG_OUT_PARSEMONITORDESCRIPTION* out) {
    std::vector<Mode> modes;
    {
        std::lock_guard<std::mutex> data(g_data);
        const auto& description = in->MonitorDescription;
        for (const Display* d : g_displays) {
            if (description.DataSize == d->edid.size() && description.pData != nullptr &&
                std::memcmp(description.pData, d->edid.data(), d->edid.size()) == 0) {
                modes = d->modes;
                break;
            }
        }
    }
    if (modes.empty()) {
        modes = ModesFor(kFallback);
    }
    out->PreferredMonitorModeIdx = 0;
    return Fill(modes, in->MonitorModeBufferInputCount, in->pMonitorModes,
                out->MonitorModeBufferOutputCount, [](const Mode& mode) {
                    return MonitorMode(mode, IDDCX_MONITOR_MODE_ORIGIN_MONITORDESCRIPTOR);
                });
}

_Use_decl_annotations_
NTSTATUS VitralMonitorGetDefaultDescriptionModes(IDDCX_MONITOR monitor,
                                                 const IDARG_IN_GETDEFAULTDESCRIPTIONMODES* in,
                                                 IDARG_OUT_GETDEFAULTDESCRIPTIONMODES* out) {
    UNREFERENCED_PARAMETER(monitor);
    out->PreferredMonitorModeIdx = 0;
    return Fill(ModesFor(kFallback), in->DefaultMonitorModeBufferInputCount,
                in->pDefaultMonitorModes, out->DefaultMonitorModeBufferOutputCount,
                [](const Mode& mode) { return MonitorMode(mode, IDDCX_MONITOR_MODE_ORIGIN_DRIVER); });
}

_Use_decl_annotations_
NTSTATUS VitralMonitorQueryTargetModes(IDDCX_MONITOR monitor,
                                       const IDARG_IN_QUERYTARGETMODES* in,
                                       IDARG_OUT_QUERYTARGETMODES* out) {
    const Display* display = WdfObjectGet_VitralMonitorContext(monitor)->display;
    const std::vector<Mode> modes = display != nullptr ? display->modes : ModesFor(kFallback);
    return Fill(modes, in->TargetModeBufferInputCount, in->pTargetModes,
                out->TargetModeBufferOutputCount, TargetMode);
}

_Use_decl_annotations_
NTSTATUS VitralMonitorAssignSwapChain(IDDCX_MONITOR monitor, const IDARG_IN_SETSWAPCHAIN* in) {
    Display* display = WdfObjectGet_VitralMonitorContext(monitor)->display;
    // Any error but this one has the system stop the driver; with this one,
    // the swapchain stays the system's, which offers a new one.
    const NTSTATUS again = STATUS_GRAPHICS_INDIRECT_DISPLAY_ABANDON_SWAPCHAIN;
    if (display == nullptr) {
        return again;
    }
    {
        std::lock_guard<std::mutex> lock(display->frames_lock);
        // A worker left from an earlier swapchain stops first, deleting it.
        display->frames.reset();
        display->frames =
            Frames::Start(in->hSwapChain, in->RenderAdapterLuid, in->hNextSurfaceAvailable);
        if (display->frames == nullptr) {
            return again;
        }
    }
    // Where the system refuses, it draws the pointer into the pictures, as
    // before: the screen capture leaves it out either way.
    SetUpCursor(monitor, display->cursor_event);
    return STATUS_SUCCESS;
}

_Use_decl_annotations_
NTSTATUS VitralMonitorUnassignSwapChain(IDDCX_MONITOR monitor) {
    Display* display = WdfObjectGet_VitralMonitorContext(monitor)->display;
    // Stops the worker and waits for it, which deletes the swapchain.
    if (display != nullptr) {
        std::lock_guard<std::mutex> lock(display->frames_lock);
        display->frames.reset();
    }
    return STATUS_SUCCESS;
}
