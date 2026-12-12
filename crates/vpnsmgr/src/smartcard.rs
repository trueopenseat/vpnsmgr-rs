//! Smart cards and USB tokens through their PKCS#11 module: the official
//! manager's Smart Card Manager (list, import, export, delete, change PIN)
//! and "save to a smart card" in its certificate tool. The official manager
//! knows a fixed list of Windows modules; this also takes any module path,
//! so OpenSC, SoftHSM and vendor modules work on every system.

use cryptoki::context::{CInitializeArgs, CInitializeFlags, Pkcs11};
use cryptoki::object::{Attribute, AttributeType, CertificateType, KeyType, ObjectClass};
use cryptoki::session::{Session, UserType};
use cryptoki::slot::Slot;
use cryptoki::types::AuthPin;
use std::path::{Path, PathBuf};

/// A PKCS#11 module the user can pick.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Module {
    pub name: String,
    pub path: PathBuf,
}

/// Modules the official manager supports (Windows), as (device, vendor, DLL).
pub const OFFICIAL_WINDOWS: &[(&str, &str, &str)] = &[
    ("Standard-9 IC Card", "Dai Nippon Printing", "DNPS9P11.DLL"),
    ("ePass 1000", "Feitian Technologies", "EP1PK111.DLL"),
    ("DNP Felica", "Dai Nippon Printing", "DNPFP11.DLL"),
    ("eToken", "Aladdin", "ETPKCS11.DLL"),
    ("Standard-9 IC Card", "Fujitsu", "F3EZSCL2.DLL"),
    ("ASECard", "Athena", "ASEPKCS.DLL"),
    ("Gemplus IC Card", "Gemplus", "PK2PRIV.DLL"),
    ("1-Wire & iButton", "DALLAS SEMICONDUCTOR", "DSPKCS.DLL"),
    ("JPKI IC Card", "Japanese Government", "JPKIPKCS11.DLL"),
    ("LGWAN IC Card", "Japanese Government", "P11STD9.DLL"),
    ("LGWAN IC Card", "Japanese Government", "P11STD9A.DLL"),
    ("iKey 1000", "Rainbow Technologies", "K1PK112.DLL"),
    (
        "JPKI IC Card #2",
        "Japanese Government",
        "libmusclepkcs11.dll",
    ),
    ("SafeSign", "A.E.T.", "aetpkss1.dll"),
    ("LOCK STAR-PKI", "Logicaltech Co.,LTD", "LTPKCS11.dll"),
    ("ePass 2000", "Feitian Technologies", "ep2pk11.dll"),
    ("myuToken", "iCanal Inc.", "icardmodpk.dll"),
    ("Gemalto .NET", "Gemalto", "gtop11dotnet.dll"),
    ("Gemalto .NET 64bit", "Gemalto", "gtop11dotnet64.dll"),
    ("ePass 2003", "Feitian Technologies", "eps2003csp11.dll"),
    (
        "ePass 1000ND/2000/3000",
        "Feitian Technologies",
        "ngp11v211.dll",
    ),
    ("CryptoID", "Longmai Technology", "cryptoide_pkcs11.dll"),
    ("RuToken", "Aktiv Co.", "rtPKCS11.dll"),
];

