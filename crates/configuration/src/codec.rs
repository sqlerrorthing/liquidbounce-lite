//! The binary format.
//!
//! A file is `b"LBCF"`, a version byte, then the root value. Values:
//!
//! | value | payload |
//! |---|---|
//! | `bool` | 1 byte |
//! | unsigned ints | LEB128 varint |
//! | signed ints | zigzag LEB128 varint |
//! | floats | little endian |
//! | `String` | UTF-8 bytes |
//! | group (struct) | records `[key: u16 LE][len: varint][payload]` |
//! | choice | key of the variant (u16 LE) |
//! | mode | key of the variant (u16 LE), then the group payload of the mode |
//! | `Toggleable<T>` | 1 byte enabled, then the payload of `T` |
//! | `Vec<T>` | items `[len: varint][payload]` |
//!
//! Keys are [`key_of`](crate::key_of) the field/variant name (or of its
//! `#[config(key = "...")]`), so the format carries no names, types or ranges and stays
//! readable across added, removed and reordered fields.

use crate::{ConfigErrors, ErrorKind, Errors, Field, Value};

pub const MAGIC: [u8; 4] = *b"LBCF";
pub const VERSION: u8 = 1;

pub fn write_varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value as u8) | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

pub fn read_varint(input: &mut &[u8]) -> Option<u64> {
    let mut value = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = input.split_first()?;
        *input = rest;
        value |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

pub fn write_zigzag(out: &mut Vec<u8>, value: i64) {
    write_varint(out, ((value << 1) ^ (value >> 63)) as u64);
}

pub fn read_zigzag(input: &mut &[u8]) -> Option<i64> {
    let raw = read_varint(input)?;
    Some(((raw >> 1) as i64) ^ -((raw & 1) as i64))
}

/// Splits off a leading u16 key.
pub fn split_key(bytes: &[u8]) -> Option<(u16, &[u8])> {
    let (key, rest) = bytes.split_first_chunk::<2>()?;
    Some((u16::from_le_bytes(*key), rest))
}

/// Writes `[len: varint][payload]`.
pub fn write_framed(out: &mut Vec<u8>, payload: impl FnOnce(&mut Vec<u8>)) {
    let start = out.len();
    payload(out);
    let len = out.len() - start;
    let mut prefix = Vec::with_capacity(2);
    write_varint(&mut prefix, len as u64);
    out.splice(start..start, prefix);
}

pub fn read_framed<'a>(input: &mut &'a [u8]) -> Option<&'a [u8]> {
    let len = usize::try_from(read_varint(input)?).ok()?;
    if input.len() < len {
        return None;
    }
    let (payload, rest) = input.split_at(len);
    *input = rest;
    Some(payload)
}

/// Writes `[key: u16 LE][len: varint][payload]`.
pub fn write_record(out: &mut Vec<u8>, key: u16, payload: impl FnOnce(&mut Vec<u8>)) {
    out.extend_from_slice(&key.to_le_bytes());
    write_framed(out, payload);
}

/// Iterates `[key][len][payload]` records; stops after the first error.
pub fn records(bytes: &[u8]) -> impl Iterator<Item = Result<(u16, &[u8]), ErrorKind>> {
    let mut input = bytes;
    let mut failed = false;
    std::iter::from_fn(move || {
        if input.is_empty() || failed {
            return None;
        }
        let record = split_key(input).and_then(|(key, mut rest)| {
            let payload = read_framed(&mut rest)?;
            input = rest;
            Some((key, payload))
        });
        failed = record.is_none();
        Some(record.ok_or(ErrorKind::UnexpectedEof))
    })
}

pub fn to_bytes<V: Value + ?Sized>(value: &V) -> Vec<u8> {
    let mut out = Vec::with_capacity(64);
    out.extend_from_slice(&MAGIC);
    out.push(VERSION);
    value.encode(&mut out);
    out
}

pub fn load_bytes<V: Value + ?Sized>(value: &mut V, bytes: &[u8]) -> Result<(), ConfigErrors> {
    let mut errors = Errors::new();
    match bytes.split_first_chunk::<4>() {
        Some((magic, [version, payload @ ..])) if *magic == MAGIC => {
            if *version == VERSION {
                value.decode(payload, &Field::ROOT, &mut errors);
            } else {
                errors.push(ErrorKind::UnsupportedVersion(*version));
            }
        }
        _ => errors.push(ErrorKind::BadHeader),
    }
    errors.into_result()
}
