//! Creates X.509 certificates like the official manager's "Create new
//! certificate" tool: self-signed roots or certificates signed by a CA whose
//! certificate and key are given, saved as PEM files or PKCS#12.

use rcgen::{
    CertificateParams, DistinguishedName, DnType, IsCa, Issuer, KeyPair, PKCS_RSA_SHA256,
    SerialNumber,
};
use rsa::pkcs1::DecodeRsaPrivateKey;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use rustls_pki_types::CertificateDer;

/// RSA key sizes offered, as in the official tool. 1024 and 1536 bits are
/// kept for compatibility with old devices; they are no longer safe.
pub const KEY_BITS: &[(u32, &str)] = &[
    (1024, "1024 bits"),
    (1536, "1536 bits"),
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
    /// The certificate and key as `name.cer` and `name.key` (PEM).
    pub fn pem_files(&self, name: &str) -> Vec<(String, Vec<u8>)> {
        vec![
            (format!("{name}.cer"), self.cert_pem().into_bytes()),
            (format!("{name}.key"), self.key_pem().into_bytes()),
        ]
    }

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
/// An RSA key that signs with SHA-256, of any size. ring, behind rcgen's own
/// key pairs, refuses keys under 2048 bits, which the official tool makes.
struct RsaSigner {
    key: rsa::RsaPrivateKey,
    public_der: Vec<u8>,
}

impl RsaSigner {
    fn new(key: rsa::RsaPrivateKey) -> Result<Self, String> {
        use rsa::pkcs1::EncodeRsaPublicKey;
        let public_der = key
            .to_public_key()
            .to_pkcs1_der()
            .map_err(|e| e.to_string())?
            .as_bytes()
            .to_vec();
        Ok(Self { key, public_der })
    }
}

impl rcgen::PublicKeyData for RsaSigner {
    fn der_bytes(&self) -> &[u8] {
        &self.public_der
    }
    fn algorithm(&self) -> &'static rcgen::SignatureAlgorithm {
        &PKCS_RSA_SHA256
    }
}

impl rcgen::SigningKey for RsaSigner {
    fn sign(&self, msg: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        use rsa::signature::{SignatureEncoding, Signer};
        let signer = rsa::pkcs1v15::SigningKey::<sha2::Sha256>::new(self.key.clone());
        let sig = signer
            .try_sign(msg)
            .map_err(|_| rcgen::Error::RemoteKeyError)?;
        Ok(sig.to_vec())
    }
}

/// A CA's key: RSA keys of any size, or another kind rcgen signs itself.
enum CaKey {
    Rsa(RsaSigner),
    Other(KeyPair),
}

impl rcgen::PublicKeyData for CaKey {
    fn der_bytes(&self) -> &[u8] {
        match self {
            CaKey::Rsa(k) => k.der_bytes(),
            CaKey::Other(k) => k.der_bytes(),
        }
    }
    fn algorithm(&self) -> &'static rcgen::SignatureAlgorithm {
        match self {
            CaKey::Rsa(k) => k.algorithm(),
            CaKey::Other(k) => k.algorithm(),
        }
    }
}

impl rcgen::SigningKey for CaKey {
    fn sign(&self, msg: &[u8]) -> Result<Vec<u8>, rcgen::Error> {
        match self {
            CaKey::Rsa(k) => k.sign(msg),
            CaKey::Other(k) => k.sign(msg),
        }
    }
}

fn signing_key(bytes: &[u8]) -> Result<CaKey, String> {
    let bad = || "The CA key is not a PEM or DER private key.".to_string();
    if let Some(der) = der_of(bytes, &["PRIVATE KEY"]) {
        if let Ok(k) = rsa::RsaPrivateKey::from_pkcs8_der(&der) {
            return Ok(CaKey::Rsa(RsaSigner::new(k)?));
        }
        if let Ok(k) = KeyPair::try_from(der.as_slice()) {
            return Ok(CaKey::Other(k));
        }
    }
    let der = der_of(bytes, &["RSA PRIVATE KEY"]).ok_or_else(bad)?;
    let key = rsa::RsaPrivateKey::from_pkcs1_der(&der).map_err(|_| bad())?;
    Ok(CaKey::Rsa(RsaSigner::new(key)?))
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
    let key = RsaSigner::new(rsa_key)?;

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

/// A certificate, its private key and any intermediate CA certificates, as
/// `SetServerCert` takes them.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyPairFiles {
    pub cert: Vec<u8>,
    pub key: Vec<u8>,
    pub chain: Vec<Vec<u8>>,
}

