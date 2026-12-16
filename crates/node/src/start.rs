//! A network whose first block cannot be known before it starts.
//!
//! A network's identity is the hash of its first block, and that block is made
//! from the network's settings alone. Publish the settings ahead of the start,
//! as a fair launch must, and anyone can mine on top of the first block in
//! private before the start, stamp those blocks just after it, and release them
//! the moment the clock allows: a head start nobody else had.
//!
//! So such a network's settings are published without one thing: the text
//! fixed into its first block (`genesis_message`). The text is written at the
//! start time and names something nobody could have known earlier, such as the
//! newest block of another chain. Until it exists there is no first block to
//! build on, for anyone, its author included.
//!
//! The text has to reach every node, and each has to know it is the one text
//! and not somebody's own: two texts are two networks. The settings therefore
//! name an address, and the text counts only as a message signed with that
//! address's own key (see `crate::message`). Being signed, it can be fetched
//! from anywhere, passed from hand to hand or typed in, and checked all the
//! same. Whoever holds that key can name the first block and nothing else: it
//! holds no coins and has no part in any later block.

use crate::message::{SignedMessage, Standing};
use eonproof_core::params::MAX_GENESIS_MESSAGE;
use eonproof_core::sig::Address;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How a network that starts this way gets its first block's text.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Start {
    /// The address whose signature makes a text the network's. In the stored form (`ep...`).
    pub signer: String,
    /// Where the signed text is published, as `http://host[:port]/path`. Plain
    /// HTTP is enough: what is fetched is checked against `signer`, so it
    /// matters only that it arrives, not who carried it.
    #[serde(default)]
    pub urls: Vec<String>,
}

/// The name of the file, in a data folder, that holds the signed text once it has been checked.
pub const FILE: &str = "start.json";

/// Longest reply read from a place that publishes the text. A signed message
/// with the largest key and signature there is comes to under 20,000 bytes.
const MAX_REPLY: usize = 64 * 1024;

impl Start {
    pub fn signer(&self) -> Result<Address, String> {
        Address::parse_stored(&self.signer).map_err(|e| format!("start.signer is not an address: {e}"))
    }

    /// Refuses settings no text could ever be taken under, so that they are
    /// refused when first read and not found out at the start.
    pub fn check(&self) -> Result<(), String> {
        self.signer()?;
        for url in &self.urls {
            parse_url(url).map_err(|e| format!("start.urls: {url}: {e}"))?;
        }
        Ok(())
    }

    /// The text `signed` gives this network's first block, if it is signed as
    /// the network requires and is a text a first block can hold.
    pub fn text(&self, signed: &SignedMessage) -> Result<String, String> {
        let standing = signed.verify()?;
        if signed.signer()? != self.signer()? {
            return Err("this text is signed, but not by the address this network takes its first block's text from".into());
        }
        // An address can move to another key only on a chain, and this is from before there is one.
        if standing != Standing::FirstKey {
            return Err("this text is not signed with the key its address was made from".into());
        }
        let text = &signed.message;
        if text.len() > MAX_GENESIS_MESSAGE || text.chars().any(char::is_control) {
            return Err(format!("the text is signed, but a first block holds at most {MAX_GENESIS_MESSAGE} bytes of plain text on one line"));
        }
        Ok(text.clone())
    }
}

/// Where a data folder keeps the text.
pub fn path_in(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// The signed text kept in `dir`, if there is one. It is checked again by
/// whoever uses it: a file is not believed for being in the right place.
pub fn saved(dir: &Path) -> Option<SignedMessage> {
    SignedMessage::load(&path_in(dir)).ok()
}

/// Keeps a signed text in `dir`, whole or not at all.
pub fn save(dir: &Path, signed: &SignedMessage) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let part = dir.join(format!("{FILE}.part"));
    signed.save(&part)?;
    std::fs::rename(&part, path_in(dir)).map_err(|e| format!("cannot write {}: {e}", path_in(dir).display()))
}

