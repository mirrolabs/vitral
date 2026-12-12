// SPDX-License-Identifier: AGPL-3.0-only
//! Little-endian writer and checked reader of payload bytes.

use super::DecodeError;
use crate::{Rect, MAX_DIMENSION};

/// A payload being written.
pub(super) struct Out(Vec<u8>);

impl Out {
    pub(super) fn with_capacity(capacity: usize) -> Self {
        Out(Vec::with_capacity(capacity))
    }
    pub(super) fn into_bytes(self) -> Vec<u8> {
        self.0
    }
    pub(super) fn reserve(&mut self, additional: usize) {
        self.0.reserve(additional);
    }
    pub(super) fn bytes(&mut self, v: &[u8]) {
        self.0.extend_from_slice(v);
    }
    pub(super) fn u8(&mut self, v: u8) {
        self.0.push(v);
    }
    pub(super) fn bool(&mut self, v: bool) {
        self.0.push(u8::from(v));
    }
    pub(super) fn u16(&mut self, v: u16) {
        self.bytes(&v.to_le_bytes());
    }
    pub(super) fn i16(&mut self, v: i16) {
        self.bytes(&v.to_le_bytes());
    }
    pub(super) fn u32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    pub(super) fn i32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }
    pub(super) fn u64(&mut self, v: u64) {
        self.bytes(&v.to_le_bytes());
    }
    pub(super) fn rect(&mut self, r: &Rect) {
        self.u32(r.x);
        self.u32(r.y);
        self.u32(r.w);
        self.u32(r.h);
    }
    /// Writes `data` after its length as a `u32`. Data longer than `u32`
    /// allows gets the length `u32::MAX`, more than any frame may hold, so
    /// [`super::write_frame`] refuses the frame.
    pub(super) fn data_u32(&mut self, data: &[u8]) {
        self.u32(u32::try_from(data.len()).unwrap_or(u32::MAX));
        self.bytes(data);
    }
    /// Writes `text` after its length as a `u8`, cut at a character boundary
    /// to at most `max` bytes (`max` at most 255), so that the length and
    /// the bytes agree.
    pub(super) fn text_u8(&mut self, text: &str, max: usize) {
        let text = cut(text, max);
        self.u8(text.len() as u8);
        self.bytes(text);
    }
    /// Writes `text` after its length as a `u16`, cut at a character
    /// boundary to at most `max` bytes (`max` at most 65 535).
    pub(super) fn text_u16(&mut self, text: &str, max: usize) {
        let text = cut(text, max);
        self.u16(text.len() as u16);
        self.bytes(text);
    }
}

/// The bytes of `text` cut at a character boundary to at most `max` bytes.
fn cut(text: &str, max: usize) -> &[u8] {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text.as_bytes()[..end]
}

/// A payload being read. Every read checks that the bytes are there.
pub(super) struct In<'a>(&'a [u8]);

impl<'a> In<'a> {
    pub(super) fn new(payload: &'a [u8]) -> Self {
        In(payload)
    }
    /// The number of bytes not yet read.
    pub(super) fn remaining(&self) -> usize {
        self.0.len()
    }
    pub(super) fn take(&mut self, n: usize) -> Result<&'a [u8], DecodeError> {
        if self.0.len() < n {
            return Err(DecodeError::Truncated);
        }
        let (head, tail) = self.0.split_at(n);
        self.0 = tail;
        Ok(head)
    }
    pub(super) fn arr<const N: usize>(&mut self) -> Result<[u8; N], DecodeError> {
        let mut a = [0u8; N];
        a.copy_from_slice(self.take(N)?);
        Ok(a)
    }
    pub(super) fn u8(&mut self) -> Result<u8, DecodeError> {
        Ok(self.take(1)?[0])
    }
    pub(super) fn i8(&mut self) -> Result<i8, DecodeError> {
        Ok(i8::from_le_bytes(self.arr()?))
    }
    pub(super) fn u16(&mut self) -> Result<u16, DecodeError> {
        Ok(u16::from_le_bytes(self.arr()?))
    }
    pub(super) fn i16(&mut self) -> Result<i16, DecodeError> {
        Ok(i16::from_le_bytes(self.arr()?))
    }
    pub(super) fn u32(&mut self) -> Result<u32, DecodeError> {
        Ok(u32::from_le_bytes(self.arr()?))
    }
    pub(super) fn i32(&mut self) -> Result<i32, DecodeError> {
        Ok(i32::from_le_bytes(self.arr()?))
    }
    pub(super) fn u64(&mut self) -> Result<u64, DecodeError> {
        Ok(u64::from_le_bytes(self.arr()?))
    }
    pub(super) fn bool(&mut self) -> Result<bool, DecodeError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(DecodeError::Invalid("boolean must be 0 or 1")),
        }
    }
    /// Reads a rectangle that is not empty and fits in
    /// [`MAX_DIMENSION`] by [`MAX_DIMENSION`] pixels.
    pub(super) fn rect(&mut self) -> Result<Rect, DecodeError> {
        let r = Rect {
            x: self.u32()?,
            y: self.u32()?,
            w: self.u32()?,
            h: self.u32()?,
        };
        if r.is_empty() {
            return Err(DecodeError::Invalid("empty rectangle"));
        }
        if !r.fits_in(MAX_DIMENSION, MAX_DIMENSION) {
            return Err(DecodeError::Invalid("rectangle exceeds maximum dimension"));
        }
        Ok(r)
    }
    /// Reads a width or height of 1 to [`MAX_DIMENSION`] pixels; `what`
    /// names the field in the error.
    pub(super) fn dimension(&mut self, what: &'static str) -> Result<u32, DecodeError> {
        let v = self.u32()?;
        if v == 0 || v > MAX_DIMENSION {
            return Err(DecodeError::Invalid(what));
        }
        Ok(v)
    }
    /// Reads data whose length comes first as a `u32`.
    pub(super) fn data_u32(&mut self) -> Result<Vec<u8>, DecodeError> {
        let len = self.u32()? as usize;
        Ok(self.take(len)?.to_vec())
    }
    /// Reads `len` bytes of UTF-8 text that `valid` accepts; `what` names
    /// the field in the error.
    pub(super) fn text(
        &mut self,
        len: usize,
        what: &'static str,
        valid: impl Fn(&str) -> bool,
    ) -> Result<String, DecodeError> {
        std::str::from_utf8(self.take(len)?)
            .ok()
            .filter(|t| valid(t))
            .map(str::to_owned)
            .ok_or(DecodeError::Invalid(what))
    }
}
