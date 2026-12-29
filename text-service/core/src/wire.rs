//! Protobuf wire format, by hand, for `ohagey.proto` only (decision 0032).
//!
//! This is not generated. If `ohagey.proto` changes, change `protocol.rs`. The
//! engine side is generated, so a mismatch shows up as a failed round trip.

/// Fields at their default value are left out, as proto3 does.
#[derive(Default)]
pub struct Writer(Vec<u8>);

impl Writer {
    pub fn uint32(mut self, field: u32, value: u32) -> Self {
        if value != 0 {
            self.varint(u64::from(field) << 3);
            self.varint(value.into());
        }
        self
    }

    pub fn bool(self, field: u32, value: bool) -> Self {
        self.uint32(field, value.into())
    }

    pub fn string(self, field: u32, value: &str) -> Self {
        if value.is_empty() { self } else { self.bytes(field, value.as_bytes()) }
    }

    /// Written even when empty: that is how `PingRequest {}` is expressed.
    pub fn message(self, field: u32, body: Writer) -> Self {
        self.bytes(field, &body.0)
    }

    pub fn finish(self) -> Vec<u8> {
        self.0
    }

    fn bytes(mut self, field: u32, value: &[u8]) -> Self {
        self.varint(u64::from(field) << 3 | 2);
        self.varint(value.len() as u64);
        self.0.extend_from_slice(value);
        self
    }

    fn varint(&mut self, mut value: u64) {
        while value >= 0x80 {
            self.0.push(value as u8 | 0x80);
            value >>= 7;
        }
        self.0.push(value as u8);
    }
}

/// The message is cut short or is not protobuf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Malformed;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    /// fixed32 or fixed64. The schema has none, but a later one might.
    Fixed,
}

/// Goes through the fields of one message, unknown ones included. Whoever
/// reads ignores those: every update of Ohagey has a newer engine answering an
/// older DLL until the machine restarts.
pub struct Fields<'a>(&'a [u8]);

pub fn fields(message: &[u8]) -> Fields<'_> {
    Fields(message)
}

impl<'a> Fields<'a> {
    fn take(&mut self, count: u64) -> Result<&'a [u8], Malformed> {
        let count = usize::try_from(count).map_err(|_| Malformed)?;
        let (taken, rest) = self.0.split_at_checked(count).ok_or(Malformed)?;
        self.0 = rest;
        Ok(taken)
    }

    fn varint(&mut self) -> Result<u64, Malformed> {
        let mut value = 0;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            value |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(Malformed)
    }

    fn field(&mut self) -> Result<(u32, Value<'a>), Malformed> {
        let tag = self.varint()?;
        let number = u32::try_from(tag >> 3).map_err(|_| Malformed)?;
        let value = match tag & 7 {
            _ if number == 0 => return Err(Malformed),
            0 => Value::Varint(self.varint()?),
            1 => self.take(8).map(|_| Value::Fixed)?,
            2 => {
                let length = self.varint()?;
                Value::Bytes(self.take(length)?)
            }
            5 => self.take(4).map(|_| Value::Fixed)?,
            // Groups, which the schema never has, or nonsense.
            _ => return Err(Malformed),
        };
        Ok((number, value))
    }
}

impl<'a> Iterator for Fields<'a> {
    type Item = Result<(u32, Value<'a>), Malformed>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.0.is_empty() {
            return None;
        }
        let field = self.field();
        if field.is_err() {
            self.0 = &[];
        }
        Some(field)
    }
}

pub fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads field 1 (string) and field 2 (uint32) the way every reader in
    /// `protocol.rs` does.
    fn read(message: &[u8]) -> Result<(String, u64), Malformed> {
        let mut result = (String::new(), 0);
        for field in fields(message) {
            match field? {
                (1, Value::Bytes(bytes)) => result.0 = text(bytes),
                (2, Value::Varint(value)) => result.1 = value,
                _ => {}
            }
        }
        Ok(result)
    }

    /// A reply from a later engine: an unknown field between two known ones.
    fn with_unknown(field: u32, kind: u64, body: &[u8]) -> Vec<u8> {
        let mut writer = Writer::default().string(1, "変換");
        writer.varint(u64::from(field) << 3 | kind);
        writer.0.extend_from_slice(body);
        writer.uint32(2, 42).finish()
    }

    #[test]
    fn unknown_fields_are_skipped_and_later_ones_are_intact() {
        let known = Ok(("変換".to_owned(), 42));
        assert_eq!(read(&with_unknown(9, 0, &[0xAC, 0x02])), known, "varint");
        assert_eq!(read(&with_unknown(9, 2, &[5, 1, 2, 3, 4, 5])), known, "bytes");
        assert_eq!(read(&with_unknown(9, 5, &[0xAB; 4])), known, "fixed32");
        assert_eq!(read(&with_unknown(9, 1, &[0xCD; 8])), known, "fixed64");
        assert_eq!(read(&with_unknown(2000, 0, &[1])), known, "a two-byte tag");
    }

    #[test]
    fn broken_messages_are_refused() {
        let whole = with_unknown(9, 2, &[5, 1, 2, 3, 4, 5]);
        assert_eq!(read(&whole[..whole.len() - 1]), Err(Malformed), "cut short");
        assert_eq!(read(&[9 << 3 | 2, 0x80, 0x20, 1]), Err(Malformed), "a length past the end");
        assert_eq!(read(&[9 << 3 | 3]), Err(Malformed), "a group");
        assert_eq!(read(&[0xFF; 11]), Err(Malformed), "an endless varint");
        assert_eq!(read(&[0, 1]), Err(Malformed), "field 0");
    }

    #[test]
    fn empty_and_unexpected_are_not_errors() {
        assert_eq!(read(&[]), Ok((String::new(), 0)));
        // A known field of another type: a schema change, seen from here.
        let message = Writer::default().uint32(1, 7).uint32(2, 42).finish();
        assert_eq!(read(&message), Ok((String::new(), 42)));
    }

    #[test]
    fn defaults_are_left_out_but_messages_are_not() {
        let message = Writer::default().uint32(1, 0).bool(2, false).string(3, "");
        assert!(message.finish().is_empty());
        assert_eq!(Writer::default().message(5, Writer::default()).finish(), [5 << 3 | 2, 0]);
    }
}
