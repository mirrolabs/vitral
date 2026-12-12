// SPDX-License-Identifier: AGPL-3.0-only
// The EDID a display gives Windows (VESA E-EDID 1.4, base block only): who
// made it ("VTR"), a serial number from its identifier, its name, and the
// rates it takes. Its modes are given apart (modes.cpp), as indirect
// displays may.

#include "driver.h"

#include <cstdio>
#include <cstring>

namespace vitral {

namespace {

constexpr BYTE kHeader[] = {0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x00};
// "VTR": three letters of five bits each, A being 1.
constexpr BYTE kMaker[] = {0x5a, 0x92};
// sRGB's primaries and white point.
constexpr BYTE kColors[] = {0xee, 0x91, 0xa3, 0x54, 0x4c, 0x99, 0x26, 0x0f, 0x50, 0x54};
// 1920 by 1080 at 60 pictures a second (CEA-861 timing), with no size given.
constexpr BYTE kTiming[] = {0x02, 0x3a, 0x80, 0x18, 0x71, 0x38, 0x2d, 0x40, 0x58,
                            0x2c, 0x45, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x1e};
constexpr size_t kSerialOffset = 12;
constexpr size_t kText = 13;

// A display descriptor of `tag` holding `text`, ended as EDID ends text: a
// line feed, then spaces.
void Text(BYTE* at, BYTE tag, const char* text, size_t length) {
    const BYTE head[] = {0x00, 0x00, 0x00, tag, 0x00};
    std::memcpy(at, head, sizeof(head));
    BYTE* field = at + sizeof(head);
    size_t used = 0;
    for (; used < length && used < kText && text[used] != '\0'; ++used) {
        const char c = text[used];
        field[used] = (c >= 0x20 && c < 0x7f) ? static_cast<BYTE>(c) : '?';
    }
    if (used < kText) {
        field[used++] = 0x0a;
    }
    for (; used < kText; ++used) {
        field[used] = ' ';
    }
}

}  // namespace

Edid MakeEdid(const GUID& id, const char* name, size_t name_length) {
    Edid edid = {};
    BYTE* e = edid.data();
    std::memcpy(e, kHeader, sizeof(kHeader));
    std::memcpy(e + 8, kMaker, sizeof(kMaker));
    e[10] = 0x01;  // product code 1
    const UINT32 serial = id.Data1;
    std::memcpy(e + kSerialOffset, &serial, sizeof(serial));
    e[16] = 1;     // made in week 1
    e[17] = 36;    // of 2026
    e[18] = 1;     // EDID 1.4
    e[19] = 4;
    e[20] = 0xa5;  // digital, 8 bits a colour, DisplayPort
    e[21] = 0;     // size not given: Windows chooses the scale
    e[22] = 0;
    e[23] = 120;   // gamma 2.2
    e[24] = 0x06;  // sRGB by default; the first timing is the native one
    std::memcpy(e + 25, kColors, sizeof(kColors));
    // No established timings (35 to 37); no standard ones.
    for (size_t at = 38; at < 54; ++at) {
        e[at] = 0x01;
    }
    std::memcpy(e + 54, kTiming, sizeof(kTiming));
    // Range limits: 24 to 240 pictures a second, 1 to 255 kHz lines, up to
    // 2550 MHz; no timing formula.
    const BYTE limits[] = {0x00, 0x00, 0x00, 0xfd, 0x00, 24, 240, 1, 255, 255, 0x01,
                           0x0a, 0x20, 0x20, 0x20, 0x20, 0x20, 0x20};
    std::memcpy(e + 72, limits, sizeof(limits));
    Text(e + 90, 0xfc, name, name_length);
    char serial_text[kText + 1];
    std::snprintf(serial_text, sizeof(serial_text), "%08lX", static_cast<unsigned long>(serial));
    Text(e + 108, 0xff, serial_text, kText);
    e[126] = 0;  // no extension block
    BYTE sum = 0;
    for (size_t at = 0; at < 127; ++at) {
        sum = static_cast<BYTE>(sum + e[at]);
    }
    e[127] = static_cast<BYTE>(0x100 - sum);
    return edid;
}

}  // namespace vitral
