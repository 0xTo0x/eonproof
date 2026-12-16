//! The networks this program knows by name, so that nobody has to find and
//! pass a chain file to join one, and so that a wallet can say which network
//! a node is on without taking the node's word for it.

use crate::message::SignedMessage;
use crate::spec::ChainSpec;
use std::sync::RwLock;

pub struct Known {
    /// What `--network` takes.
    pub name: &'static str,
    /// What people are shown.
    pub title: &'static str,
    /// True for networks whose coins are worth nothing.
    pub test: bool,
    /// The public block explorer for this network, without a trailing slash.
    pub explorer_url: &'static str,
    spec_json: &'static str,
}

pub const KNOWN: &[Known] = &[
    Known {
        name: "testnet",
        title: "Testnet",
        test: true,
        explorer_url: "https://explorer.testnet.eonproof.com",
        spec_json: include_str!("../networks/testnet.json"),
    },
    Known {
        name: "mainnet",
        title: "Eonproof",
        test: false,
        explorer_url: "https://explorer.eonproof.com",
        spec_json: include_str!("../networks/mainnet.json"),
    },
];

/// The texts this process has learned for networks that take their first
/// block's text when they start (see `crate::start`), by network name. Each
/// was checked against the network's own settings before it was put here.
static TEXTS: RwLock<Vec<(&'static str, SignedMessage)>> = RwLock::new(Vec::new());

impl Known {
    /// A network made up for a test, known to nothing but whoever holds it.
    #[doc(hidden)]
    pub fn for_test(name: &'static str, title: &'static str, spec: &ChainSpec) -> Known {
        Known { name, title, test: true, explorer_url: "", spec_json: Box::leak(serde_json::to_string(spec).expect("a chain spec is JSON").into_boxed_str()) }
    }

    /// Where this network's first block's text is published and who signs it, while it awaits it.
    pub fn start_rules(&self) -> Option<crate::start::Start> {
        if self.awaits_start() { self.built_in().start } else { None }
    }

    /// The network's settings exactly as this build carries them.
    fn built_in(&self) -> ChainSpec {
        serde_json::from_str(self.spec_json).expect("built-in chain spec is valid")
    }

    /// The network's settings, with the text of its first block in them if
    /// this build carries it or this process has learned it.
    pub fn spec(&self) -> ChainSpec {
        let spec = self.built_in();
        match self.text() {
            Some(signed) if spec.awaits_start() => spec.started(&signed).expect("checked when it was learned"),
            _ => spec,
        }
    }

    /// True while this network has no first block as far as this process knows.
    pub fn awaits_start(&self) -> bool {
        self.spec().awaits_start()
    }

    /// When this network starts or started, in seconds since 1970.
    pub fn start_time(&self) -> u64 {
        self.built_in().genesis_time
    }

    /// The signed text of this network's first block, if this process has learned it.
    pub fn text(&self) -> Option<SignedMessage> {
        TEXTS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(name, _)| *name == self.name).map(|(_, signed)| signed.clone())
    }

    /// Takes `signed` as the text of this network's first block, if it is
    /// that as the network's settings require. A network has one text: the
    /// same again is taken, another is refused.
    pub fn learn(&self, signed: &SignedMessage) -> Result<(), String> {
        let built_in = self.built_in();
        let started = built_in.started(signed)?;
        if !built_in.awaits_start() {
            return Ok(());
        }
        let mut texts = TEXTS.write().unwrap_or_else(|e| e.into_inner());
        match texts.iter().find(|(name, _)| *name == self.name) {
            Some((_, known)) if known.message != started.genesis_message => Err("this network has started, with another text than this one".into()),
            Some(_) => Ok(()),
            None => {
                texts.push((self.name, signed.clone()));
                Ok(())
            }
        }
    }

    /// The genesis hash, which with the chain id identifies the network.
    /// `None` while the network awaits the text of its first block.
    pub fn genesis(&self) -> Option<String> {
        let params = self.spec().to_params().ok()?;
        Some(eonproof_core::chain::genesis_block(&params).0.hash().to_hex())
    }

    /// What to tell someone who asks for this network before it has started.
    pub fn not_started(&self) -> String {
        format!("{} has not started: the text of its first block is published at its start time, and until then there is nothing to build on", self.title)
    }
}