/// Common modules on Linux, macOS and Windows besides the official list.
const COMMON: &[(&str, &str)] = &[
    ("OpenSC", "/usr/lib/x86_64-linux-gnu/opensc-pkcs11.so"),
    ("OpenSC", "/usr/lib/aarch64-linux-gnu/opensc-pkcs11.so"),
    ("OpenSC", "/usr/lib64/opensc-pkcs11.so"),
    ("OpenSC", "/usr/lib/opensc-pkcs11.so"),
    ("OpenSC", "/usr/local/lib/opensc-pkcs11.so"),
    ("OpenSC", "/Library/OpenSC/lib/opensc-pkcs11.so"),
    ("OpenSC", "/opt/homebrew/lib/opensc-pkcs11.so"),
    ("OpenSC", "C:\\Windows\\System32\\opensc-pkcs11.dll"),
    ("SoftHSM 2", "/usr/lib/softhsm/libsofthsm2.so"),
    (
        "SoftHSM 2",
        "/usr/lib/x86_64-linux-gnu/softhsm/libsofthsm2.so",
    ),
    ("SoftHSM 2", "/usr/lib64/pkcs11/libsofthsm2.so"),
    ("SoftHSM 2", "/usr/local/lib/softhsm/libsofthsm2.so"),
    ("SoftHSM 2", "/opt/homebrew/lib/softhsm/libsofthsm2.so"),
    (
        "p11-kit proxy",
        "/usr/lib/x86_64-linux-gnu/p11-kit-proxy.so",
    ),
];

/// The modules installed on this computer (those whose file exists).
pub fn installed_modules() -> Vec<Module> {
    let mut out = Vec::new();
    if cfg!(windows) {
        let sys = std::env::var_os("SystemRoot")
            .map(|r| PathBuf::from(r).join("System32"))
            .unwrap_or_else(|| PathBuf::from("C:\\Windows\\System32"));
        for (dev, vendor, dll) in OFFICIAL_WINDOWS {
            let p = sys.join(dll);
            if p.exists() {
                out.push(Module {
                    name: format!("{dev} ({vendor})"),
                    path: p,
                });
            }
        }
    }
    let same = |a: &Path, b: &Path| match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    };
    for (name, path) in COMMON {
        let p = Path::new(path);
        if p.exists() && !out.iter().any(|m| same(&m.path, p)) {
            out.push(Module {
                name: (*name).into(),
                path: p.into(),
            });
        }
    }
    out
}

/// A token in a module's slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub slot: u64,
    pub label: String,
    pub manufacturer: String,
    pub model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Certificate,
    PrivateKey,
    PublicKey,
    SecretKey,
    Data,
    Other,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Certificate => "Certificate",
            Kind::PrivateKey => "Private key",
            Kind::PublicKey => "Public key",
            Kind::SecretKey => "Secret key",
            Kind::Data => "Data",
            Kind::Other => "Other",
        }
    }
    fn class(self) -> Option<ObjectClass> {
        Some(match self {
            Kind::Certificate => ObjectClass::CERTIFICATE,
            Kind::PrivateKey => ObjectClass::PRIVATE_KEY,
            Kind::PublicKey => ObjectClass::PUBLIC_KEY,
            Kind::SecretKey => ObjectClass::SECRET_KEY,
            Kind::Data => ObjectClass::DATA,
            Kind::Other => return None,
        })
    }
}

/// An object stored on the token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Object {
    pub name: String,
    pub kind: Kind,
    pub private: bool,
}

fn err(what: &str, e: impl std::fmt::Display) -> String {
    format!("{what}: {e}")
}

/// A short message for the PIN errors a person can act on.
fn pin_err(what: &str, e: cryptoki::error::Error) -> String {
    use cryptoki::error::{Error, RvError};
    match &e {
        Error::Pkcs11(RvError::PinIncorrect, _) => "The PIN is incorrect.".into(),
        Error::Pkcs11(RvError::PinLocked, _) => {
            "The PIN is locked after too many wrong tries. Unlock it with the card's own tools."
                .into()
        }
        Error::Pkcs11(RvError::PinLenRange, _) => "The PIN is too short or too long.".into(),
        Error::Pkcs11(RvError::PinInvalid, _) => "The PIN has characters the card refuses.".into(),
        Error::Pkcs11(RvError::PinExpired, _) => "The PIN has expired.".into(),
        _ => err(what, e),
    }
}

/// An open, initialized PKCS#11 module.
pub struct Card {
    ctx: Pkcs11,
}