/// All PEM blocks labelled `tag`, decoded.
fn pem_blocks(text: &str, tag: &str) -> Vec<Vec<u8>> {
    use base64::Engine;
    let (begin, end) = (
        format!("-----BEGIN {tag}-----"),
        format!("-----END {tag}-----"),
    );
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(a) = rest.find(&begin) {
        let Some(b) = rest[a..].find(&end) else { break };
        let body: String = rest[a + begin.len()..a + b].split_whitespace().collect();
        if let Ok(d) = base64::engine::general_purpose::STANDARD.decode(body) {
            out.push(d);
        }
        rest = &rest[a + b + end.len()..];
    }
    out
}

/// The private key in `bytes`, decrypted with `password` when it is an
/// encrypted PKCS#8 key; other PEM or DER keys are passed on for the server
/// to read.
fn load_key(bytes: &[u8], password: &str) -> Result<Vec<u8>, String> {
    let text = std::str::from_utf8(bytes).unwrap_or("");
    if let Some(enc) = pem_blocks(text, "ENCRYPTED PRIVATE KEY").into_iter().next() {
        let info = pkcs8::EncryptedPrivateKeyInfo::try_from(enc.as_slice())
            .map_err(|_| "The private key could not be read.".to_string())?;
        let doc = info
            .decrypt(password)
            .map_err(|_| "Wrong password for the private key.".to_string())?;
        return Ok(doc.as_bytes().to_vec());
    }
    if text.contains("Proc-Type: 4,ENCRYPTED") {
        return Err(
            "This key uses old-style PEM encryption. Convert it to PKCS#8 or PKCS#12 first.".into(),
        );
    }
    for tag in ["PRIVATE KEY", "RSA PRIVATE KEY", "EC PRIVATE KEY"] {
        if text.contains(&format!("-----BEGIN {tag}-----")) {
            let start = text.find(&format!("-----BEGIN {tag}-----")).unwrap();
            let end_tag = format!("-----END {tag}-----");
            let end = text[start..]
                .find(&end_tag)
                .map(|e| start + e + end_tag.len());
            return match end {
                Some(e) => Ok(format!("{}\n", &text[start..e]).into_bytes()),
                None => Err("The private key could not be read.".into()),
            };
        }
    }
    if text.contains("-----BEGIN") {
        return Err("No private key found in the key file.".into());
    }
    Ok(bytes.to_vec())
}