pub fn by_name(name: &str) -> Result<&'static Known, String> {
    KNOWN.iter().find(|k| k.name == name).ok_or_else(|| {
        format!("unknown network '{name}'; known: {}", KNOWN.iter().map(|k| k.name).collect::<Vec<_>>().join(", "))
    })
}

/// The known network a node is on, judged by what cannot be faked without
/// being a different network: its genesis hash and chain id. A network that
/// has not started has no genesis hash, and nothing is on it.
pub fn by_identity(genesis: &str, chain_id: u32) -> Option<&'static Known> {
    KNOWN.iter().find(|k| k.built_in().chain_id == chain_id && k.genesis().as_deref() == Some(genesis))
}

/// True if `chain_id` is that of a known network whose coins have value,
/// whether or not this process can tell which network a node is on. For
/// refusing what must never happen on such a network: a wrong yes costs
/// nothing there, a wrong no gives coins away.
pub fn has_value(chain_id: u32) -> bool {
    KNOWN.iter().any(|k| !k.test && k.built_in().chain_id == chain_id)
}

/// The signed text of the first block of the network this process runs, if
/// it took one: what a node hands to those who ask, so that they can check
/// for themselves which network it is on.
static CURRENT_START: RwLock<Option<SignedMessage>> = RwLock::new(None);

pub fn set_current_start(signed: Option<SignedMessage>) {
    *CURRENT_START.write().unwrap_or_else(|e| e.into_inner()) = signed;
}

pub fn current_start() -> Option<SignedMessage> {
    CURRENT_START.read().unwrap_or_else(|e| e.into_inner()).clone()
}

static CURRENT_NAME: RwLock<String> = RwLock::new(String::new());

pub fn set_current_name(name: &str) {
    *CURRENT_NAME.write().unwrap_or_else(|e| e.into_inner()) = name.to_string();
}

