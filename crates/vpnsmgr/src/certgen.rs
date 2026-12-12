//! Creates X.509 certificates like the official manager's "Create new
//! certificate" tool: self-signed roots or certificates signed by a CA whose
//! certificate and key are given, saved as PEM files or PKCS#12.

use rcgen::{
    CertificateParams, DistinguishedName, DnType, IsCa, Issuer, KeyPair, PKCS_RSA_SHA256,
    SerialNumber,
};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rustls_pki_types::{CertificateDer, PrivatePkcs8KeyDer};

/// RSA key sizes offered. 1024 and 1536 bits are no longer accepted by the
/// signing library, and no longer safe.
pub const KEY_BITS: &[(u32, &str)] = &[
    (2048, "2048 bits"),
    (3072, "3072 bits"),
    (4096, "4096 bits"),
];

#[derive(Debug, Clone, Default)]
pub struct Request {
    pub common_name: String,
    pub organization: String,
    pub unit: String,
    pub country: String,
    pub state: String,
    pub locality: String,
    /// Empty for a random serial number.
    pub serial: Vec<u8>,
    pub days: u32,
    pub bits: usize,
    /// The CA certificate and key that sign it; `None` for a self-signed root.
    pub issuer: Option<(Vec<u8>, Vec<u8>)>,
}

/// A new certificate and its private key.
#[derive(Debug, Clone)]
pub struct Generated {
    pub cert_der: Vec<u8>,
    pub key_pkcs8_der: Vec<u8>,
}

impl Generated {
    pub fn cert_pem(&self) -> String {
        pem("CERTIFICATE", &self.cert_der)
    }
    pub fn key_pem(&self) -> String {
        pem("PRIVATE KEY", &self.key_pkcs8_der)
    }
    /// A PKCS#12 file holding the certificate and key, encrypted with `password`.
    pub fn pkcs12(&self, password: &str, name: &str) -> Result<Vec<u8>, String> {
        let cert =
            p12_keystore::Certificate::from_der(&self.cert_der).map_err(|e| e.to_string())?;
        let chain = p12_keystore::PrivateKeyChain::new(&self.key_pkcs8_der, [1u8; 20], [cert]);
        let mut store = p12_keystore::KeyStore::new();
        store.add_entry(name, p12_keystore::KeyStoreEntry::PrivateKeyChain(chain));
        store.writer(password).write().map_err(|e| e.to_string())
    }
}

fn pem(tag: &str, der: &[u8]) -> String {
    use base64::Engine;
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = format!("-----BEGIN {tag}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(std::str::from_utf8(line).unwrap());
        out.push('\n');
    }
    out.push_str(&format!("-----END {tag}-----\n"));
    out
}

/// DER from PEM or DER input; `tags` are the PEM labels accepted.
fn der_of(bytes: &[u8], tags: &[&str]) -> Option<Vec<u8>> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return Some(bytes.to_vec());
    };
    if !text.contains("-----BEGIN") {
        return Some(bytes.to_vec());
    }
    for tag in tags {
        let begin = format!("-----BEGIN {tag}-----");
        let end = format!("-----END {tag}-----");
        if let (Some(a), Some(b)) = (text.find(&begin), text.find(&end)) {
            use base64::Engine;
            let body: String = text[a + begin.len()..b].split_whitespace().collect();
            return base64::engine::general_purpose::STANDARD.decode(body).ok();
        }
    }
    None
}

/// A signing key from PKCS#8 or PKCS#1 RSA (as SoftEther saves keys), PEM or DER.
fn signing_key(bytes: &[u8]) -> Result<KeyPair, String> {
    let bad = || "The CA key is not a PEM or DER private key.".to_string();
    if let Some(der) = der_of(bytes, &["PRIVATE KEY"]) {
        if rsa::RsaPrivateKey::from_pkcs8_der(&der).is_ok() {
            return KeyPair::from_pkcs8_der_and_sign_algo(
                &PrivatePkcs8KeyDer::from(der),
                &PKCS_RSA_SHA256,
            )
            .map_err(|e| e.to_string());
        }
        if let Ok(k) = KeyPair::try_from(der.as_slice()) {
            return Ok(k);
        }
    }
    let der = der_of(bytes, &["RSA PRIVATE KEY"]).ok_or_else(bad)?;
    let key = rsa::RsaPrivateKey::from_pkcs1_der(&der).map_err(|_| bad())?;
    let pkcs8 = key.to_pkcs8_der().map_err(|e| e.to_string())?;
    KeyPair::from_pkcs8_der_and_sign_algo(
        &PrivatePkcs8KeyDer::from(pkcs8.as_bytes().to_vec()),
        &PKCS_RSA_SHA256,
    )
    .map_err(|e| e.to_string())
}

