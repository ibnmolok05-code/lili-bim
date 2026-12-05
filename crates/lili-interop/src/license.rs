//! License keys, same format the family apps already read:
//!
//! ```text
//! <PREFIX>.<base64url(payload JSON)>.<base64url(ed25519 signature)>
//! ```
//!
//! The signature covers the ASCII bytes of the payload segment, so the hub can
//! verify a key offline with the product's public key. Verification is the only
//! thing the hub does with a private key it does not own: it never mints keys.
//!
//! Payload fields the hub understands (all optional except `tier`):
//!   id, name, email, product, tier, iat, exp ("YYYY-MM-DD"),
//!   entVer ("0.2" covers up to 0.2.x), entUntil ("YYYY-MM-DD", last build
//!   date covered), machines (array of machine codes), mach (single code).
//!
//! Font products use the same envelope with `kind: "font"` plus their own
//! terms (`devices`, `embedding`, `web`). Apps ignore those fields; the font
//! installer and the receipt page read them.

use crate::version::covered_by_ent_ver;

/// Days an expired key keeps working before the app goes read-only.
pub const GRACE_DAYS: i64 = 7;

/// Days since 1970-01-01 for a `YYYY-MM-DD` date (Howard Hinnant's algorithm).
fn parse_day(date: &str) -> Option<i64> {
    let mut it = date.split('-');
    let y: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let d: i64 = it.next()?.parse().ok()?;
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde_json::Value;

#[derive(Debug, Clone)]
pub struct Entitlement {
    pub prefix: String,
    pub payload: Value,
    pub product: String,
    pub kind: String,
    pub tier: String,
    pub id: String,
    pub exp: Option<String>,
    pub ent_ver: Option<String>,
    pub ent_until: Option<String>,
    pub machines: Vec<String>,
    pub devices: Option<u64>,
    pub embedding: Vec<String>,
    pub web: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LicenseError {
    Malformed(String),
    BadSignature,
    Expired(String),
    OutOfCoverage { ent_ver: String },
    WrongMachine,
    WrongProduct { expected: String, got: String },
}

impl std::fmt::Display for LicenseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            LicenseError::Malformed(m) => write!(f, "مفتاح غير سليم: {m}"),
            LicenseError::BadSignature => write!(f, "توقيع المفتاح مش صح"),
            LicenseError::Expired(d) => write!(f, "الترخيص انتهى في {d}"),
            LicenseError::OutOfCoverage { ent_ver } => {
                write!(f, "المفتاح بيغطي لحد النسخة {ent_ver}.x")
            }
            LicenseError::WrongMachine => write!(f, "المفتاح مش متفعّل على الجهاز ده"),
            LicenseError::WrongProduct { expected, got } => {
                write!(f, "المفتاح ده لمنتج {got} مش {expected}")
            }
        }
    }
}

pub fn verify_key(key: &str, pubkey_b64url: &str) -> Result<Entitlement, LicenseError> {
    let key = key.trim();
    let parts: Vec<&str> = key.split('.').collect();
    if parts.len() != 3 {
        return Err(LicenseError::Malformed("المفتاح لازم يكون 3 أجزاء".into()));
    }
    let (prefix, payload_seg, sig_seg) = (parts[0], parts[1], parts[2]);
    if prefix.is_empty() {
        return Err(LicenseError::Malformed("بادئة المنتج ناقصة".into()));
    }

    crate::sig::verify_signature(payload_seg.as_bytes(), sig_seg, pubkey_b64url)
        .map_err(|_| LicenseError::BadSignature)?;

    let raw = URL_SAFE_NO_PAD
        .decode(payload_seg)
        .map_err(|e| LicenseError::Malformed(format!("payload: {e}")))?;
    let payload: Value = serde_json::from_slice(&raw)
        .map_err(|e| LicenseError::Malformed(format!("payload JSON: {e}")))?;

    let s = |k: &str| {
        payload
            .get(k)
            .and_then(|v| v.as_str())
            .map(|v| v.to_string())
    };

    let machines = match payload.get("machines") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => match payload.get("mach").and_then(|v| v.as_str()) {
            Some(m) => vec![m.to_string()],
            None => Vec::new(),
        },
    };
    let embedding = match payload.get("embedding") {
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(|s| s.to_string()))
            .collect(),
        _ => Vec::new(),
    };

    Ok(Entitlement {
        prefix: prefix.to_string(),
        product: s("product").unwrap_or_else(|| prefix.to_string()),
        kind: s("kind").unwrap_or_else(|| "app".to_string()),
        tier: s("tier").unwrap_or_else(|| "personal".to_string()),
        id: s("id").unwrap_or_default(),
        exp: s("exp"),
        ent_ver: s("entVer").or_else(|| s("entMajor")),
        ent_until: s("entUntil"),
        machines,
        devices: payload.get("devices").and_then(|v| v.as_u64()),
        embedding,
        web: payload
            .get("web")
            .and_then(|v| v.as_bool())
            .unwrap_or(false),
        payload,
    })
}

