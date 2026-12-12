//! The update check of the official manager: it asks SoftEther's update
//! service which build is current for the connected server's family, and
//! trusts that service only by the SHA-1 hashes of its certificates
//! (`UPDATE_SERVER_CERT_HASH` in Cedar/Protocol.h and DDNS.h).

use rustls::DigitallySignedStruct;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use sha1::{Digest, Sha1};
use std::sync::Arc;

pub const URL_GLOBAL: &str = "https://update-check.softether-network.net/update/update.aspx";

/// SHA-1 of the update service's certificates, as the official client pins them.
pub const CERT_SHA1: &[&str] = &[
    "78BF0499A99396907C9F49DD13571C81FE26E6F5",
    "439BAFA75A6EE5671FC9F9A02D34FF29881761A0",
    "EFAC5FA0CDD14E0F864EED58A73C35D7E33B62F3",
    "74DF99D4B1B5F0488A388B50D347D26013DC67A5",
    "6EBB39AFCA8C900635CFC11218CF293A612457E4",
    "05A9386C5E2B233F7BAB2479620EAAA2793709ED",
    "A811C64BB715351E36B6C1E022648D8BE0ACD128",
    "BD264DB3B0B1B3ABA0AF3074AA574ED1EF3B42D7",
    "9AB61D691536645DD55A8730FC6D2CDF33C8C73F",
];

/// A newer build than the one running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    /// Release date, `YYYY-MM-DD`.
    pub date: String,
    pub build: u32,
    pub version: String,
    /// Where to download it.
    pub url: String,
}

/// The first line of `text` for `family` whose build is newer than
/// `my_build`. Lines are `family yyyymmdd build version url`; `#` starts a
/// comment.
pub fn parse(text: &str, family: &str, my_build: u32) -> Option<Update> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .find_map(|l| {
            let t: Vec<&str> = l.split_whitespace().collect();
            if t.len() < 5 || !t[0].eq_ignore_ascii_case(family) {
                return None;
            }
            let d = t[1];
            if d.len() != 8 || !d.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let build: u32 = t[2].parse().ok().filter(|b| *b != 0)?;
            (build > my_build).then(|| Update {
                date: format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..]),
                build,
                version: t[3].into(),
                url: t[4].into(),
            })
        })
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// The request URL, with the parameters the official client sends.
pub fn check_url(base: &str, family: &str, software: &str, my_build: u32) -> String {
    format!(
        "{base}?family={}&software={}&mybuild={my_build}&lang=en",
        encode(family),
        encode(&software.to_lowercase())
    )
}

/// `vpnserver@<server>` or `vpnbridge@<server>`, the name the official
/// manager checks a connected server under.
pub fn server_software(bridge: bool, server_name: &str) -> String {
    let safe: String = server_name
        .trim()
        .chars()
        .map(|c| if "\\/:*?\"<>| ".contains(c) { '_' } else { c })
        .collect();
    let kind = if bridge { "vpnbridge" } else { "vpnserver" };
    format!("{kind}@{}", safe.to_lowercase())
}

/// The server's update family: the one it reports, else one known from its
/// product name.
pub fn family(reported: &str, product_name: &str) -> Option<String> {
    if !reported.trim().is_empty() {
        Some(reported.trim().into())
    } else if product_name.contains("PacketiX") {
        Some("PacketiX".into())
    } else if product_name.contains("UT-VPN") || product_name.contains("SoftEther") {
        Some("softether".into())
    } else {
        None
    }
}

/// Asks the update service at `base` whether a build newer than `my_build`
/// exists. Only a certificate whose SHA-1 is in `pins` is trusted.
pub async fn check(
    base: &str,
    pins: &[&str],
    family: &str,
    software: &str,
    my_build: u32,
    rt: &tokio::runtime::Handle,
) -> Result<Option<Update>, String> {
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let verifier = Arc::new(Sha1Pins {
        pins: pins.iter().map(|p| p.to_ascii_uppercase()).collect(),
        provider: provider.clone(),
    });
    let tls = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .dangerous()
        .with_custom_certificate_verifier(verifier)
        .with_no_client_auth();
    let timeout = std::time::Duration::from_secs(10);
    let http = reqwest::Client::builder()
        .use_preconfigured_tls(tls)
        .timeout(timeout)
        .connect_timeout(timeout)
        .build()
        .map_err(|e| e.to_string())?;
    let url = check_url(base, family, software, my_build);
    let family = family.to_string();
    rt.spawn(async move {
        let r = http.get(&url).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("the update service answered {}", r.status()));
        }
        let text = r.text().await.map_err(|e| e.to_string())?;
        Ok(parse(&text, &family, my_build))
    })
    .await
    .map_err(|e| e.to_string())?
}

fn sha1_hex(der: &[u8]) -> String {
    Sha1::digest(der)
        .iter()
        .map(|b| format!("{b:02X}"))
        .collect()
}

#[derive(Debug)]
struct Sha1Pins {
    pins: Vec<String>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for Sha1Pins {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let pinned = std::iter::once(end_entity)
            .chain(intermediates)
            .any(|c| self.pins.contains(&sha1_hex(c.as_ref())));
        if pinned {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General(
                "the update service's certificate is not the expected one".into(),
            ))
        }
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls12_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}
