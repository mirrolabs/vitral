// SPDX-License-Identifier: AGPL-3.0-only
// What programs ask Vitral's display driver, through its device interface
// (docs/windows.md, "The display driver"). vitral-win32's `display_driver`
// module mirrors these definitions; the two change together.
//
// A display is known by an identifier its caller chooses (a GUID): Vitral
// gives each device the same one every time, so that Windows keeps where the
// device's display goes. Adding a display that exists already gives it back
// as it is; displays stay until removed, or until the driver stops.

#pragma once

#include <windows.h>
#include <winioctl.h>

namespace vitral {

// The device interface programs open: {3a9d1c4e-6b2f-4e07-9d58-1f6c2a7b8e41}.
inline constexpr GUID kInterface = {
    0x3a9d1c4e, 0x6b2f, 0x4e07, {0x9d, 0x58, 0x1f, 0x6c, 0x2a, 0x7b, 0x8e, 0x41}};

// The version of what follows; a program checks it before anything else.
// 2: the displays have a hardware cursor (cursor.cpp); a program that finds
// a driver of version 1, which has the pointer drawn into the pictures,
// installs this one again.
inline constexpr ULONG kProtocol = 2;

inline constexpr ULONG Ioctl(ULONG number) {
    return CTL_CODE(FILE_DEVICE_UNKNOWN, 0x900 + number, METHOD_BUFFERED, FILE_ANY_ACCESS);
}

// Out: a ULONG, kProtocol.
inline constexpr ULONG kIoctlProtocol = Ioctl(0);
// In: AddDisplay. Out: AddedDisplay.
inline constexpr ULONG kIoctlAdd = Ioctl(1);
// In: GUID, the display's identifier.
inline constexpr ULONG kIoctlRemove = Ioctl(2);
// Removes every display.
inline constexpr ULONG kIoctlRemoveAll = Ioctl(3);
// In: LUID, the graphics card that draws the displays; best said before the
// first display is added, as changing it redraws every display.
inline constexpr ULONG kIoctlRenderAdapter = Ioctl(4);

// The sizes and rates a display may have.
inline constexpr UINT32 kMinWidth = 640;
inline constexpr UINT32 kMaxWidth = 7680;
inline constexpr UINT32 kMinHeight = 480;
inline constexpr UINT32 kMaxHeight = 4320;
inline constexpr UINT32 kMinRefresh = 24;
inline constexpr UINT32 kMaxRefresh = 240;
// How many displays there may be at once.
inline constexpr UINT32 kMaxDisplays = 8;
// The longest name a display shows in Windows' settings (EDID), in ASCII.
inline constexpr size_t kNameLength = 13;

#pragma pack(push, 4)

struct AddDisplay {
    GUID id;
    // The mode the display starts with, which Windows prefers: the device's
    // own screen, so that no mode is changed afterwards.
    UINT32 width;
    UINT32 height;
    // Pictures a second.
    UINT32 refresh;
    // The display's name, ended by a zero or filling the field.
    char name[16];
};

struct AddedDisplay {
    // Where Windows shows the display: its adapter and target, as
    // QueryDisplayConfig names them.
    LUID adapter;
    UINT32 target;
    // 1 if the display was there already.
    UINT32 existed;
};

#pragma pack(pop)

static_assert(sizeof(AddDisplay) == 44, "AddDisplay is part of the protocol");
static_assert(sizeof(AddedDisplay) == 16, "AddedDisplay is part of the protocol");

}  // namespace vitral
