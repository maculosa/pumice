//! An incremental UTF-8 decoder for a pseudo-terminal's byte stream.
//!
//! A program's output arrives in arbitrary chunks: a character (an emoji, a
//! CJK ideograph) can be split across two reads. NSH's terminal ref takes
//! text, so the app decodes each chunk with what the last one left unfinished
//! rather than replacing half a character with U+FFFD.

/// Bytes of a chunk that did not end on a character boundary.
#[derive(Debug, Default)]
pub struct Utf8Decoder {
    pending: Vec<u8>,
}

impl Utf8Decoder {
    /// Decodes `bytes` after what was left unfinished, returning the text
    /// that is complete.
    pub fn push(&mut self, bytes: &[u8]) -> String {
        self.pending.extend_from_slice(bytes);
        let mut out = String::with_capacity(self.pending.len());
        loop {
            match std::str::from_utf8(&self.pending) {
                Ok(text) => {
                    out.push_str(text);
                    self.pending.clear();
                    break;
                }
                Err(error) => {
                    let valid = error.valid_up_to();
                    // Every byte before the error is UTF-8.
                    out.push_str(std::str::from_utf8(&self.pending[..valid]).expect("valid UTF-8"));
                    match error.error_len() {
                        // Bytes that can never be text: draw a replacement
                        // and go on after them.
                        Some(len) => {
                            out.push(char::REPLACEMENT_CHARACTER);
                            self.pending.drain(..valid + len);
                        }
                        // An unfinished character: keep it for the next chunk.
                        None => {
                            self.pending.drain(..valid);
                            break;
                        }
                    }
                }
            }
        }
        out
    }

    /// The bytes waiting for the rest of their character.
    pub fn pending(&self) -> &[u8] {
        &self.pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_character_split_across_chunks_is_decoded_once() {
        let mut decoder = Utf8Decoder::default();
        let bytes = "中文".as_bytes();
        assert_eq!(decoder.push(&bytes[..2]), "");
        assert_eq!(decoder.pending().len(), 2);
        assert_eq!(decoder.push(&bytes[2..]), "中文");
        assert!(decoder.pending().is_empty());
    }

    #[test]
    fn invalid_bytes_become_one_replacement_each() {
        let mut decoder = Utf8Decoder::default();
        assert_eq!(decoder.push(b"a\xffb"), "a\u{FFFD}b");
        assert!(decoder.pending().is_empty());
    }

    #[test]
    fn plain_ascii_passes_through() {
        let mut decoder = Utf8Decoder::default();
        assert_eq!(decoder.push(b"$ echo hi"), "$ echo hi");
    }
}
