//! Ed25519 verification over canonical JSON. Used for release feeds and for
//! license keys (the key envelope signs its own payload segment).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;

pub fn verify_signature(msg: &[u8], sig_b64url: &str, pubkey_b64url: &str) -> Result<(), String> {
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let pk: [u8; 32] = URL_SAFE_NO_PAD
        .decode(pubkey_b64url.trim())
        .map_err(|e| format!("pubkey: {e}"))?
        .try_into()
        .map_err(|_| "pubkey: expected 32 bytes".to_string())?;
    let key = VerifyingKey::from_bytes(&pk).map_err(|e| format!("pubkey: {e}"))?;
    let sig: [u8; 64] = URL_SAFE_NO_PAD
        .decode(sig_b64url.trim())
        .map_err(|e| format!("signature: {e}"))?
        .try_into()
        .map_err(|_| "signature: expected 64 bytes".to_string())?;
    key.verify(msg, &Signature::from_bytes(&sig))
        .map_err(|_| "signature does not verify".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canonical::canonical;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    #[test]
    fn verifies_and_rejects_tampering() {
        let sk = SigningKey::from_bytes(&[3u8; 32]);
        let pubkey = URL_SAFE_NO_PAD.encode(sk.verifying_key().to_bytes());
        let msg = canonical(&json!({"b": 2, "a": [1, 2]}));
        let sig = URL_SAFE_NO_PAD.encode(sk.sign(msg.as_bytes()).to_bytes());
        assert!(verify_signature(msg.as_bytes(), &sig, &pubkey).is_ok());
        assert!(verify_signature(b"{\"a\":1}", &sig, &pubkey).is_err());
    }
}
