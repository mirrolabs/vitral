// SPDX-License-Identifier: AGPL-3.0-only
// The modes a display offers: the one it starts with, then the sizes of
// common devices, so that Vitral, or Windows' settings, can change it; and
// how each is described to the system, as a signal with reduced blanking.

#include "driver.h"

#include <algorithm>
#include <utility>

namespace vitral {

namespace {

// The sizes of common phones, tablets and screens, wide; each at 60 and 120
// pictures a second. Vitral gives a display the one of its device's shape.
constexpr std::pair<UINT32, UINT32> kSizes[] = {
    {1280, 720},  {1280, 800},  {1600, 720},  {1920, 1080}, {1920, 1200}, {1920, 1280},
    {2048, 1536}, {2160, 1080}, {2160, 1440}, {2224, 1668}, {2340, 1080}, {2360, 1640},
    {2400, 1080}, {2436, 1125}, {2532, 1170}, {2560, 1080}, {2560, 1440}, {2560, 1600},
    {2732, 2048}, {2778, 1284}, {3840, 2160}, {3840, 2400},
};
constexpr UINT32 kRates[] = {60, 120};

// VESA's reduced blanking, version 2 (CVT 1.2): 80 pixels of horizontal
// blanking, and vertical blanking of at least 460 microseconds. The displays
// have no wire, but the system reasons about modes as signals, and real
// blanking keeps their line and pixel rates those of a monitor of that size.
constexpr UINT64 kHorizontalBlank = 80;
constexpr UINT64 kVerticalBlankUs = 460;
constexpr UINT64 kUsPerSecond = 1000000;
static_assert(kMaxRefresh * kVerticalBlankUs < kUsPerSecond,
              "the vertical blanking must leave time for the picture at every rate");

// D3DKMDT_VSS_OTHER, "any video standard other than" the named ones
// (D3DKMDT_VIDEO_SIGNAL_STANDARD reference page). It is named in d3dkmdt.h,
// a header of the kernel-mode display drivers that this driver does not
// include; its value there is 255.
constexpr UINT32 kVideoStandardOther = 255;

// The signal of `mode`, as DISPLAYCONFIG_VIDEO_SIGNAL_INFO's reference page
// describes its fields, without the vSyncFreqDivider, which monitor and
// target modes set differently. In 64 bits: 7680 by 4320 at 240 pictures a
// second is a pixel rate of about 9 GHz.
DISPLAYCONFIG_VIDEO_SIGNAL_INFO Signal(const Mode& mode) {
    const UINT64 width = mode.width;
    const UINT64 height = mode.height;
    const UINT64 refresh = mode.refresh;
    const UINT64 h_total = width + kHorizontalBlank;
    // With v_blank lines of blanking a picture lasts (height + v_blank)
    // lines, so the blanking lasts v_blank / (refresh * (height + v_blank))
    // seconds. At least kVerticalBlankUs of it means
    // v_blank * (1e6 - kVerticalBlankUs * refresh) >= kVerticalBlankUs * refresh * height,
    // rounded up to whole lines.
    const UINT64 needed = kVerticalBlankUs * refresh * height;
    const UINT64 per_line = kUsPerSecond - kVerticalBlankUs * refresh;
    const UINT64 v_blank = (needed + per_line - 1) / per_line;
    const UINT64 v_total = height + v_blank;

    DISPLAYCONFIG_VIDEO_SIGNAL_INFO signal = {};
    signal.pixelRate = h_total * v_total * refresh;
    // pixelRate / h_total, which is exactly v_total * refresh lines a second;
    // written so, the numerator fits its 32 bits where pixelRate would not.
    signal.hSyncFreq.Numerator = static_cast<UINT32>(v_total * refresh);
    signal.hSyncFreq.Denominator = 1;
    signal.vSyncFreq.Numerator = mode.refresh;
    signal.vSyncFreq.Denominator = 1;
    signal.activeSize.cx = mode.width;
    signal.activeSize.cy = mode.height;
    signal.totalSize.cx = static_cast<UINT32>(h_total);
    signal.totalSize.cy = static_cast<UINT32>(v_total);
    signal.AdditionalSignalInfo.videoStandard = kVideoStandardOther;
    signal.scanLineOrdering = DISPLAYCONFIG_SCANLINE_ORDERING_PROGRESSIVE;
    return signal;
}

}  // namespace

IDDCX_MONITOR_MODE MonitorMode(const Mode& mode, IDDCX_MONITOR_MODE_ORIGIN origin) {
    IDDCX_MONITOR_MODE described = {};
    described.Size = sizeof(described);
    described.Origin = origin;
    described.MonitorVideoSignalInfo = Signal(mode);
    // IDDCX_MONITOR_MODE's reference page: it must be zero for monitor modes.
    described.MonitorVideoSignalInfo.AdditionalSignalInfo.vSyncFreqDivider = 0;
    return described;
}

IDDCX_TARGET_MODE TargetMode(const Mode& mode) {
    IDDCX_TARGET_MODE described = {};
    described.Size = sizeof(described);
    // The same signal as the monitor mode: the system offers only modes the
    // monitor and the target both describe.
    DISPLAYCONFIG_VIDEO_SIGNAL_INFO signal = Signal(mode);
    // IDDCX_TARGET_MODE's reference page: the system updates the desktop at
    // vSyncFreq / vSyncFreqDivider, and the divider cannot be zero; 1 updates
    // it at the display's own rate.
    signal.AdditionalSignalInfo.vSyncFreqDivider = 1;
    described.TargetVideoSignalInfo.targetVideoSignalInfo = signal;
    // The adapter states no bandwidth limit (AskForAdapter in driver.cpp), so
    // no mode needs any of it.
    described.RequiredBandwidth = 0;
    return described;
}

bool Valid(const Mode& mode) {
    return mode.width >= kMinWidth && mode.width <= kMaxWidth && mode.height >= kMinHeight &&
           mode.height <= kMaxHeight && mode.refresh >= kMinRefresh &&
           mode.refresh <= kMaxRefresh;
}

std::vector<Mode> ModesFor(const Mode& preferred) {
    std::vector<Mode> modes;
    auto offer = [&modes](const Mode& mode) {
        if (Valid(mode) && std::find(modes.begin(), modes.end(), mode) == modes.end()) {
            modes.push_back(mode);
        }
    };
    offer(preferred);
    offer({preferred.width, preferred.height, 60});
    for (const auto& size : kSizes) {
        for (UINT32 rate : kRates) {
            offer({size.first, size.second, rate});
        }
    }
    return modes;
}

}  // namespace vitral
