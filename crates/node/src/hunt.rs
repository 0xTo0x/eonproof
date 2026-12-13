//! Entries to a puzzle hunt. A puzzle has a number and one answer, and an
//! entry is a payment whose memo carries a fingerprint of the answer joined
//! to the sender's own address:
//!
//! ```text
//! hunt:<number>:<sha256("eonproof-hunt|<number>|<answer>|<address>") in hex>
//! ```
//!
//! While the puzzle is open an entry shows nothing of the answer, and one
//! copied into another address's payment is worth nothing, because the
//! address is part of what was fingerprinted. Once the answer is published
//! anyone can work the fingerprints out again and see which right entry was
//! in the earliest block. No rule of the chain knows about any of this: it
//! is a convention for memos, as a document's timestamp is.

use aws_lc_rs::digest;
use eonproof_core::codec::{from_hex, to_hex};
use eonproof_core::sig::Address;
use eonproof_core::tx::memo_text;

const PREFIX: &str = "hunt:";
/// Puzzles are numbered from 1 to this.
pub const MAX_PUZZLE: u32 = 999;

/// The fingerprint an address enters for `answer` to puzzle `number`.
pub fn fingerprint(number: u32, answer: &str, address: &Address) -> [u8; 32] {
    let text = format!("eonproof-hunt|{number}|{answer}|{address}");
    digest::digest(&digest::SHA256, text.as_bytes()).as_ref().try_into().expect("SHA-256 is 32 bytes")
}

/// The memo that enters `fingerprint` for puzzle `number`.
pub fn memo_for(number: u32, fingerprint: &[u8; 32]) -> String {
    format!("{PREFIX}{number}:{}", to_hex(fingerprint))
}

/// The puzzle and the fingerprint a memo enters, if it is an entry.
pub fn entry_in(memo: &[u8]) -> Option<(u32, [u8; 32])> {
    let (number, hex) = memo_text(memo)?.strip_prefix(PREFIX)?.split_once(':')?;
    // One way to write each number, so one memo for each entry.
    if number.is_empty() || number.len() > 3 || number.starts_with('0') || !number.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if hex.len() != 64 || hex.bytes().any(|c| c.is_ascii_uppercase()) {
        return None;
    }
    Some((number.parse().ok()?, from_hex(hex).ok()?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_binds_the_answer_to_the_address_and_only_one_spelling_passes() {
        let (a, b) = (Address([1; 32]), Address([2; 32]));
        let mine = fingerprint(2, "nonce", &a);
        assert_ne!(mine, fingerprint(2, "nonce", &b), "the same answer from another address");
        assert_ne!(mine, fingerprint(3, "nonce", &a));
        assert_ne!(mine, fingerprint(2, "nonces", &a));
        // What a browser or a shell gives for the same text.
        let text = format!("eonproof-hunt|2|nonce|{a}");
        assert_eq!(&mine[..], digest::digest(&digest::SHA256, text.as_bytes()).as_ref());

        let memo = memo_for(2, &mine);
        assert!(memo.len() <= eonproof_core::tx::MAX_MEMO_BYTES && memo_for(MAX_PUZZLE, &mine).len() <= eonproof_core::tx::MAX_MEMO_BYTES);
        assert_eq!(entry_in(memo.as_bytes()), Some((2, mine)));
        let hex = to_hex(&mine);
        for bad in [
            format!("hunt:02:{hex}"),
            format!("hunt:0:{hex}"),
            format!("hunt:1000:{hex}"),
            format!("hunt::{hex}"),
            format!("hunt:2:{}", hex.to_uppercase()),
            format!("hunt:2:{}", &hex[..62]),
            format!("stamp:{hex}"),
            format!("Hunt:2:{hex}"),
        ] {
            assert_eq!(entry_in(bad.as_bytes()), None, "{bad}");
        }
    }
}
