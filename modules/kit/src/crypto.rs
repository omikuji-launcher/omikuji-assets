//! Hashing and AES that publisher apis keep asking for.
//!
//! Turn on the `crypto` feature of the kit to use it.

use aes::Aes192;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockDecryptMut, BlockEncryptMut, KeyIvInit};
use md5::{Digest, Md5};
use omikuji_module::anyhow::{Context, Result, anyhow};

use crate::hex;

/// The md5 of the bytes as lowercase hex.
pub fn md5_hex(bytes: impl AsRef<[u8]>) -> String {
    hex::encode(&Md5::digest(bytes))
}

/// Decodes base64 text and decrypts it with AES-192 in CBC mode and PKCS#7 padding.
pub fn aes192_cbc_decrypt_b64(key: &[u8; 24], iv: &[u8; 16], text: &[u8]) -> Result<Vec<u8>> {
    let cipher = STANDARD.decode(text).context("not base64")?;
    cbc::Decryptor::<Aes192>::new(key.into(), iv.into())
        .decrypt_padded_vec_mut::<Pkcs7>(&cipher)
        .map_err(|_| anyhow!("bad padding"))
}

/// Encrypts the bytes with AES-192 in CBC mode and PKCS#7 padding and returns base64 text.
pub fn aes192_cbc_encrypt_b64(key: &[u8; 24], iv: &[u8; 16], plain: &[u8]) -> String {
    let cipher =
        cbc::Encryptor::<Aes192>::new(key.into(), iv.into()).encrypt_padded_vec_mut::<Pkcs7>(plain);
    STANDARD.encode(cipher)
}
