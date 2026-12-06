//! Lili BIM's place in the Lili family: the id a handoff envelope is addressed to, the product name
//! LiliKeys knows it by, and the check that reads a key for it. `lili-interop` owns the contract;
//! this is the thin adapter that puts this app's identity over it.

#![forbid(unsafe_code)]

pub mod license;

/// Lili BIM's id in handoff envelopes and chain steps.
pub const APP_ID: &str = "lili.apps.bim";
/// The Hub's id, the other end of every handoff.
pub const HUB_ID: &str = "lili.apps.hub";
/// The LiliKeys product name (the key LiliKeys' products.json lists).
pub const PRODUCT: &str = "lilibim";
/// The LiliKeys key prefix: every Lili BIM key starts with this and a dot.
pub const KEY_PREFIX: &str = "LBM1";
/// The product's LiliKeys public key, pasted here when LiliKeys mints the keypair (the product is
/// a placeholder until then). An empty constant verifies nothing, by interop's own test, so the
/// status says that plainly instead of blaming the key the user has.
pub const PUBKEY_B64URL: &str = "";
