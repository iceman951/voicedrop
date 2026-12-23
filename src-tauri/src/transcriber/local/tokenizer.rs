//! Minimal SentencePiece *decoder*: reads the piece table out of a `.model`
//! protobuf, or takes it as a plain list, and turns token ids back into text.
//! Encoding is never needed here.

use std::path::Path;

use anyhow::{anyhow, Context, Result};

// `SentencePiece.Type` values from sentencepiece_model.proto.
const TYPE_NORMAL: u64 = 1;
const TYPE_UNKNOWN: u64 = 2;
const TYPE_CONTROL: u64 = 3;
const TYPE_BYTE: u64 = 6;

/// Pieces that are not text. A plain list does not mark them.
const CONTROL_PIECES: [&str; 5] = ["<unk>", "<s>", "</s>", "<pad>", "<blk>"];

enum Piece {
    Text(String),
    Byte(u8),
    /// Control and unknown pieces produce no text.
    Silent,
}

pub struct Tokenizer {
    pieces: Vec<Piece>,
}

impl Tokenizer {
    pub fn load(path: &Path) -> Result<Self> {
        let bytes =
            std::fs::read(path).with_context(|| format!("Failed to read {}", path.display()))?;
        Self::parse(&bytes).with_context(|| format!("Invalid tokenizer {}", path.display()))
    }

    fn parse(bytes: &[u8]) -> Result<Self> {
        let mut pieces = Vec::new();
        let mut model = Reader(bytes);
        while let Some((field, value)) = model.next_field()? {
            // ModelProto.pieces = 1
            if let (1, Value::Bytes(message)) = (field, value) {
                pieces.push(parse_piece(message)?);
            }
        }
        if pieces.is_empty() {
            return Err(anyhow!("no pieces found"));
        }
        Ok(Self { pieces })
    }

    /// For models that ship their pieces as a list, in id order, instead of a `.model` file.
    pub fn from_pieces<S: Into<String>>(pieces: impl IntoIterator<Item = S>) -> Self {
        let pieces = pieces
            .into_iter()
            .map(|piece| match piece.into() {
                text if CONTROL_PIECES.contains(&text.as_str()) => Piece::Silent,
                text => Piece::Text(text),
            })
            .collect();
        Self { pieces }
    }

    pub fn piece_count(&self) -> usize {
        self.pieces.len()
    }

    pub fn decode(&self, ids: &[usize]) -> String {
        let mut out = Vec::new();
        for &id in ids {
            match self.pieces.get(id) {
                Some(Piece::Text(text)) => out.extend_from_slice(text.as_bytes()),
                Some(Piece::Byte(byte)) => out.push(*byte),
                Some(Piece::Silent) | None => {}
            }
        }
        // U+2581 marks a word boundary.
        String::from_utf8_lossy(&out)
            .replace('\u{2581}', " ")
            .trim()
            .to_string()
    }
}

fn parse_piece(message: &[u8]) -> Result<Piece> {
    let mut text = "";
    let mut kind = TYPE_NORMAL;
    let mut reader = Reader(message);
    while let Some((field, value)) = reader.next_field()? {
        match (field, value) {
            (1, Value::Bytes(raw)) => text = std::str::from_utf8(raw)?,
            (3, Value::Varint(v)) => kind = v,
            _ => {}
        }
    }
    Ok(match kind {
        TYPE_UNKNOWN | TYPE_CONTROL => Piece::Silent,
        // Byte pieces are spelled `<0xE0>`.
        TYPE_BYTE => {
            let hex = text
                .strip_prefix("<0x")
                .and_then(|s| s.strip_suffix('>'))
                .ok_or_else(|| anyhow!("malformed byte piece {text:?}"))?;
            Piece::Byte(u8::from_str_radix(hex, 16)?)
        }
        _ => Piece::Text(text.to_string()),
    })
}

enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Fixed,
}

/// Just enough of the protobuf wire format to walk the fields of a message.
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn next_field(&mut self) -> Result<Option<(u64, Value<'a>)>> {
        if self.0.is_empty() {
            return Ok(None);
        }
        let key = self.varint()?;
        let value = match key & 7 {
            0 => Value::Varint(self.varint()?),
            1 => self.take(8).map(|_| Value::Fixed)?,
            2 => {
                let len = usize::try_from(self.varint()?)?;
                Value::Bytes(self.take(len)?)
            }
            5 => self.take(4).map(|_| Value::Fixed)?,
            other => return Err(anyhow!("unsupported protobuf wire type {other}")),
        };
        Ok(Some((key >> 3, value)))
    }

    fn varint(&mut self) -> Result<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let byte = self.take(1)?[0];
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(anyhow!("varint is too long"))
    }

    fn take(&mut self, len: usize) -> Result<&'a [u8]> {
        if len > self.0.len() {
            return Err(anyhow!("truncated protobuf"));
        }
        let (head, tail) = self.0.split_at(len);
        self.0 = tail;
        Ok(head)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(text: &str, kind: u8) -> Vec<u8> {
        let mut msg = vec![0x0a, text.len() as u8];
        msg.extend_from_slice(text.as_bytes());
        msg.extend_from_slice(&[0x15, 0, 0, 0, 0, 0x18, kind]);
        let mut field = vec![0x0a, msg.len() as u8];
        field.extend(msg);
        field
    }

    #[test]
    fn decodes_text_bytes_and_skips_control_pieces() {
        let model: Vec<u8> = [
            piece("<unk>", 2),
            piece("\u{2581}สวัสดี", 1),
            piece("\u{2581}Rust", 1),
            piece("<0xE0>", 6),
            piece("<0xB8>", 6),
            piece("<0x81>", 6),
            piece("<|th|>", 3),
        ]
        .concat();
        let tok = Tokenizer::parse(&model).expect("parse");
        assert_eq!(tok.decode(&[6, 1, 2, 0, 3, 4, 5, 999]), "สวัสดี Rustก");
    }

    #[test]
    fn decodes_plain_piece_lists() {
        let tok = Tokenizer::from_pieces(["<unk>", "\u{2581}the", "\u{2581}", "ไทย", "<blk>"]);
        assert_eq!(tok.piece_count(), 5);
        assert_eq!(tok.decode(&[0, 1, 2, 3, 4]), "the ไทย");
    }

    #[test]
    fn rejects_truncated_models() {
        let mut model = piece("abc", 1);
        model.pop();
        assert!(Tokenizer::parse(&model).is_err());
        assert!(Tokenizer::parse(&[]).is_err());
    }
}