/// Reads a certificate and key the way the official import does: a PKCS#12
/// file (with `password`), or a certificate file (PEM, possibly a full chain,
/// or DER) plus a key file. The key may also sit in the certificate's PEM file.
pub fn load_key_pair(
    cert_file: &[u8],
    key_file: &[u8],
    password: &str,
) -> Result<KeyPairFiles, String> {
    if cert_file.is_empty() {
        return Err("Choose a certificate or PKCS#12 file.".into());
    }
    let is_pem = std::str::from_utf8(cert_file).is_ok_and(|t| t.contains("-----BEGIN"));
    if !is_pem && x509_parser::parse_x509_certificate(cert_file).is_err() {
        let store = p12_keystore::KeyStore::from_pkcs12(cert_file, password).map_err(|_| {
            "The file is neither a certificate nor a PKCS#12 file, or the password is wrong."
                .to_string()
        })?;
        let (_, kc) = store
            .private_key_chain()
            .ok_or("The PKCS#12 file holds no private key.")?;
        let mut certs = kc.chain().iter().map(|c| c.as_der().to_vec());
        let cert = certs
            .next()
            .ok_or("The PKCS#12 file holds no certificate.")?;
        return Ok(KeyPairFiles {
            cert,
            key: kc.key().to_vec(),
            chain: certs.collect(),
        });
    }
    let (cert, chain) = if is_pem {
        let text = std::str::from_utf8(cert_file).unwrap();
        let mut certs = pem_blocks(text, "CERTIFICATE").into_iter();
        let cert = certs.next().ok_or("No certificate found in the file.")?;
        (cert, certs.collect())
    } else {
        (cert_file.to_vec(), vec![])
    };
    if x509_parser::parse_x509_certificate(&cert).is_err() {
        return Err("The certificate could not be read.".into());
    }
    let key = if key_file.is_empty() {
        if !is_pem {
            return Err("Choose the private key file.".into());
        }
        load_key(cert_file, password).map_err(|_| "Choose the private key file.".to_string())?
    } else {
        load_key(key_file, password)?
    };
    Ok(KeyPairFiles { cert, key, chain })
}

/// A file name from the common name: letters, digits, `-`, `_` and `.`.
pub fn file_stem(cn: &str) -> String {
    let s: String = cn
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let s = s.trim_matches('.').to_string();
    if s.is_empty() {
        "certificate".into()
    } else {
        s
    }
}

/// Output formats of the dialog.
pub const FORMATS: &[(u32, &str)] = &[
    (0, "X.509 certificate and private key (two PEM files)"),
    (1, "PKCS#12 file (certificate and key, password protected)"),
    (2, "Write to a smart card"),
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
        Field::text("card_name", "Name on the smart card")
            .help("Leave empty to use the common name."),
    ]
}

pub fn defaults() -> serde_json::Value {
    serde_json::json!({
        "cn": "", "o": "", "ou": "", "c": "", "st": "", "l": "", "serial": "",
        "days": 3650, "bits": 2048, "signer": 0, "ca_cert": "", "ca_key": "",
        "format": 0, "p12_password": "", "card_name": "",
    })
}

/// The dialog's fields without the "save as" part, for forms that use the
/// result directly.
pub fn request_fields() -> Vec<crate::spec::Field> {
    fields()
        .into_iter()
        .take_while(|f| f.label != "Save as")
        .collect()
}

/// A certificate's DER, from DER or PEM.
pub fn cert_der(bytes: &[u8]) -> Result<Vec<u8>, String> {
    der_of(bytes, &["CERTIFICATE"]).ok_or_else(|| "The file is not a certificate.".to_string())
}

