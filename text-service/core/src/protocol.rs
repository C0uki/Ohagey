//! The messages of `engine/Sources/OhageyEngineProto/ohagey.proto`.

use crate::wire::{Malformed, Value, Writer, fields, text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request<'a> {
    Convert {
        reading: &'a str,
        n_best: u32,
        preceding: &'a str,
    },
    Commit {
        reading: &'a str,
        text: &'a str,
        learn: bool,
    },
    /// Adds a word to the user's dictionary (decision 0026).
    Register {
        reading: &'a str,
        word: &'a str,
        part_of_speech: &'a str,
    },
    Ping,
}

impl Request<'_> {
    /// The field of the `oneof` that holds this request.
    fn kind(&self) -> u32 {
        match self {
            Self::Convert { .. } => 2,
            Self::Commit { .. } => 3,
            Self::Register { .. } => 4,
            Self::Ping => 5,
        }
    }

    pub fn encode(&self, id: u32) -> Vec<u8> {
        let body = match *self {
            Self::Convert { reading, n_best, preceding } => {
                let body = Writer::default().string(1, reading).uint32(2, n_best);
                if preceding.is_empty() {
                    body
                } else {
                    body.message(3, Writer::default().string(1, preceding))
                }
            }
            Self::Commit { reading, text, learn } => {
                Writer::default().string(1, reading).string(2, text).bool(3, learn)
            }
            Self::Register { reading, word, part_of_speech } => {
                Writer::default().string(1, reading).string(2, word).string(3, part_of_speech)
            }
            Self::Ping => Writer::default(),
        };
        Writer::default().uint32(1, id).message(self.kind(), body).finish()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidate {
    pub text: String,
    /// The part of what was asked for that this converts: some candidates stop
    /// before its end.
    pub reading: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conversion {
    pub candidates: Vec<Candidate>,
    /// False when the model is not installed and only the dictionary answered.
    pub zenzai_used: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reply {
    Converted(Conversion),
    Committed,
    Registered,
    Pong {
        version: String,
        model_loaded: bool,
        /// `Backend` in the schema. 0 would be one that it does not name.
        backend: u64,
    },
    /// The engine answered and refused. The connection is still good
    /// (decision 0030).
    Refused {
        code: u64,
        message: String,
    },
}

/// Reads the reply to `request`. An error means that the connection can no
/// longer be trusted: the message is broken, or answers something else.
pub fn decode(reply: &[u8], id: u32, request: &Request) -> Result<Reply, Malformed> {
    let mut answers = 0;
    let mut refused = None;
    let mut body = None;
    for field in fields(reply) {
        match field? {
            (1, Value::Varint(value)) => answers = value,
            (2, Value::Bytes(status)) => refused = decode_status(status)?,
            // The reply to a request sits one field later than the request.
            (field, Value::Bytes(bytes)) if field == request.kind() + 1 => body = Some(bytes),
            _ => {}
        }
    }
    if answers != u64::from(id) {
        return Err(Malformed);
    }
    if let Some(refused) = refused {
        return Ok(refused);
    }
    let body = body.ok_or(Malformed)?;
    match request {
        Request::Convert { .. } => decode_conversion(body).map(Reply::Converted),
        Request::Commit { .. } => Ok(Reply::Committed),
        Request::Register { .. } => Ok(Reply::Registered),
        Request::Ping => decode_pong(body),
    }
}

fn decode_status(status: &[u8]) -> Result<Option<Reply>, Malformed> {
    let mut code = 0;
    let mut message = String::new();
    for field in fields(status) {
        match field? {
            (1, Value::Varint(value)) => code = value,
            (2, Value::Bytes(bytes)) => message = text(bytes),
            _ => {}
        }
    }
    Ok((code != 0).then_some(Reply::Refused { code, message }))
}

fn decode_conversion(body: &[u8]) -> Result<Conversion, Malformed> {
    let mut conversion = Conversion::default();
    for field in fields(body) {
        match field? {
            (1, Value::Bytes(candidate)) => conversion.candidates.push(decode_candidate(candidate)?),
            (2, Value::Varint(value)) => conversion.zenzai_used = value != 0,
            _ => {}
        }
    }
    Ok(conversion)
}

fn decode_candidate(body: &[u8]) -> Result<Candidate, Malformed> {
    let mut candidate = Candidate::default();
    for field in fields(body) {
        match field? {
            (1, Value::Bytes(bytes)) => candidate.text = text(bytes),
            (2, Value::Bytes(bytes)) => candidate.reading = text(bytes),
            _ => {}
        }
    }
    Ok(candidate)
}

fn decode_pong(body: &[u8]) -> Result<Reply, Malformed> {
    let mut version = String::new();
    let mut model_loaded = false;
    let mut backend = 0;
    for field in fields(body) {
        match field? {
            (1, Value::Bytes(bytes)) => version = text(bytes),
            (2, Value::Varint(value)) => model_loaded = value != 0,
            (3, Value::Varint(value)) => backend = value,
            _ => {}
        }
    }
    Ok(Reply::Pong { version, model_loaded, backend })
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONVERT: Request = Request::Convert { reading: "あ", n_best: 50, preceding: "" };

    fn converted(id: u32) -> Vec<u8> {
        let candidate = |word| Writer::default().string(1, word).string(2, "あ").uint32(3, 9);
        let body = Writer::default().message(1, candidate("亜")).message(1, candidate("阿")).bool(2, true);
        Writer::default().uint32(1, id).message(3, body).finish()
    }

    #[test]
    fn requests() {
        assert_eq!(CONVERT.encode(1), [8, 1, 0x12, 7, 0x0A, 3, 0xE3, 0x81, 0x82, 0x10, 50]);
        assert_eq!(Request::Ping.encode(300), [8, 0xAC, 2, 0x2A, 0]);
        let with_context = Request::Convert { reading: "a", n_best: 1, preceding: "b" };
        assert_eq!(with_context.encode(1), [8, 1, 0x12, 10, 0x0A, 1, b'a', 0x10, 1, 0x1A, 3, 0x0A, 1, b'b']);
        let commit = Request::Commit { reading: "a", text: "b", learn: true };
        assert_eq!(commit.encode(1), [8, 1, 0x1A, 8, 0x0A, 1, b'a', 0x12, 1, b'b', 0x18, 1]);
        let register = Request::Register { reading: "a", word: "b", part_of_speech: "c" };
        assert_eq!(register.encode(1), [8, 1, 0x22, 9, 0x0A, 1, b'a', 0x12, 1, b'b', 0x1A, 1, b'c']);
    }

    #[test]
    fn replies() {
        let candidates = ["亜", "阿"].map(|word| Candidate { text: word.into(), reading: "あ".into() });
        let conversion = Conversion { candidates: candidates.into(), zenzai_used: true };
        assert_eq!(decode(&converted(7), 7, &CONVERT), Ok(Reply::Converted(conversion)));

        let pong = Writer::default().string(1, "1.0").bool(2, true).uint32(3, 2);
        let reply = Writer::default().uint32(1, 7).message(6, pong).finish();
        assert_eq!(
            decode(&reply, 7, &Request::Ping),
            Ok(Reply::Pong { version: "1.0".into(), model_loaded: true, backend: 2 })
        );
    }

    #[test]
    fn a_reply_to_something_else_is_not_believed() {
        assert_eq!(decode(&converted(8), 7, &CONVERT), Err(Malformed), "another id");
        assert_eq!(decode(&converted(7), 7, &Request::Ping), Err(Malformed), "another kind");
        assert_eq!(decode(&[], 7, &CONVERT), Err(Malformed), "nothing");
    }

    #[test]
    fn a_refusal_is_not_a_broken_connection() {
        let status = Writer::default().uint32(1, 1).string(2, "empty reading");
        let reply = Writer::default().uint32(1, 7).message(2, status).finish();
        let refused = Reply::Refused { code: 1, message: "empty reading".into() };
        assert_eq!(decode(&reply, 7, &CONVERT), Ok(refused));
    }
}
