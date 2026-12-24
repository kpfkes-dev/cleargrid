use std::io::{Cursor, Write};

use aes::Aes256;
use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use cbc::cipher::{block_padding::NoPadding, BlockEncryptMut, KeyIvInit};
use sha2::{Digest, Sha512};
use xlsx_io::{decrypt_agile_xlsx, derive_agile_key, segment_iv};

type Aes256CbcEnc = cbc::Encryptor<Aes256>;

fn aes256_cbc_encrypt(key: &[u8], iv: &[u8], plain: &[u8]) -> Vec<u8> {
    let padded_len = (plain.len() + 15) / 16 * 16;
    let mut buf = vec![0u8; padded_len];
    buf[..plain.len()].copy_from_slice(plain);
    let enc = Aes256CbcEnc::new_from_slices(key, iv).unwrap();
    enc.encrypt_padded_mut::<NoPadding>(&mut buf, padded_len).unwrap();
    buf
}

fn build_synthetic_agile_cfb(payload: &[u8], password: &str) -> Vec<u8> {
    let key_data_salt: [u8; 16] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    let pw_salt: [u8; 16] = [16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1];
    let spin_count = 100u32;
    let pkg_key: [u8; 32] = [0x42; 32];
    let vhi: [u8; 16] = [0xAB; 16];
    let vhv = Sha512::digest(vhi);

    let k_vhi = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0xFE, 0xA7, 0xD2, 0x76, 0x3B, 0x4B, 0x9E, 0x79],
        32,
    );
    let k_vhv = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0xD7, 0xAA, 0x0F, 0x6D, 0x30, 0x61, 0x34, 0x4E],
        32,
    );
    let k_kv = derive_agile_key(
        password,
        &pw_salt,
        spin_count,
        &[0x14, 0x6E, 0x0B, 0xE7, 0xAB, 0xAC, 0xD0, 0xD6],
        32,
    );

    let enc_vhi = aes256_cbc_encrypt(&k_vhi, &pw_salt, &vhi);
    let enc_vhv = aes256_cbc_encrypt(&k_vhv, &pw_salt, &vhv);
    let enc_kv = aes256_cbc_encrypt(&k_kv, &pw_salt, &pkg_key);

    let xml = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<encryption xmlns="http://schemas.microsoft.com/office/2006/encryption" xmlns:p="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
  <keyData saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{kd_salt}"/>
  <keyEncryptors>
    <keyEncryptor uri="http://schemas.microsoft.com/office/2006/keyEncryptor/password">
      <p:encryptedKey spinCount="{spin}" saltSize="16" blockSize="16" keyBits="256" hashSize="64" cipherAlgorithm="AES" cipherChaining="ChainingModeCBC" hashAlgorithm="SHA512" saltValue="{pw_s}" encryptedVerifierHashInput="{vhi}" encryptedVerifierHashValue="{vhv}" encryptedKeyValue="{kv}"/>
    </keyEncryptor>
  </keyEncryptors>
</encryption>"#,
        kd_salt = B64.encode(key_data_salt),
        spin = spin_count,
        pw_s = B64.encode(pw_salt),
        vhi = B64.encode(enc_vhi),
        vhv = B64.encode(enc_vhv),
        kv = B64.encode(enc_kv),
    );

    let mut enc_info = Vec::new();
    enc_info.extend_from_slice(&4u16.to_le_bytes()); // major = 4 (Agile)
    enc_info.extend_from_slice(&4u16.to_le_bytes()); // minor = 4 (Agile)
    enc_info.extend_from_slice(&0x40u32.to_le_bytes()); // flags = fAgile
    enc_info.extend_from_slice(xml.as_bytes());

    let mut enc_pkg = Vec::new();
    enc_pkg.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    for (seg_idx, chunk) in payload.chunks(4096).enumerate() {
        let iv = segment_iv(&key_data_salt, seg_idx as u32, 16);
        let c = aes256_cbc_encrypt(&pkg_key, &iv, chunk);
        enc_pkg.extend_from_slice(&c);
    }

    let mut cursor = Cursor::new(Vec::new());
    {
        let mut comp = cfb::CompoundFile::create(&mut cursor).unwrap();
        let mut s1 = comp.create_stream("/EncryptionInfo").unwrap();
        s1.write_all(&enc_info).unwrap();
        drop(s1);
        let mut s2 = comp.create_stream("/EncryptedPackage").unwrap();
        s2.write_all(&enc_pkg).unwrap();
        drop(s2);
        comp.flush().unwrap();
    }
    cursor.into_inner()
}

#[test]
fn agile_aes256_decrypt_round_trip_and_multi_segment() {
    // Multi-segment payload (> 4096 bytes) to exercise per-segment IV derivation.
    let mut payload = Vec::with_capacity(5000);
    payload.extend_from_slice(b"PK\x03\x04");
    for i in 0..4996u32 {
        payload.push((i % 251) as u8);
    }

    let cfb_bytes = build_synthetic_agile_cfb(&payload, "ClearGrid!2026");

    let decrypted = decrypt_agile_xlsx(&cfb_bytes, "ClearGrid!2026").unwrap();
    assert_eq!(decrypted, payload);

    // Wrong password must fail cleanly.
    let err = decrypt_agile_xlsx(&cfb_bytes, "WrongPassword").unwrap_err();
    assert!(format!("{err:?}").contains("invalid password"));

    // Invalid CFB container must fail cleanly.
    assert!(decrypt_agile_xlsx(b"not a cfb", "pw").is_err());
}
