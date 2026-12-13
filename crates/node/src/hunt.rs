//! Entries to a puzzle hunt. A puzzle has a number and one answer, and an
//! entry is a payment whose memo carries a fingerprint of the answer joined
//! to the sender's own address:
//!
//! ```text
//! hunt:<number>:<sha256("eonproof-hunt|<number>|<answer>|<address>") in hex>
//! ```
//!
//! The answer is written one way before it is fingerprinted (see `plain`),
//! so that an entry does not depend on how its answer was typed.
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

/// An answer as it is fingerprinted: its letters `a` to `z` in lower case and
/// its digits, and nothing else. Spaces, punctuation, capitals and letters of
/// other alphabets do not count, so "Proof of Work!" and "proofofwork" are one
/// answer. The explorer's page writes an answer the same way.
pub fn plain(answer: &str) -> String {
    answer.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_lowercase()).collect()
}

/// The fingerprint an address enters for `answer` to puzzle `number`. The
/// answer is fingerprinted as `plain` writes it, however it was typed.
pub fn fingerprint(number: u32, answer: &str, address: &Address) -> [u8; 32] {
    let text = format!("eonproof-hunt|{number}|{}|{address}", plain(answer));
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

        // However the answer is typed, it is one answer.
        for typed in ["Nonce", " n-o-n-c-e ", "NONCE!", "no\u{e9}nce", "no\tnce\n"] {
            assert_eq!(fingerprint(2, typed, &a), mine, "{typed:?}");
        }
        assert_eq!(plain("Proof of Work, 2nd!"), "proofofwork2nd");
        // Letters that only become a to z when lower-cased by the rules of another alphabet are left out, not turned.
        assert_eq!((plain("\u{212a}elvin"), plain("\u{130}stanbul")), ("elvin".to_string(), "stanbul".to_string()));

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