/// Asks each place in turn for the signed text and gives the first that
/// passes `accept`. `Ok(None)` if none has it yet, which before the start is
/// the ordinary answer; the reasons are returned for whoever wants to show them.
pub fn fetch(urls: &[String], timeout: Duration, accept: impl Fn(&SignedMessage) -> Result<String, String>) -> (Option<SignedMessage>, Vec<String>) {
    let mut problems = Vec::new();
    for url in urls {
        match get(url, timeout).and_then(|body| SignedMessage::parse(&body)) {
            Ok(signed) => match accept(&signed) {
                Ok(_) => return (Some(signed), problems),
                Err(e) => problems.push(format!("{url}: {e}")),
            },
            Err(e) => problems.push(format!("{url}: {e}")),
        }
    }
    (None, problems)
}

/// How long to leave it before asking again, `now` being so long before or after the start (`genesis_time`).
/// Often around the start, when the answer is about to change; seldom long before, when it cannot.
pub fn ask_again_in(genesis_time: u64, now: u64) -> u64 {
    match genesis_time.saturating_sub(now) {
        0..=120 => 5,
        121..=900 => 30,
        _ => 300,
    }
}

/// `http://host[:port]/path` taken apart.
fn parse_url(url: &str) -> Result<(String, u16, String), String> {
    let rest = url.strip_prefix("http://").ok_or("only http:// addresses can be asked")?;
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let (host, port) = match authority.rsplit_once(':') {
        Some((host, port)) => (host, port.parse::<u16>().map_err(|_| "the port is not a number")?),
        None => (authority, 80),
    };
    let plain = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic());
    if !plain(host) || !plain(path) {
        return Err("the address is not one that can be asked".into());
    }
    Ok((host.to_string(), port, path.to_string()))
}

/// The body of a small page fetched over plain HTTP. `timeout` is for the
/// whole of it, from the first connection to the last byte (the system's
/// lookup of the name comes before and cannot be cut short from here): a place that
/// answers a little at a time is given up on like one that does not answer,
/// so that the places after it are asked.
fn get(url: &str, timeout: Duration) -> Result<String, String> {
    let (host, port, path) = parse_url(url)?;
    let addrs: Vec<_> = (host.as_str(), port).to_socket_addrs().map_err(|e| format!("cannot find it: {e}"))?.collect();
    get_from(&addrs, &host, port, &path, timeout)
}

/// `get`, once the name has been looked up: `addrs` are tried in turn.
fn get_from(addrs: &[std::net::SocketAddr], host: &str, port: u16, path: &str, timeout: Duration) -> Result<String, String> {
    let deadline = Instant::now() + timeout;
    let left = || deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()).ok_or("it took too long to answer");
    // A name may have several addresses, and the first need not be one that can be reached from here.
    let mut stream = None;
    let mut refused = "cannot find it".to_string();
    for (i, addr) in addrs.iter().enumerate() {
        // Each gets its share of the time that is left: one that stays silent must not use up the others' turn.
        let share = left()? / (addrs.len() - i) as u32;
        match TcpStream::connect_timeout(addr, share.max(Duration::from_millis(1))) {
            Ok(connected) => {
                stream = Some(connected);
                break;
            }
            Err(e) => refused = format!("no answer: {e}"),
        }
    }
    let mut stream = stream.ok_or(refused)?;
    stream.set_write_timeout(Some(left()?)).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(left()?)).map_err(|e| e.to_string())?;
    let named = if port == 80 { host.to_string() } else { format!("{host}:{port}") };
    let request = format!("GET {path} HTTP/1.1\r\nHost: {named}\r\nAccept: application/json\r\nConnection: close\r\n\r\n");
    stream.write_all(request.as_bytes()).map_err(|e| format!("no answer: {e}"))?;
    let mut reply = Vec::new();
    let mut piece = [0u8; 4096];
    loop {
        // Some systems refuse this once the other side has hung up, with what it sent still to be
        // read. The time set the turn before then stands, and the read says if nothing is left.
        let _ = stream.set_read_timeout(Some(left()?));
        match stream.read(&mut piece) {
            Ok(0) => break,
            Ok(n) => reply.extend_from_slice(&piece[..n]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => return Err("it took too long to answer".into()),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(format!("the answer broke off: {e}")),
        }
        if reply.len() > MAX_REPLY {
            return Err("the answer is too long to be the text".into());
        }
        // All of it is here once the length the place gave is: a place that then leaves the
        // connection open, or closes it roughly, has still answered.
        if whole_by_length(&reply) {
            break;
        }
    }
    let split = reply.windows(4).position(|w| w == b"\r\n\r\n").ok_or("the answer is not a web page")?;
    let head = String::from_utf8_lossy(&reply[..split]).to_ascii_lowercase();
    let status = head.lines().next().unwrap_or_default().split_whitespace().nth(1).unwrap_or_default().to_string();
    if status != "200" {
        // Before the start there is nothing there yet, and the place says so.
        return Err(if status == "404" || status == "403" { "not published yet".into() } else { format!("it answered {status}") });
    }
    let body = &reply[split + 4..];
    // No more of it than the place said there was.
    let body = match length_given(&head) {
        Some(length) if length <= body.len() => &body[..length],
        _ => body,
    };
    let body = if head.lines().any(|l| l.starts_with("transfer-encoding:") && l.contains("chunked")) { unchunk(body)? } else { body.to_vec() };
    String::from_utf8(body).map_err(|_| "the answer is not text".into())
}