/// The one license check every app and the Hub calls. Nothing else in the
/// family re-implements key verification.
///
/// Returns the parsed entitlement when the key is genuine, belongs to
/// `product`, is not expired, covers `app_version`, and is bound to `machine`.
pub fn check_key_for(
    key: &str,
    pubkey_b64url: &str,
    product: &str,
    app_version: &str,
    today: &str,
    machine: Option<&str>,
) -> Result<Entitlement, LicenseError> {
    let ent = verify_key(key, pubkey_b64url)?;
    if !ent.product.is_empty() && ent.product != product {
        return Err(LicenseError::WrongProduct {
            expected: product.to_string(),
            got: ent.product.clone(),
        });
    }
    ent.check(app_version, today, machine)?;
    Ok(ent)
}

#[cfg(test)]
mod empty_pubkey_tests {
    use super::*;

    /// An unconfigured app (no public key yet) must never accept a key. This is
    /// what stops a "stub that always passes" from ever shipping: with an empty
    /// constant there is no input that verifies.
    #[test]
    fn an_empty_pubkey_never_accepts_a_key() {
        for key in ["LILI1.eyJhIjoxfQ.c2ln", "", "not a key", "LILI1.."] {
            let got = check_key_for(key, "", "lilipdf", "0.1.0", "2026-12-04", None);
            assert!(
                matches!(
                    got,
                    Err(LicenseError::BadSignature) | Err(LicenseError::Malformed(_))
                ),
                "{key:?} must not verify against an empty pubkey, got {got:?}"
            );
        }
    }
}

impl Entitlement {
    /// Can this key run `app_version` on `machine` on date `today` (YYYY-MM-DD)?
    pub fn check(
        &self,
        app_version: &str,
        today: &str,
        machine: Option<&str>,
    ) -> Result<(), LicenseError> {
        if let Some(exp) = &self.exp {
            if exp.as_str() < today {
                return Err(LicenseError::Expired(exp.clone()));
            }
        }
        if let Some(ent_ver) = &self.ent_ver {
            if !covered_by_ent_ver(app_version, ent_ver) {
                return Err(LicenseError::OutOfCoverage {
                    ent_ver: ent_ver.clone(),
                });
            }
        }
        if !self.machines.is_empty() {
            match machine {
                Some(m) if self.machines.iter().any(|x| x == m) => {}
                _ => return Err(LicenseError::WrongMachine),
            }
        }
        Ok(())
    }

    /// Days since `exp` on `today`: 0 on the expiry date, 1 the day after,
    /// negative before it. `None` when the key has no expiry.
    ///
    /// The family rule is a 7-day grace after `exp`: the app keeps opening and
    /// keeps working during those days, shows a renewal banner, and only after
    /// `GRACE_DAYS` turns read-only. `check` still reports `Expired` the day
    /// after `exp`, so the app decides with this helper whether that expiry is
    /// inside the grace window or past it.
    pub fn days_since_expiry(&self, today: &str) -> Option<i64> {
        let exp = self.exp.as_deref()?;
        let (a, b) = (parse_day(exp)?, parse_day(today)?);
        Some(b - a)
    }