/// The name of the network this process runs, as its chain spec gives it.
pub fn current_name() -> String {
    CURRENT_NAME.read().unwrap_or_else(|e| e.into_inner()).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The testnet's identity. If this changes, every node already on the
    /// testnet is on a different network from this build.
    #[test]
    fn the_testnet_is_the_network_that_is_running() {
        let testnet = by_name("testnet").unwrap();
        let spec = testnet.spec();
        assert_eq!(testnet.genesis().unwrap(), "b7ac9687ece2777f24a75b36c9ce8266f5fb7064227922e1708c369abbbacf85");
        assert_eq!(spec.chain_id, 1162892337);
        assert_eq!(spec.chain_tag().as_deref(), Some("EPT1"));
        assert_eq!(spec.address_prefix, "tep");
        assert!(spec.alloc.is_empty(), "a public network starts with no coins");
        assert!(!spec.seeds.is_empty());
        assert!(!testnet.awaits_start());
        assert!(by_identity(&testnet.genesis().unwrap(), spec.chain_id).is_some());
        assert!(by_identity(&testnet.genesis().unwrap(), spec.chain_id + 1).is_none());
        assert!(by_name("nonsense").is_err());
        assert_eq!(crate::spec::chain_tag(0x45504d31).as_deref(), Some("EPM1"));
        assert_eq!(crate::spec::chain_tag(7), None);
    }

    /// A known network that waits learns its one text, from its signer only, and then has the first block that text makes.
    #[test]
    fn a_waiting_network_learns_its_one_text_and_then_has_an_identity() {
        use eonproof_core::params::ChainParams;
        use eonproof_core::sig::{Scheme, SecretKey};
        let key = SecretKey::generate(Scheme::HybridEd25519MlDsa65).unwrap();
        let address = key.public_key().unwrap().address();
        let mut spec = ChainSpec::from_params("waiting", &ChainParams::dev(1_800_000_000));
        spec.start = Some(crate::start::Start { signer: address.stored(), urls: Vec::new() });
        let known = Known { name: "waiting-test", title: "Waiting", test: true, explorer_url: "", spec_json: Box::leak(serde_json::to_string(&spec).unwrap().into_boxed_str()) };
        let sign = |text: &str| SignedMessage::sign(&key, address, "ep", text).unwrap();

        assert!(known.awaits_start() && known.genesis().is_none() && known.text().is_none());
        assert!(known.not_started().contains("Waiting has not started"));
        let other = SecretKey::generate(Scheme::HybridEd25519MlDsa65).unwrap();
        assert!(known.learn(&SignedMessage::sign(&other, other.public_key().unwrap().address(), "ep", "mine").unwrap()).is_err());
        assert!(known.awaits_start());

        known.learn(&sign("the first text")).unwrap();
        assert!(!known.awaits_start());
        assert_eq!(known.spec().genesis_message, "the first text");
        assert_eq!(known.text().unwrap().message, "the first text");
        let want = eonproof_core::chain::genesis_block(&spec.started(&sign("the first text")).unwrap().to_params().unwrap()).0.hash().to_hex();
        assert_eq!(known.genesis().unwrap(), want);
        // The same again is taken; another, though signed by the right key, is not, and changes nothing.
        known.learn(&sign("the first text")).unwrap();
        assert!(known.learn(&sign("another text")).unwrap_err().contains("another text"));
        assert_eq!(known.genesis().unwrap(), want);
        assert_eq!(known.start_time(), 1_800_000_000);
        // Where to ask is told only while there is something to ask for.
        assert!(known.start_rules().is_none());
        assert!(Known::for_test("waiting-test-2", "Waiting", &spec).start_rules().is_some());
    }

    /// What mainnet is, as far as it can be known before it starts. A change
    /// to any of these after the release that carries them is another network.
    #[test]
    fn mainnet_is_as_announced_and_has_no_first_block_until_its_text_is_given() {
        use eonproof_core::params::{AccountCharge, COIN, ChainParams, Retarget};
        let mainnet = by_name("mainnet").unwrap();
        assert!(!mainnet.test);
        let spec = mainnet.built_in();
        assert_eq!(spec.chain_tag().as_deref(), Some("EPM1"));
        assert_eq!(spec.address_prefix, "ep");
        // 3 January 2027, 18:15:00 UTC: 18 years after the time in Bitcoin's first block, less its 5 seconds.
        assert_eq!(spec.genesis_time, 1_799_000_100);
        assert_eq!(spec.genesis_time, 1_231_006_505 - 5 + 567_993_600);
        assert!(spec.alloc.is_empty(), "a public network starts with no coins");
        assert!(spec.checkpoints.is_empty());
        assert!(spec.seeds.len() >= 3);
        // It waits: no first block, no identity, and nothing can be said to be on it.
        assert!(spec.awaits_start());
        spec.check_before_start().unwrap();
        assert!(mainnet.text().is_none());
        assert!(mainnet.genesis().is_none());
        assert!(by_identity("", spec.chain_id).is_none());
        let start = spec.start.clone().unwrap();
        assert_eq!(start.signer, "ep3cf867ed1e96bab46e6daa27d63ae85ed50c414fe93afa33cc644d6c433610cf68e0ec3c");
        assert!(start.urls.len() >= 2);

        // Everything else is the standard network, with the faster difficulty rule and the charge for a
        // new account from the first block, names from block 65,000, and nothing left over from the testnet.
        let got = ChainSpec { genesis_message: "-".into(), ..spec.clone() }.to_params().unwrap();
        let mut want = ChainParams::standard(spec.genesis_time);
        want.chain_id = 0x45504d31;
        want.initial_difficulty = 20_000_000_000;
        want.retarget = Some(Retarget { height: 0, half_life: 3600 });
        want.names_height = Some(65_000);
        want.account_charge = Some(AccountCharge { height: 0, amount: COIN / 100 });
        want.genesis_message = "-".into();
        assert_eq!(got, want);
        assert_eq!(got.retarget_at(1), Some(3600));
        assert!(got.max_supply() <= 21_000_000 * u128::from(COIN) && got.max_supply() > 20_999_980 * u128::from(COIN));

        // What must never run on a network with value is refused by the chain id, with no text learned.
        assert!(has_value(spec.chain_id));
        assert!(!has_value(by_name("testnet").unwrap().built_in().chain_id) && !has_value(7));

        // A text from anyone but the named address is not learned.
        use eonproof_core::sig::{Scheme, SecretKey};
        let other = SecretKey::generate(Scheme::HybridEd25519MlDsa65).unwrap();
        let forged = SignedMessage::sign(&other, other.public_key().unwrap().address(), "ep", "mine").unwrap();
        assert!(mainnet.learn(&forged).is_err());
        assert!(mainnet.awaits_start());
    }
}
