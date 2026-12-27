//! Base64, for the services that put a picture inside JSON.

/// Standard base64 with padding.
pub fn encode(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let byte = |at: usize| u32::from(chunk.get(at).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for digit in 0..4 {
            text.push(if digit <= chunk.len() {
                DIGITS[(bits >> (18 - 6 * digit)) as usize & 63].into()
            } else {
                '='
            });
        }
    }
    text
}

/// Standard base64 (with or without padding).
pub(crate) fn decode(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| -> Option<u32> {
        Some(match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        } as u32)
    };
    let digits: Vec<u8> = text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
        .collect();
    let mut bytes = Vec::with_capacity(digits.len() * 3 / 4);
    for chunk in digits.chunks(4) {
        let mut bits = 0u32;
        for (index, digit) in chunk.iter().enumerate() {
            bits |= value(*digit)? << (18 - 6 * index);
        }
        let whole = [(bits >> 16) as u8, (bits >> 8) as u8, bits as u8];
        // 2 digits hold 1 byte, 3 hold 2, 4 hold 3.
        bytes.extend_from_slice(&whole[..chunk.len().saturating_sub(1)]);
    }
    Some(bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_encoded_is_decoded_again() {
        assert_eq!(super::encode(b"hello"), "aGVsbG8=");
        assert_eq!(super::encode(&[0xFF, 0xD8, 0xFF, 0xE0]), "/9j/4A==");
        for length in 0..9 {
            let bytes: Vec<u8> = (0..length).map(|n| n * 30).collect();
            assert_eq!(super::decode(&super::encode(&bytes)).unwrap(), bytes);
        }
    }

    #[test]
    fn decodes_with_and_without_padding() {
        assert_eq!(super::decode("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(super::decode("aGVsbG8").unwrap(), b"hello");
        assert_eq!(super::decode("/9j/4A==").unwrap(), [0xFF, 0xD8, 0xFF, 0xE0]);
        assert!(super::decode("not base64!").is_none());
    }
}