impl Card {
    pub fn open(module: &Path) -> Result<Card, String> {
        let ctx = Pkcs11::new(module).map_err(|e| err("Could not load the module", e))?;
        ctx.initialize(CInitializeArgs::new(CInitializeFlags::OS_LOCKING_OK))
            .map_err(|e| err("The module did not start", e))?;
        Ok(Card { ctx })
    }

    pub fn tokens(&self) -> Result<Vec<Token>, String> {
        let slots = self
            .ctx
            .get_slots_with_token()
            .map_err(|e| err("Could not list the card readers", e))?;
        Ok(slots
            .into_iter()
            .filter_map(|s| {
                let t = self.ctx.get_token_info(s).ok()?;
                // An empty slot that has never been set up holds nothing.
                if !t.token_initialized() {
                    return None;
                }
                Some(Token {
                    slot: s.id(),
                    label: t.label().trim().into(),
                    manufacturer: t.manufacturer_id().trim().into(),
                    model: t.model().trim().into(),
                })
            })
            .collect())
    }

    fn slot(&self, id: u64) -> Result<Slot, String> {
        self.ctx
            .get_slots_with_token()
            .map_err(|e| err("Could not list the card readers", e))?
            .into_iter()
            .find(|s| s.id() == id)
            .ok_or_else(|| "The card is no longer there.".to_string())
    }

    /// A session logged in with `pin`.
    pub fn login(&self, slot: u64, pin: &str) -> Result<Session, String> {
        let s = self
            .ctx
            .open_rw_session(self.slot(slot)?)
            .map_err(|e| err("Could not open the card", e))?;
        s.login(UserType::User, Some(&AuthPin::from(pin.to_string())))
            .map_err(|e| pin_err("The PIN was not accepted", e))?;
        Ok(s)
    }
}

fn kind_of(c: &ObjectClass) -> Kind {
    match *c {
        ObjectClass::CERTIFICATE => Kind::Certificate,
        ObjectClass::PRIVATE_KEY => Kind::PrivateKey,
        ObjectClass::PUBLIC_KEY => Kind::PublicKey,
        ObjectClass::SECRET_KEY => Kind::SecretKey,
        ObjectClass::DATA => Kind::Data,
        _ => Kind::Other,
    }
}

/// Every object on the card, sorted by name.
pub fn list(s: &Session) -> Result<Vec<Object>, String> {
    let handles = s
        .find_objects(&[])
        .map_err(|e| err("Could not read the card", e))?;
    let mut out = Vec::new();
    for h in handles {
        let attrs = s
            .get_attributes(
                h,
                &[
                    AttributeType::Class,
                    AttributeType::Label,
                    AttributeType::Private,
                ],
            )
            .map_err(|e| err("Could not read the card", e))?;
        let mut o = Object {
            name: String::new(),
            kind: Kind::Other,
            private: false,
        };
        for a in attrs {
            match a {
                Attribute::Class(c) => o.kind = kind_of(&c),
                Attribute::Label(l) => o.name = String::from_utf8_lossy(&l).into_owned(),
                Attribute::Private(p) => o.private = p,
                _ => {}
            }
        }
        out.push(o);
    }
    out.sort_by(|a, b| {
        (a.name.to_lowercase(), a.kind as u8).cmp(&(b.name.to_lowercase(), b.kind as u8))
    });
    Ok(out)
}

fn find(
    s: &Session,
    name: &str,
    kind: Kind,
) -> Result<Vec<cryptoki::object::ObjectHandle>, String> {
    let mut t = vec![Attribute::Label(name.as_bytes().to_vec())];
    if let Some(c) = kind.class() {
        t.push(Attribute::Class(c));
    }
    s.find_objects(&t)
        .map_err(|e| err("Could not read the card", e))
}