    /// Is the key expired but still inside the grace window on `today`?
    pub fn in_grace(&self, today: &str) -> bool {
        matches!(self.days_since_expiry(today), Some(d) if d > 0 && d <= GRACE_DAYS)
    }

    /// Font terms, as the catalog describes them.
    pub fn font_terms(&self) -> (Option<u64>, Vec<String>, bool) {
        (self.devices, self.embedding.clone(), self.web)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};
    use serde_json::json;

    fn key_with(payload: Value) -> (String, String) {
        let sk = SigningKey::from_bytes(&[9u8; 32]);
        let pubkey = URL_SAFE_NO_PAD.encode(sk.verifying_key().to_bytes());
        let seg = URL_SAFE_NO_PAD.encode(serde_json::to_vec(&payload).unwrap());
        let sig = URL_SAFE_NO_PAD.encode(sk.sign(seg.as_bytes()).to_bytes());
        (format!("LILI1.{seg}.{sig}"), pubkey)
    }

    #[test]
    fn grace_window_is_seven_days_after_expiry() {
        let (key, pubkey) = key_with(json!({
            "tier": "personal", "product": "lilitype", "exp": "2026-12-04"
        }));
        let e = verify_key(&key, &pubkey).unwrap();
        assert_eq!(e.days_since_expiry("2026-12-04"), Some(0));
        assert!(!e.in_grace("2026-12-04"));
        assert_eq!(e.days_since_expiry("2026-12-11"), Some(7));
        assert!(e.in_grace("2026-12-11"));
        assert!(!e.in_grace("2026-12-12"));
        assert_eq!(e.days_since_expiry("2026-11-27"), Some(-7));
    }

    #[test]
    fn verifies_and_reads_annual_app_key() {
        let (key, pubkey) = key_with(json!({
            "id": "LIC-1", "tier": "personal", "product": "lilitype",
            "exp": "2027-12-04", "entVer": "0.2", "machines": ["AAAA-BBBB"]
        }));
        let e = verify_key(&key, &pubkey).unwrap();
        assert_eq!(e.tier, "personal");
        assert_eq!(e.product, "lilitype");
        assert!(e.check("0.2.1", "2026-12-04", Some("AAAA-BBBB")).is_ok());
    }

    #[test]
    fn rejects_tampering_expiry_coverage_and_machine() {
        let (key, pubkey) = key_with(json!({
            "tier": "personal", "exp": "2027-01-01", "entVer": "0.2", "machines": ["AAAA"]
        }));
        let e = verify_key(&key, &pubkey).unwrap();
        assert_eq!(
            e.check("0.2.0", "2028-01-01", Some("AAAA")),
            Err(LicenseError::Expired("2027-01-01".into()))
        );
        assert!(matches!(
            e.check("0.3.0", "2026-12-04", Some("AAAA")),
            Err(LicenseError::OutOfCoverage { .. })
        ));
        assert_eq!(
            e.check("0.2.0", "2026-12-04", Some("ZZZZ")),
            Err(LicenseError::WrongMachine)
        );

        let mut bad = key.clone();
        bad.push('A');
        assert!(matches!(
            verify_key(&bad, &pubkey),
            Err(LicenseError::BadSignature) | Err(LicenseError::Malformed(_))
        ));
    }

    #[test]
    fn reads_font_terms() {
        let (key, pubkey) = key_with(json!({
            "tier": "desktop", "kind": "font", "product": "font-shams",
            "devices": 2, "embedding": ["print", "app"], "web": false
        }));
        let e = verify_key(&key, &pubkey).unwrap();
        assert_eq!(e.kind, "font");
        assert_eq!(
            e.font_terms(),
            (Some(2), vec!["print".to_string(), "app".to_string()], false)
        );
    }
}
