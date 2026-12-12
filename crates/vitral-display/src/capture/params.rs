// SPDX-License-Identifier: AGPL-3.0-only
//! What this sender asks PipeWire for: picture formats, and the cursor as
//! metadata.

use pipewire::spa;
use spa::param::video::VideoFormat;
use spa::pod::{Object, Property, PropertyFlags, Value};

/// Asks PipeWire for the cursor as metadata, apart from the pictures. The
/// size is offered as a range: the two sides must agree on one, and GNOME
/// offers its own (room for a cursor of up to 384 by 384 pixels).
pub(super) fn meta_params() -> Vec<u8> {
    let cursor = |side: usize| {
        let size = std::mem::size_of::<spa::sys::spa_meta_cursor>()
            + std::mem::size_of::<spa::sys::spa_meta_bitmap>()
            + side * side * 4;
        size as i32
    };
    let obj = Object {
        type_: spa::utils::SpaTypes::ObjectParamMeta.as_raw(),
        id: spa::param::ParamType::Meta.as_raw(),
        properties: vec![
            Property {
                key: spa::sys::SPA_PARAM_META_type,
                flags: PropertyFlags::empty(),
                value: Value::Id(spa::utils::Id(spa::sys::SPA_META_Cursor)),
            },
            Property {
                key: spa::sys::SPA_PARAM_META_size,
                flags: PropertyFlags::empty(),
                value: Value::Choice(spa::pod::ChoiceValue::Int(spa::utils::Choice(
                    spa::utils::ChoiceFlags::empty(),
                    spa::utils::ChoiceEnum::Range {
                        default: cursor(64),
                        min: cursor(1),
                        max: cursor(512),
                    },
                ))),
            },
        ],
    };
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &Value::Object(obj),
    )
    .map(|(cursor, _)| cursor.into_inner())
    .unwrap_or_default()
}

/// Asks PipeWire for each buffer's header: when the picture was taken.
pub(super) fn header_params() -> Vec<u8> {
    let obj = Object {
        type_: spa::utils::SpaTypes::ObjectParamMeta.as_raw(),
        id: spa::param::ParamType::Meta.as_raw(),
        properties: vec![
            Property {
                key: spa::sys::SPA_PARAM_META_type,
                flags: PropertyFlags::empty(),
                value: Value::Id(spa::utils::Id(spa::sys::SPA_META_Header)),
            },
            Property {
                key: spa::sys::SPA_PARAM_META_size,
                flags: PropertyFlags::empty(),
                value: Value::Int(std::mem::size_of::<spa::sys::spa_meta_header>() as i32),
            },
        ],
    };
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &Value::Object(obj),
    )
    .map(|(cursor, _)| cursor.into_inner())
    .unwrap_or_default()
}

/// The formats this sender reads, at `size` and `refresh` pictures per second
/// if given (a virtual monitor takes the size and the refresh rate its
/// consumer asks for) or at any (a mirrored monitor).
pub(super) fn format_params(size: Option<(u32, u32)>, refresh: u32) -> Vec<u8> {
    let (w, h) = size.unwrap_or((1920, 1080));
    let any = size.is_none();
    let mut obj = spa::pod::object!(
        spa::utils::SpaTypes::ObjectParamFormat,
        spa::param::ParamType::EnumFormat,
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaType,
            Id,
            spa::param::format::MediaType::Video
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::MediaSubtype,
            Id,
            spa::param::format::MediaSubtype::Raw
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFormat,
            Choice,
            Enum,
            Id,
            VideoFormat::BGRx,
            VideoFormat::BGRx,
            VideoFormat::BGRA,
            VideoFormat::RGBx,
            VideoFormat::RGBA
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoSize,
            Choice,
            Range,
            Rectangle,
            spa::utils::Rectangle {
                width: w,
                height: h
            },
            spa::utils::Rectangle {
                width: if any { 1 } else { w },
                height: if any { 1 } else { h }
            },
            spa::utils::Rectangle {
                width: if any { 8192 } else { w },
                height: if any { 8192 } else { h }
            }
        ),
        spa::pod::property!(
            spa::param::format::FormatProperties::VideoFramerate,
            Choice,
            Range,
            Fraction,
            spa::utils::Fraction { num: 60, denom: 1 },
            spa::utils::Fraction { num: 0, denom: 1 },
            spa::utils::Fraction { num: 240, denom: 1 }
        ),
    );
    if !any {
        obj.properties.push(spa::pod::property!(
            spa::param::format::FormatProperties::VideoMaxFramerate,
            Fraction,
            spa::utils::Fraction {
                num: refresh,
                denom: 1
            }
        ));
    }
    spa::pod::serialize::PodSerializer::serialize(
        std::io::Cursor::new(Vec::new()),
        &spa::pod::Value::Object(obj),
    )
    .map(|(cursor, _)| cursor.into_inner())
    .unwrap_or_default()
}