/// Stores a certificate (DER or PEM) under `name`, replacing one of that name.
pub fn write_cert(s: &Session, name: &str, cert: &[u8]) -> Result<(), String> {
    let der = crate::certgen::cert_der(cert)?;
    let (_, c) = x509_parser::parse_x509_certificate(&der)
        .map_err(|_| "The file is not a certificate.".to_string())?;
    let subject = c.subject().as_raw().to_vec();
    let issuer = c.issuer().as_raw().to_vec();
    let serial = c.raw_serial().to_vec();
    delete(s, name, Kind::Certificate)?;
    s.create_object(&[
        Attribute::Class(ObjectClass::CERTIFICATE),
        Attribute::CertificateType(CertificateType::X_509),
        Attribute::Token(true),
        Attribute::Private(false),
        Attribute::Label(name.as_bytes().to_vec()),
        Attribute::Id(name.as_bytes().to_vec()),
        Attribute::Subject(subject),
        Attribute::Issuer(issuer),
        Attribute::SerialNumber(serial),
        Attribute::Value(der),
    ])
    .map_err(|e| err("Could not write the certificate", e))?;
    Ok(())
}

/// Stores an RSA private key (PEM or DER, PKCS#8 or PKCS#1) under `name`,
/// replacing one of that name. It cannot be read back from the card.
pub fn write_key(s: &Session, name: &str, key: &[u8]) -> Result<(), String> {
    use rsa::traits::{PrivateKeyParts, PublicKeyParts};
    let der = crate::certgen::key_der(key)?;
    let k = {
        use rsa::pkcs1::DecodeRsaPrivateKey;
        use rsa::pkcs8::DecodePrivateKey;
        rsa::RsaPrivateKey::from_pkcs8_der(&der)
            .or_else(|_| rsa::RsaPrivateKey::from_pkcs1_der(&der))
            .map_err(|_| "Only RSA private keys can be written to a card.".to_string())?
    };
    let mut k = k;
    k.precompute().map_err(|e| err("The key is not valid", e))?;
    let primes = k.primes();
    if primes.len() != 2 {
        return Err("The key has more than two primes, which cards do not take.".into());
    }
    let b = |n: &rsa::BigUint| n.to_bytes_be();
    let dp = k.dp().ok_or("The key is not valid.")?;
    let dq = k.dq().ok_or("The key is not valid.")?;
    let qinv = k.crt_coefficient().ok_or("The key is not valid.")?;
    delete(s, name, Kind::PrivateKey)?;
    s.create_object(&[
        Attribute::Class(ObjectClass::PRIVATE_KEY),
        Attribute::KeyType(KeyType::RSA),
        Attribute::Token(true),
        Attribute::Private(true),
        Attribute::Sensitive(true),
        Attribute::Sign(true),
        Attribute::Decrypt(true),
        Attribute::Label(name.as_bytes().to_vec()),
        Attribute::Id(name.as_bytes().to_vec()),
        Attribute::Modulus(b(k.n())),
        Attribute::PublicExponent(b(k.e())),
        Attribute::PrivateExponent(b(k.d())),
        Attribute::Prime1(b(&primes[0])),
        Attribute::Prime2(b(&primes[1])),
        Attribute::Exponent1(b(dp)),
        Attribute::Exponent2(b(dq)),
        Attribute::Coefficient(qinv.to_bytes_be()),
    ])
    .map_err(|e| err("Could not write the private key", e))?;
    Ok(())
}

/// The DER certificate stored under `name`.
pub fn read_cert(s: &Session, name: &str) -> Result<Vec<u8>, String> {
    let h = *find(s, name, Kind::Certificate)?
        .first()
        .ok_or_else(|| format!("There is no certificate named \"{name}\"."))?;
    for a in s
        .get_attributes(h, &[AttributeType::Value])
        .map_err(|e| err("Could not read the certificate", e))?
    {
        if let Attribute::Value(v) = a {
            return Ok(v);
        }
    }
    Err("Could not read the certificate.".into())
}

/// Deletes every object named `name` of `kind`.
pub fn delete(s: &Session, name: &str, kind: Kind) -> Result<(), String> {
    for h in find(s, name, kind)? {
        s.destroy_object(h)
            .map_err(|e| err("Could not delete", e))?;
    }
    Ok(())
}

