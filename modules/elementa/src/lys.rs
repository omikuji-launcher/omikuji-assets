use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, Mac};
use kit::crypto::{aes192_cbc_decrypt_b64, aes192_cbc_encrypt_b64};
use kit::hex;
use omikuji_module::anyhow::{Context, Result, anyhow, bail};
use omikuji_module::{random_bytes, unix_time};
use p256::ecdh::diffie_hellman;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use sha2::{Digest, Sha256};

const AES_KEY: &[u8; 24] = b"vs0U9Jo1Iz3TpEfnTORHm7Eh";
const AES_IV: &[u8; 16] = b"1aORFg5tC2AT5MBM";
const SPKI_PREFIX: [u8; 26] = [
    0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a,
    0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00,
];

pub fn random_hex(len: usize) -> String {
    hex::encode(&random_bytes(len))
}

pub fn random_uuid() -> String {
    let mut b = random_bytes(16);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = hex::encode(&b);
    format!(
        "{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}

pub struct Session {
    service: String,
    key: [u8; 32],
    client_pub: String,
}

pub struct Sealed {
    pub headers: Vec<(&'static str, String)>,
    pub body: String,
}

impl Session {
    pub fn new(service: &str, server_pub_b64: &str) -> Result<Self> {
        let der = STANDARD
            .decode(server_pub_b64)
            .context("server key is not base64")?;
        let point = der.get(der.len().saturating_sub(65)..).unwrap_or_default();
        let server = PublicKey::from_sec1_bytes(point).map_err(|_| anyhow!("bad server key"))?;
        let secret = loop {
            if let Ok(secret) = SecretKey::from_slice(&random_bytes(32)) {
                break secret;
            }
        };
        let shared = diffie_hellman(secret.to_nonzero_scalar(), server.as_affine());
        let client = secret.public_key().to_encoded_point(false);
        Ok(Self {
            service: service.to_string(),
            key: Sha256::digest(shared.raw_secret_bytes()).into(),
            client_pub: STANDARD.encode([&SPKI_PREFIX[..], client.as_bytes()].concat()),
        })
    }

    pub fn seal(&self, plain: &[u8]) -> Result<Sealed> {
        let nonce = random_bytes(12);
        let sealed = Aes256Gcm::new(&self.key.into())
            .encrypt(Nonce::from_slice(&nonce), plain)
            .map_err(|_| anyhow!("couldn't seal the request"))?;
        let blob = [nonce, sealed].concat();
        let timestamp = unix_time().to_string();
        let request_nonce = format!("{{{}}}", random_uuid());
        let message = format!(
            "{}\n{timestamp}\n{request_nonce}\n{}",
            self.service,
            hex::encode(&Sha256::digest(&blob))
        );
        let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(sign_key().as_bytes())?;
        mac.update(message.as_bytes());
        Ok(Sealed {
            headers: vec![
                ("Lys-Client-Pub", self.client_pub.clone()),
                ("Lys-Sign", hex::encode(&mac.finalize().into_bytes())),
                ("Lys-Timestamp", timestamp),
                ("Lys-Nonce", request_nonce),
                ("Lys-Service", self.service.clone()),
                ("lys-request-base64encoded", "true".to_string()),
            ],
            body: STANDARD.encode(blob),
        })
    }

    pub fn open(&self, data_b64: &str) -> Result<Vec<u8>> {
        let blob = STANDARD
            .decode(data_b64)
            .context("response is not base64")?;
        if blob.len() < 12 + 16 {
            bail!("response envelope is too short");
        }
        let (nonce, sealed) = blob.split_at(12);
        Aes256Gcm::new(&self.key.into())
            .decrypt(Nonce::from_slice(nonce), sealed)
            .map_err(|_| anyhow!("response failed its tag check"))
    }
}

pub fn sign_key() -> String {
    STANDARD.encode(AES_KEY)
}

pub fn decrypt_b64(cipher_b64: &str) -> Result<Vec<u8>> {
    aes192_cbc_decrypt_b64(AES_KEY, AES_IV, cipher_b64.as_bytes()).context("payload")
}

pub fn encrypt_b64(plain: &[u8]) -> String {
    aes192_cbc_encrypt_b64(AES_KEY, AES_IV, plain)
}
