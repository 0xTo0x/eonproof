//! Entries to a puzzle hunt. A puzzle has a number and one answer. An entry
//! is made in two steps, each an ordinary payment with a memo.
//!
//! First it is sealed: the memo carries a fingerprint of the answer joined to
//! the sender's own address and to a key that only the sender knows,
//!
//! ```text
//! hunt:<number>:<sha256("eonproof-hunt|<number>|<answer>|<address>|<key>") in hex>
//! ```
//!
//! and once that payment is a few blocks deep it is opened, by a second
//! payment from the same address whose memo gives the key:
//!
//! ```text
//! hunt-key:<number>:<key, 32 hex digits>
//! ```
//!
//! A sealed entry shows nothing of the answer, however short the answer is,
//! because the key is 128 random bits and nobody else has it. One copied into
//! another address's payment is worth nothing, because the address is part of
//! what was fingerprinted. Opening an entry does give a short answer away:
//! with the key known, the answer can be found by trying words. By then the
//! seal is in the chain ahead of anything made from it, so the order of the
//! seals says who had the answer first, and a seal made after the first right
//! entry was opened proves nothing about how its answer was come by.
//!
//! An answer is written one way before it is fingerprinted (see
//! [`normalise`]). No rule of the chain knows about any of this: it is a
//! convention for memos, as a document's timestamp is.

use aws_lc_rs::digest;
use eonproof_core::codec::{from_hex, to_hex};
use eonproof_core::sig::Address;
use eonproof_core::tx::memo_text;

const PREFIX: &str = "hunt:";
const KEY_PREFIX: &str = "hunt-key:";
/// Puzzles are numbered from 1 to this.
pub const MAX_PUZZLE: u32 = 999;
/// The key that seals an entry: 128 random bits.
pub type Key = [u8; 16];

/// An answer as it is fingerprinted: its letters in lower case and its digits,
/// and nothing else, so that spacing, capitals and punctuation never decide
/// whether an entry is right.
pub fn normalise(answer: &str) -> String {
    answer.chars().flat_map(char::to_lowercase).filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

/// The fingerprint an address seals for `answer` to puzzle `number` under `key`.
pub fn fingerprint(number: u32, answer: &str, address: &Address, key: &Key) -> [u8; 32] {
    let text = format!("eonproof-hunt|{number}|{}|{address}|{}", normalise(answer), to_hex(key));
    digest::digest(&digest::SHA256, text.as_bytes()).as_ref().try_into().expect("SHA-256 is 32 bytes")
}

/// The memo that seals `fingerprint` for puzzle `number`.
pub fn memo_for(number: u32, fingerprint: &[u8; 32]) -> String {
    format!("{PREFIX}{number}:{}", to_hex(fingerprint))
}

/// The memo that opens an entry to puzzle `number` sealed under `key`.
pub fn key_memo(number: u32, key: &Key) -> String {
    format!("{KEY_PREFIX}{number}:{}", to_hex(key))
}

/// The puzzle and the fingerprint a memo seals, if it is a sealed entry.
pub fn entry_in(memo: &[u8]) -> Option<(u32, [u8; 32])> {
    let (number, hex) = memo_text(memo)?.strip_prefix(PREFIX)?.split_once(':')?;
    Some((puzzle_number(number)?, lower_hex(hex)?))
}

/// The puzzle and the key a memo gives, if it opens an entry.
pub fn key_in(memo: &[u8]) -> Option<(u32, Key)> {
    let (number, hex) = memo_text(memo)?.strip_prefix(KEY_PREFIX)?.split_once(':')?;
    Some((puzzle_number(number)?, lower_hex(hex)?))
}

/// One way to write each number, so one memo for each entry.
fn puzzle_number(text: &str) -> Option<u32> {
    if text.is_empty() || text.len() > 3 || text.starts_with('0') || !text.bytes().all(|c| c.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

fn lower_hex<const N: usize>(hex: &str) -> Option<[u8; N]> {
    if hex.len() != 2 * N || hex.bytes().any(|c| c.is_ascii_uppercase()) {
        return None;
    }
    from_hex(hex).ok()?.try_into().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_binds_the_answer_to_the_address_and_the_key_and_only_one_spelling_passes() {
        let (a, b) = (Address([1; 32]), Address([2; 32]));
        let (key, other) = ([7; 16], [8; 16]);
        let mine = fingerprint(2, "nonce", &a, &key);
        assert_ne!(mine, fingerprint(2, "nonce", &b, &key), "the same answer from another address");
        assert_ne!(mine, fingerprint(2, "nonce", &a, &other), "the same answer under another key");
        assert_ne!(mine, fingerprint(3, "nonce", &a, &key));
        assert_ne!(mine, fingerprint(2, "nonces", &a, &key));
        // However the answer is typed, it is fingerprinted one way.
        assert_eq!(normalise("  The Nonce, 4 200 000! "), "thenonce4200000");
        assert_eq!(fingerprint(2, " No-NCE! ", &a, &key), mine);
        assert_eq!(normalise("\u{e9}t\u{e9} \u{212a}"), "tk", "letters outside the plain alphabet are left out, and the kelvin sign is a k");
        // What a browser or a shell gives for the same text.
        let text = format!("eonproof-hunt|2|nonce|{a}|{}", "07".repeat(16));
        assert_eq!(&mine[..], digest::digest(&digest::SHA256, text.as_bytes()).as_ref());

        let memo = memo_for(2, &mine);
        assert!(memo.len() <= eonproof_core::tx::MAX_MEMO_BYTES && memo_for(MAX_PUZZLE, &mine).len() <= eonproof_core::tx::MAX_MEMO_BYTES);
        assert_eq!(entry_in(memo.as_bytes()), Some((2, mine)));
        let opening = key_memo(2, &key);
        assert_eq!(opening, format!("hunt-key:2:{}", "07".repeat(16)));
        assert_eq!(key_in(opening.as_bytes()), Some((2, key)));
        // The two kinds of memo are never taken for each other.
        assert_eq!((entry_in(opening.as_bytes()), key_in(memo.as_bytes())), (None, None));
        let hex = to_hex(&mine);
        for bad in
            [format!("hunt:02:{hex}"), format!("hunt:0:{hex}"), format!("hunt:1000:{hex}"), format!("hunt::{hex}"), format!("hunt:2:{}", hex.to_uppercase()), format!("hunt:2:{}", &hex[..62]), format!("stamp:{hex}"), format!("Hunt:2:{hex}")]
        {
            assert_eq!(entry_in(bad.as_bytes()), None, "{bad}");
        }
        for bad in ["hunt-key:2:0707", "hunt-key:02:07070707070707070707070707070707", "hunt-key:2:0707070707070707070707070707070A", "hunt-key:2:070707070707070707070707070707070707"] {
            assert_eq!(key_in(bad.as_bytes()), None, "{bad}");
        }
    }
}