pub fn change_pin(s: &Session, old: &str, new: &str) -> Result<(), String> {
    if new.is_empty() {
        return Err("Enter the new PIN.".into());
    }
    s.set_pin(
        &AuthPin::from(old.to_string()),
        &AuthPin::from(new.to_string()),
    )
    .map_err(|e| pin_err("The PIN was not changed", e))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOFTHSM: &str = "/usr/lib/softhsm/libsofthsm2.so";

    /// A fresh SoftHSM token, or `None` when SoftHSM is not installed.
    fn token() -> Option<(tempfile::TempDir, u64)> {
        if !Path::new(SOFTHSM).exists() {
            eprintln!("SoftHSM not installed; skipping");
            return None;
        }
        let dir = tempfile::tempdir().unwrap();
        let conf = dir.path().join("softhsm2.conf");
        std::fs::create_dir(dir.path().join("tokens")).unwrap();
        std::fs::write(
            &conf,
            format!(
                "directories.tokendir = {}\n",
                dir.path().join("tokens").display()
            ),
        )
        .unwrap();
        // SAFETY: tests touching the environment run in this one test only.
        unsafe { std::env::set_var("SOFTHSM2_CONF", &conf) };
        let out = std::process::Command::new("softhsm2-util")
            .args([
                "--init-token",
                "--free",
                "--label",
                "test",
                "--pin",
                "1234",
                "--so-pin",
                "5678",
            ])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let card = Card::open(Path::new(SOFTHSM)).unwrap();
        let slot = card
            .tokens()
            .unwrap()
            .iter()
            .find(|t| t.label == "test")?
            .slot;
        Some((dir, slot))
    }

    #[test]
    fn a_card_keeps_certificates_and_keys() {
        let Some((_dir, slot)) = token() else { return };
        let card = Card::open(Path::new(SOFTHSM)).unwrap();
        let t = card.tokens().unwrap();
        assert!(t.iter().any(|t| t.label == "test" && t.slot == slot));
        assert_eq!(
            card.login(slot, "0000").err().as_deref(),
            Some("The PIN is incorrect."),
            "a wrong PIN is refused plainly"
        );
        assert_eq!(
            card.tokens().unwrap().len(),
            1,
            "the free slot is not offered"
        );
        let s = card.login(slot, "1234").unwrap();

        let g = crate::certgen::generate(&crate::certgen::Request {
            common_name: "card".into(),
            days: 30,
            bits: 2048,
            ..Default::default()
        })
        .unwrap();
        write_cert(&s, "vpn", g.cert_pem().as_bytes()).unwrap();
        write_key(&s, "vpn", g.key_pem().as_bytes()).unwrap();
        // Writing again replaces, as the official manager does.
        write_cert(&s, "vpn", &g.cert_der).unwrap();
        let objs = list(&s).unwrap();
        assert_eq!(
            objs.iter()
                .map(|o| (o.name.as_str(), o.kind))
                .collect::<Vec<_>>(),
            [("vpn", Kind::Certificate), ("vpn", Kind::PrivateKey)]
        );
        assert!(objs[1].private);
        assert_eq!(read_cert(&s, "vpn").unwrap(), g.cert_der);
        assert!(read_cert(&s, "nothing").is_err());

        delete(&s, "vpn", Kind::PrivateKey).unwrap();
        assert_eq!(list(&s).unwrap().len(), 1);

        change_pin(&s, "1234", "4321").unwrap();
        drop(s);
        assert!(card.login(slot, "1234").is_err());
        card.login(slot, "4321").unwrap();
    }

    #[test]
    fn known_modules_are_listed_by_name() {
        for m in installed_modules() {
            assert!(m.path.exists() && !m.name.is_empty());
        }
        assert_eq!(OFFICIAL_WINDOWS.len(), 23);
    }
}