/// A private key (PEM or DER, PKCS#8 or PKCS#1 RSA) as PKCS#8 DER.
pub fn key_der(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "The private key could not be read.".to_string();
    if let Some(der) = der_of(bytes, &["PRIVATE KEY"])
        && pkcs8::PrivateKeyInfo::try_from(der.as_slice()).is_ok()
    {
        return Ok(der);
    }
    let der = der_of(bytes, &["RSA PRIVATE KEY"]).ok_or_else(bad)?;
    let key = rsa::RsaPrivateKey::from_pkcs1_der(&der).map_err(|_| bad())?;
    Ok(key.to_pkcs8_der().map_err(|_| bad())?.as_bytes().to_vec())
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
            b @ (1024 | 1536 | 3072 | 4096) => b as usize,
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

    fn kp(g: &Generated) -> KeyPairFiles {
        KeyPairFiles {
            cert: g.cert_der.clone(),
            key: g.key_pkcs8_der.clone(),
            chain: vec![],
        }
    }

    #[test]
    fn key_pairs_load_from_every_format() {
        let ca = generate(&req("ca")).unwrap();
        let mut r = req("leaf");
        r.issuer = Some((ca.cert_der.clone(), ca.key_pkcs8_der.clone()));
        let leaf = generate(&r).unwrap();

        // PKCS#12
        let p12 = leaf.pkcs12("pw", "leaf").unwrap();
        assert_eq!(load_key_pair(&p12, &[], "pw").unwrap(), kp(&leaf));
        assert!(load_key_pair(&p12, &[], "bad").is_err());

        // full chain PEM + separate key; DER cert + DER key
        let full = format!("{}{}", leaf.cert_pem(), ca.cert_pem());
        let got = load_key_pair(full.as_bytes(), leaf.key_pem().as_bytes(), "").unwrap();
        assert_eq!(got.cert, leaf.cert_der);
        assert_eq!(got.chain, vec![ca.cert_der.clone()]);
        assert_eq!(got.key, leaf.key_pem().into_bytes());
        let got = load_key_pair(&leaf.cert_der, &leaf.key_pkcs8_der, "").unwrap();
        assert_eq!(got, kp(&leaf));

        // key inside the certificate's PEM
        let both = format!("{}{}", leaf.cert_pem(), leaf.key_pem());
        assert_eq!(
            load_key_pair(both.as_bytes(), &[], "").unwrap().key,
            leaf.key_pem().into_bytes()
        );

        // encrypted PKCS#8
        let enc = {
            use rsa::pkcs8::EncodePrivateKey;
            let k = rsa::RsaPrivateKey::from_pkcs8_der(&leaf.key_pkcs8_der).unwrap();
            k.to_pkcs8_encrypted_pem(rand::rngs::OsRng, "kp", Default::default())
                .unwrap()
                .to_string()
        };
        let got = load_key_pair(leaf.cert_pem().as_bytes(), enc.as_bytes(), "kp").unwrap();
        assert_eq!(got.key, leaf.key_pkcs8_der);
        assert!(load_key_pair(leaf.cert_pem().as_bytes(), enc.as_bytes(), "x").is_err());

        assert!(load_key_pair(leaf.cert_pem().as_bytes(), &[], "").is_err());
        assert!(load_key_pair(b"junk", &[], "").is_err());
    }

    #[test]
    fn every_official_key_length_works() {
        let sizes: Vec<u32> = KEY_BITS.iter().map(|k| k.0).collect();
        assert_eq!(sizes, [1024, 1536, 2048, 3072, 4096]);
        let mut r = req("small");
        r.bits = 1024;
        let ca = generate(&r).unwrap();
        let (_, c) = parse_x509_certificate(&ca.cert_der).unwrap();
        assert_eq!(c.public_key().parsed().unwrap().key_size(), 1024);
        // ring, behind x509-parser's check, refuses small keys: check with rsa.
        let verify = |cert: &x509_parser::certificate::X509Certificate, by: &[u8]| {
            use rsa::pkcs1::DecodeRsaPublicKey;
            use rsa::signature::Verifier;
            let k = rsa::RsaPublicKey::from_pkcs1_der(by).unwrap();
            let v = rsa::pkcs1v15::VerifyingKey::<sha2::Sha256>::new(k);
            let sig =
                rsa::pkcs1v15::Signature::try_from(cert.signature_value.data.as_ref()).unwrap();
            v.verify(cert.tbs_certificate.as_ref(), &sig).unwrap();
        };
        verify(&c, &c.public_key().subject_public_key.data);
        // A 1024-bit CA can sign a 1536-bit certificate.
        let mut r = req("leaf");
        r.bits = 1536;
        r.issuer = Some((ca.cert_der.clone(), ca.key_pkcs8_der.clone()));
        let leaf = generate(&r).unwrap();
        let (_, l) = parse_x509_certificate(&leaf.cert_der).unwrap();
        verify(&l, &c.public_key().subject_public_key.data);
        assert_eq!(l.public_key().parsed().unwrap().key_size(), 1536);
    }

    #[test]
    fn bad_input_is_explained() {
        assert!(generate(&req(" ")).unwrap_err().contains("common name"));
        let mut r = req("x");
        r.issuer = Some((b"junk".to_vec(), b"junk".to_vec()));
        assert!(generate(&r).is_err());
    }
}