pub fn generate(req: &Request) -> Result<Generated, String> {
    if req.common_name.trim().is_empty() {
        return Err("Enter a common name (CN).".into());
    }
    if req.days == 0 {
        return Err("Enter how many days the certificate is valid.".into());
    }
    let rsa_key = rsa::RsaPrivateKey::new(&mut rand::rngs::OsRng, req.bits)
        .map_err(|e| format!("Could not create the key: {e}"))?;
    let key_der = rsa_key.to_pkcs8_der().map_err(|e| e.to_string())?;
    let key = KeyPair::from_pkcs8_der_and_sign_algo(
        &PrivatePkcs8KeyDer::from(key_der.as_bytes().to_vec()),
        &PKCS_RSA_SHA256,
    )
    .map_err(|e| e.to_string())?;

    let mut params = CertificateParams::default();
    let mut dn = DistinguishedName::new();
    for (t, v) in [
        (DnType::CommonName, &req.common_name),
        (DnType::OrganizationName, &req.organization),
        (DnType::OrganizationalUnitName, &req.unit),
        (DnType::CountryName, &req.country),
        (DnType::StateOrProvinceName, &req.state),
        (DnType::LocalityName, &req.locality),
    ] {
        if !v.trim().is_empty() {
            dn.push(t, v.trim());
        }
    }
    params.distinguished_name = dn;
    let now = time::OffsetDateTime::now_utc();
    params.not_before = now - time::Duration::days(1);
    params.not_after = now + time::Duration::days(i64::from(req.days));
    params.serial_number = Some(if req.serial.is_empty() {
        let mut s = [0u8; 16];
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, &mut s);
        s[0] &= 0x7f;
        SerialNumber::from_slice(&s)
    } else {
        SerialNumber::from_slice(&req.serial)
    });

    let cert = match &req.issuer {
        None => {
            // A root can sign others, as the official tool's roots can.
            params.is_ca = IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
            params.self_signed(&key).map_err(|e| e.to_string())?
        }
        Some((ca_cert, ca_key)) => {
            let ca_der = der_of(ca_cert, &["CERTIFICATE"])
                .ok_or("The CA certificate is not a PEM or DER certificate.")?;
            let issuer =
                Issuer::from_ca_cert_der(&CertificateDer::from(ca_der), signing_key(ca_key)?)
                    .map_err(|_| "The CA certificate could not be read.".to_string())?;
            params.signed_by(&key, &issuer).map_err(|e| e.to_string())?
        }
    };
    Ok(Generated {
        cert_der: cert.der().to_vec(),
        key_pkcs8_der: key_der.as_bytes().to_vec(),
    })
}

/// Output formats of the dialog.
pub const FORMATS: &[(u32, &str)] = &[
    (0, "X.509 certificate and private key (two PEM files)"),
    (1, "PKCS#12 file (certificate and key, password protected)"),
];

const SIGNERS: &[(u32, &str)] = &[
    (0, "Self-signed root certificate"),
    (1, "Signed by a CA certificate and key"),
];

pub fn fields() -> Vec<crate::spec::Field> {
    use crate::spec::Field;
    vec![
        Field::text("cn", "Common name (CN)").required(),
        Field::text("o", "Organization (O)"),
        Field::text("ou", "Organizational unit (OU)"),
        Field::text("c", "Country (C)").help("Two-letter code, e.g. US."),
        Field::text("st", "State or province (ST)"),
        Field::text("l", "Locality (L)"),
        Field::hex("serial", "Serial number").help("Leave empty for a random one."),
        Field::int("days", "Valid for (days)", 1, 36500).required(),
        Field::choice("bits", "Key length", KEY_BITS),
        Field::section("Signer"),
        Field::choice("signer", "Sign with", SIGNERS),
        Field::file("ca_cert", "CA certificate"),
        Field::file("ca_key", "CA private key"),
        Field::section("Save as"),
        Field::choice("format", "Format", FORMATS),
        Field::password("p12_password", "PKCS#12 password"),
    ]
}

pub fn defaults() -> serde_json::Value {
    serde_json::json!({
        "cn": "", "o": "", "ou": "", "c": "", "st": "", "l": "", "serial": "",
        "days": 3650, "bits": 2048, "signer": 0, "ca_cert": "", "ca_key": "",
        "format": 0, "p12_password": "",
    })
}