/// True once `reply` holds a head that gives the body's length and a body of at least that length.
fn whole_by_length(reply: &[u8]) -> bool {
    let Some(split) = reply.windows(4).position(|w| w == b"\r\n\r\n") else { return false };
    let head = String::from_utf8_lossy(&reply[..split]).to_ascii_lowercase();
    length_given(&head).is_some_and(|length| reply.len() - (split + 4) >= length)
}

/// The length of the body as the head (in lower case) gives it. A body sent
/// in pieces has no such length, whatever the head says (RFC 9112, 6.3).
fn length_given(head: &str) -> Option<usize> {
    if head.lines().any(|l| l.starts_with("transfer-encoding:")) {
        return None;
    }
    head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok())
}

/// A body sent in pieces, each after its length in hexadecimal, put back together.
fn unchunk(mut body: &[u8]) -> Result<Vec<u8>, String> {
    let broken = "the answer is not put together as it says";
    let mut whole = Vec::new();
    loop {
        let end = body.windows(2).position(|w| w == b"\r\n").ok_or(broken)?;
        let size = std::str::from_utf8(&body[..end]).ok().and_then(|s| usize::from_str_radix(s.split(';').next().unwrap_or_default().trim(), 16).ok()).ok_or(broken)?;
        body = &body[end + 2..];
        if size == 0 {
            return Ok(whole);
        }
        if body.len() < size + 2 {
            return Err(broken.into());
        }
        whole.extend_from_slice(&body[..size]);
        body = &body[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eonproof_core::sig::{Scheme, SecretKey};
    use std::net::TcpListener;

    fn key() -> (SecretKey, Address) {
        let key = SecretKey::generate(Scheme::HybridEd25519MlDsa65).unwrap();
        let address = key.public_key().unwrap().address();
        (key, address)
    }

    /// Answers each connection in turn with the next of `replies`, raw, and says where it listens.
    fn serve(replies: Vec<String>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for reply in replies {
                let Ok((mut stream, _)) = listener.accept() else { return };
                let mut seen = Vec::new();
                let mut byte = [0u8; 1];
                while !seen.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                    seen.push(byte[0]);
                }
                let _ = stream.write_all(reply.as_bytes());
            }
        });
        format!("http://{at}/start.json")
    }

    fn page(body: &str) -> String {
        format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}", body.len())
    }

    #[test]
    fn only_the_named_address_can_give_the_text_and_only_a_text_a_first_block_can_hold() {
        let (key, address) = key();
        let start = Start { signer: address.stored(), urls: Vec::new() };
        let sign = |key: &SecretKey, address: Address, text: &str| SignedMessage::sign(key, address, "ep", text).unwrap();

        let good = sign(&key, address, "Bitcoin block 930000 00000000000000000001 / The Times 03/Jan/2027");
        assert_eq!(start.text(&good).unwrap(), good.message);
        // Written with another network's prefix it is the same address, and still good.
        let mut shown = sign(&key, address, "x");
        shown.address_prefix = "tep".into();
        shown.address = address.with_prefix("tep");
        assert_eq!(start.text(&shown).unwrap(), "x");

        // Changed after signing.
        let mut changed = good.clone();
        changed.message.push('!');
        assert!(start.text(&changed).unwrap_err().contains("does not match"));
        // Signed soundly, by somebody else for their own address.
        let (other, other_address) = self::key();
        assert!(start.text(&sign(&other, other_address, "mine")).unwrap_err().contains("not by the address"));
        // Signed by somebody else in the named address's name: sound as a signature, but not with that address's key.
        assert!(start.text(&sign(&other, address, "mine")).unwrap_err().contains("not signed with the key"));
        // More than a first block holds, or more than one line.
        assert!(start.text(&sign(&key, address, &"x".repeat(MAX_GENESIS_MESSAGE + 1))).unwrap_err().contains("at most"));
        assert!(start.text(&sign(&key, address, "one\ntwo")).unwrap_err().contains("at most"));
        assert_eq!(start.text(&sign(&key, address, &"x".repeat(MAX_GENESIS_MESSAGE))).unwrap().len(), MAX_GENESIS_MESSAGE);
    }

    #[test]
    fn the_text_is_fetched_from_whichever_place_has_it_and_checked_whoever_sent_it() {
        let (key, address) = key();
        let start = Start { signer: address.stored(), urls: Vec::new() };
        let good = SignedMessage::sign(&key, address, "ep", "the one text").unwrap();
        let good_json = serde_json::to_string(&good).unwrap();
        let (other, other_address) = self::key();
        let forged = serde_json::to_string(&SignedMessage::sign(&other, other_address, "ep", "another text").unwrap()).unwrap();
        let wait = Duration::from_secs(5);
        let accept = |signed: &SignedMessage| start.text(signed);

        // Not there yet; nothing listening; not a page; a text of somebody's own. None is taken, and each says why.
        let not_yet = serve(vec!["HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into()]);
        let nonsense = serve(vec![page("<html>soon</html>")]);
        let liar = serve(vec![page(&forged)]);
        let (got, problems) = fetch(&[not_yet, "http://127.0.0.1:1/x".into(), nonsense, liar, "https://example.com/x".into()], wait, accept);
        assert!(got.is_none());
        assert_eq!(problems.len(), 5, "{problems:?}");
        assert!(problems[0].contains("not published yet"), "{problems:?}");
        assert!(problems[2].contains("not a signed message"), "{problems:?}");
        assert!(problems[3].contains("not by the address"), "{problems:?}");
        assert!(problems[4].contains("only http://"), "{problems:?}");

        // The place after a liar has it, sent in pieces as some servers do.
        let liar = serve(vec![page(&forged)]);
        let (first, rest) = good_json.split_at(good_json.len() / 2);
        let chunked = format!("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{first}\r\n{:x}\r\n{rest}\r\n0\r\n\r\n", first.len(), rest.len());
        let (got, problems) = fetch(&[liar, serve(vec![chunked])], wait, accept);
        assert_eq!(got.unwrap().message, "the one text");
        assert_eq!(problems.len(), 1);

        // An answer too long to be the text is not read to its end.
        let (got, problems) = fetch(&[serve(vec![page(&"x".repeat(MAX_REPLY + 10))])], wait, accept);
        assert!(got.is_none() && problems[0].contains("too long"), "{problems:?}");
    }

    /// A place that answers a little at a time is given up on when the time for the whole answer is
    /// up, however lively each read looks, and the place after it is asked.
    #[test]
    fn a_place_that_dribbles_its_answer_does_not_keep_the_next_from_being_asked() {
        let (key, address) = key();
        let start = Start { signer: address.stored(), urls: Vec::new() };
        let good = serde_json::to_string(&SignedMessage::sign(&key, address, "ep", "the one text").unwrap()).unwrap();
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let slow = format!("http://{}/start.json", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let Ok((mut stream, _)) = listener.accept() else { return };
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n");
            // A byte every 100 ms: each read succeeds long before any timeout on a single read.
            while stream.write_all(b" ").is_ok() {
                std::thread::sleep(Duration::from_millis(100));
            }
        });
        let began = Instant::now();
        let (got, problems) = fetch(&[slow, serve(vec![page(&good)])], Duration::from_secs(1), |signed| start.text(signed));
        assert_eq!(got.unwrap().message, "the one text");
        assert!(problems[0].contains("too long to answer"), "{problems:?}");
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    /// The place is told which site is meant, port and all, and settings that name a place that cannot be asked are refused.
    #[test]
    fn the_request_names_the_place_with_its_port_and_bad_settings_are_refused() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let seen = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut byte = [0u8; 1];
            while !seen.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                seen.push(byte[0]);
            }
            let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\n\r\n");
            String::from_utf8(seen).unwrap()
        });
        assert!(get(&format!("http://{at}/start.json"), Duration::from_secs(5)).unwrap_err().contains("not published yet"));
        assert!(seen.join().unwrap().contains(&format!("\r\nHost: {at}\r\n")));

        let (_, address) = key();
        let good = Start { signer: address.stored(), urls: vec!["http://example.com/start.json".into(), "http://example.com:8080".into()] };
        good.check().unwrap();
        assert!(Start { signer: "ep00".into(), ..good.clone() }.check().is_err());
        assert!(Start { urls: vec!["https://example.com/start.json".into()], ..good.clone() }.check().unwrap_err().contains("only http://"));
        assert!(Start { urls: vec!["http://example.com:port/".into()], ..good.clone() }.check().is_err());
    }

    /// A name's first address that never answers leaves time for the next.
    #[test]
    fn an_address_that_stays_silent_does_not_use_up_the_next_ones_turn() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut seen = Vec::new();
            let mut byte = [0u8; 1];
            while !seen.ends_with(b"\r\n\r\n") && stream.read(&mut byte).is_ok_and(|n| n == 1) {
                seen.push(byte[0]);
            }
            let _ = stream.write_all(page("here").as_bytes());
        });
        // An address nothing answers from: packets to it are dropped, not refused.
        let silent: std::net::SocketAddr = "10.255.255.1:80".parse().unwrap();
        let began = Instant::now();
        assert_eq!(get_from(&[silent, at], "example", at.port(), "/", Duration::from_secs(4)).unwrap(), "here");
        assert!(began.elapsed() < Duration::from_secs(4));
    }

    /// A place that has sent all it said it would has answered, though it leaves the connection open.
    #[test]
    fn a_page_is_whole_once_its_length_is_in_though_the_connection_stays_open() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.write_all(page("here").as_bytes());
            std::thread::sleep(Duration::from_secs(30));
        });
        let began = Instant::now();
        assert_eq!(get(&format!("http://{at}/"), Duration::from_secs(5)).unwrap(), "here");
        assert!(began.elapsed() < Duration::from_secs(4));
        assert!(!whole_by_length(b"HTTP/1.1 200 OK\r\nContent-Length: 4\r\n\r\nher"));
        assert!(!whole_by_length(b"HTTP/1.1 200 OK\r\n\r\nhere"));
        // A page sent in pieces is read as pieces, though it gives a length as well.
        let both = "HTTP/1.1 200 OK\r\nContent-Length: 4\r\nTransfer-Encoding: chunked\r\n\r\n2\r\nhe\r\n2\r\nre\r\n0\r\n\r\n";
        assert!(!whole_by_length(both.as_bytes()));
        assert_eq!(get(&serve(vec![both.into()]), Duration::from_secs(5)).unwrap(), "here");
        // A place that sends the whole page and hangs up without having read what was asked.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = listener.local_addr().unwrap();
        let big = "x".repeat(11_000);
        let sent = page(&big);
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.write_all(sent.as_bytes());
        });
        match get(&format!("http://{at}/"), Duration::from_secs(5)) {
            Ok(body) => assert_eq!(body, big),
            // The reset may still win the race on some systems; what must not happen is the refused call being the reason.
            Err(e) => assert!(!e.contains("Invalid argument"), "{e}"),
        }
    }

    #[test]
    fn a_text_kept_in_a_folder_is_read_back() {
        let dir = std::env::temp_dir().join(format!("eonproof-start-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(saved(&dir).is_none());
        let (key, address) = key();
        let signed = SignedMessage::sign(&key, address, "ep", "kept").unwrap();
        save(&dir, &signed).unwrap();
        assert_eq!(saved(&dir).unwrap().message, "kept");
        assert!(!dir.join(format!("{FILE}.part")).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
