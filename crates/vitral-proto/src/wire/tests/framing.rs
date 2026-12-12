// SPDX-License-Identifier: AGPL-3.0-only
//! Tests of the framing edge cases of [`super::super`].

use std::io::{self, Read};

use super::super::*;

#[test]
fn a_stream_cut_inside_the_length_is_an_error() {
    let mut stream = Vec::new();
    write_frame(&mut stream, &[0x31, 1, 2]).unwrap();
    for cut in 1..4 {
        let err = read_frame(&mut &stream[..cut]).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof, "{cut} bytes");
    }
    assert!(
        read_frame(&mut &stream[..0]).unwrap().is_none(),
        "clean end"
    );
}

#[test]
fn a_stream_cut_inside_the_payload_is_an_error() {
    let mut stream = Vec::new();
    write_frame(&mut stream, &[0x31, 1, 2]).unwrap();
    let err = read_frame(&mut &stream[..5]).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
}

/// A reader that hands out one byte per call, interrupted before each.
struct Trickle<'a> {
    bytes: &'a [u8],
    interrupt: bool,
}

impl Read for Trickle<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.interrupt = !self.interrupt;
        if self.interrupt {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let Some((first, rest)) = self.bytes.split_first() else {
            return Ok(0);
        };
        match buf.first_mut() {
            Some(b) => *b = *first,
            None => return Ok(0),
        }
        self.bytes = rest;
        Ok(1)
    }
}

#[test]
fn a_frame_read_one_byte_at_a_time_survives_interruptions() {
    let mut stream = Vec::new();
    write_frame(&mut stream, &[0x31, 1, 2]).unwrap();
    let mut reader = Trickle {
        bytes: &stream,
        interrupt: false,
    };
    assert_eq!(read_frame(&mut reader).unwrap(), Some(vec![0x31, 1, 2]));
    assert_eq!(read_frame(&mut reader).unwrap(), None);
}

#[test]
fn an_empty_frame_is_refused_on_write_as_on_read() {
    let mut stream = Vec::new();
    let err = write_frame(&mut stream, &[]).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::InvalidInput);
    assert!(stream.is_empty(), "nothing written");
    let empty = 0u32.to_le_bytes();
    assert!(read_frame(&mut empty.as_slice()).is_err());
}