/// The request a submitted dialog describes.
pub fn request(v: &serde_json::Value) -> Result<Request, String> {
    use crate::spec::{get_bin, get_str, get_u64};
    let issuer = if get_u64(v, "signer") == 1 {
        let (c, k) = (get_bin(v, "ca_cert"), get_bin(v, "ca_key"));
        if c.is_empty() || k.is_empty() {
            return Err("Choose the CA certificate and its private key.".into());
        }
        Some((c, k))
    } else {
        None
    };
    let country = get_str(v, "c").trim().to_string();
    if !country.is_empty() && country.chars().count() != 2 {
        return Err("The country must be a two-letter code.".into());
    }
    Ok(Request {
        common_name: get_str(v, "cn").trim().into(),
        organization: get_str(v, "o"),
        unit: get_str(v, "ou"),
        country,
        state: get_str(v, "st"),
        locality: get_str(v, "l"),
        serial: get_bin(v, "serial"),
        days: get_u64(v, "days") as u32,
        bits: match get_u64(v, "bits") {
            b @ (3072 | 4096) => b as usize,
            _ => 2048,
        },
        issuer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use x509_parser::prelude::*;

    #[test]
    fn dialog_values_become_a_request() {
        let mut v = defaults();
        v["cn"] = serde_json::json!(" bob ");
        v["serial"] = serde_json::json!("AQI=");
        let r = request(&v).unwrap();
        assert_eq!(
            (r.common_name.as_str(), r.days, r.bits),
            ("bob", 3650, 2048)
        );
        assert_eq!(r.serial, [1, 2]);
        assert!(r.issuer.is_none());
        v["signer"] = serde_json::json!(1);
        assert!(request(&v).unwrap_err().contains("CA"));
        v["signer"] = serde_json::json!(0);
        v["c"] = serde_json::json!("Poland");
        assert!(request(&v).is_err());
        for f in fields().iter().filter(|f| !f.key.is_empty()) {
            assert!(v.get(f.key).is_some(), "{}", f.key);
        }
    }

    fn req(cn: &str) -> Request {
        Request {
            common_name: cn.into(),
            organization: "Example".into(),
            country: "PL".into(),
            days: 365,
            bits: 2048,
            ..Default::default()
        }
    }

    #[test]
    fn self_signed_root_has_the_subject() {
        let mut r = req("root");
        r.serial = vec![0x01, 0x02];
        let g = generate(&r).unwrap();
        let (_, c) = parse_x509_certificate(&g.cert_der).unwrap();
        assert_eq!(c.subject().to_string(), "CN=root, O=Example, C=PL");
        assert_eq!(c.subject(), c.issuer());
        assert_eq!(c.raw_serial(), &[0x01, 0x02]);
        assert!(c.is_ca());
        let days =
            (c.validity().not_after.timestamp() - c.validity().not_before.timestamp()) / 86400;
        assert_eq!(days, 366);
        assert!(g.cert_pem().starts_with("-----BEGIN CERTIFICATE-----\n"));
        assert!(g.key_pem().starts_with("-----BEGIN PRIVATE KEY-----\n"));
    }

    #[test]
    fn signed_by_a_ca_from_pem_and_pkcs1_key() {
        let ca = generate(&req("ca")).unwrap();
        let pkcs1 = {
            use rsa::pkcs1::EncodeRsaPrivateKey;
            let k = rsa::RsaPrivateKey::from_pkcs8_der(&ca.key_pkcs8_der).unwrap();
            k.to_pkcs1_pem(Default::default()).unwrap().to_string()
        };
        for key in [
            ca.key_pem().into_bytes(),
            pkcs1.into_bytes(),
            ca.key_pkcs8_der.clone(),
        ] {
            let mut r = req("alice");
            r.issuer = Some((ca.cert_pem().into_bytes(), key));
            let g = generate(&r).unwrap();
            let (_, c) = parse_x509_certificate(&g.cert_der).unwrap();
            let (_, issuer) = parse_x509_certificate(&ca.cert_der).unwrap();
            assert_eq!(c.issuer(), issuer.subject());
            c.verify_signature(Some(issuer.public_key())).unwrap();
        }
    }

    #[test]
    fn pkcs12_round_trips() {
        let g = generate(&req("p12")).unwrap();
        let p12 = g.pkcs12("secret", "p12").unwrap();
        let store = p12_keystore::KeyStore::from_pkcs12(&p12, "secret").unwrap();
        let (_, chain) = store.private_key_chain().unwrap();
        assert_eq!(chain.chain()[0].as_der(), g.cert_der.as_slice());
        assert_eq!(chain.key(), g.key_pkcs8_der.as_slice());
        assert!(p12_keystore::KeyStore::from_pkcs12(&p12, "wrong").is_err());
    }

    #[test]
    fn bad_input_is_explained() {
        assert!(generate(&req(" ")).unwrap_err().contains("common name"));
        let mut r = req("x");
        r.issuer = Some((b"junk".to_vec(), b"junk".to_vec()));
        assert!(generate(&r).is_err());
    }
}
