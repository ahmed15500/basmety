//! Basmety v2.9.0 "pro" helpers — pure Rust, no external crates.
//!
//! Four independent pieces, all UI-free so the parent wires them in:
//! 1. Encrypted backup: SHA-256 + HMAC-SHA256 + PBKDF2-HMAC-SHA256
//!    (120k iterations) + ChaCha20 (RFC 8439), encrypt-then-MAC.
//!    Format: magic "BSMTBK1" | salt[16] | nonce[12] | ciphertext |
//!    HMAC tag[32]. The caller MUST supply a fresh random salt and
//!    nonce per backup (this module has no RNG) and a non-empty
//!    password; reusing a (salt, nonce) pair under one password
//!    reuses the ChaCha20 keystream.
//! 2. `sync_age` — Arabic «آخر مزامنة من …» label + staleness (>6h).
//! 3. `forecast` — end-of-period balance projection. Sign
//!    convention: positive balance = surplus (فائض/زيادة),
//!    negative = deficit (عجز). The label always says «توقع تقديري».
//! 4. `DraftQueue` — offline queue of request drafts, JSON
//!    round-trip through `crate::json::Value`, exact-match dedupe.

use crate::core::{fmt_count_ar, fmt_days_ar, fmt_minutes_ar, Date};
use crate::json::Value;
use crate::requests::RequestDraft;

// ==================================================================
// 1. Crypto primitives (SHA-256 / HMAC / PBKDF2 / ChaCha20)
// ==================================================================

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

#[derive(Clone)]
struct Sha256 {
    h: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

impl Sha256 {
    fn new() -> Sha256 {
        Sha256 {
            h: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(&mut self, block: &[u8]) {
        debug_assert_eq!(block.len(), 64);
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h) = (
            self.h[0], self.h[1], self.h[2], self.h[3],
            self.h[4], self.h[5], self.h[6], self.h[7],
        );
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        for (dst, v) in self.h.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *dst = dst.wrapping_add(v);
        }
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len = self.total_len.wrapping_add(data.len() as u64);
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                let block = self.buf;
                self.compress(&block);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            self.compress(&data[..64]);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_len = self.total_len.wrapping_mul(8);
        self.update(&[0x80]);
        while self.buf_len != 56 {
            self.update(&[0]);
        }
        // Feed the length without counting it into total_len again:
        // update() already ran, so push the 8 bytes through the buffer
        // manually via a raw tail (buf_len is exactly 56 here).
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        let block = self.buf;
        self.compress(&block);
        let mut out = [0u8; 32];
        for (i, word) in self.h.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }
}

/// SHA-256 digest of `data` (FIPS 180-4).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize()
}

/// HMAC with the ipad/opad blocks pre-absorbed, so PBKDF2's
/// 120k iterations under one password skip two of the four
/// compressions per round.
struct HmacSha256 {
    inner: Sha256,
    outer: Sha256,
}

impl HmacSha256 {
    fn new(key: &[u8]) -> HmacSha256 {
        let mut key_block = [0u8; 64];
        if key.len() > 64 {
            key_block[..32].copy_from_slice(&sha256(key));
        } else {
            key_block[..key.len()].copy_from_slice(key);
        }
        let mut ipad = [0u8; 64];
        let mut opad = [0u8; 64];
        for i in 0..64 {
            ipad[i] = key_block[i] ^ 0x36;
            opad[i] = key_block[i] ^ 0x5c;
        }
        let mut inner = Sha256::new();
        inner.update(&ipad);
        let mut outer = Sha256::new();
        outer.update(&opad);
        HmacSha256 { inner, outer }
    }

    fn mac_parts(&self, parts: &[&[u8]]) -> [u8; 32] {
        let mut inner = self.inner.clone();
        for part in parts {
            inner.update(part);
        }
        let inner_hash = inner.finalize();
        let mut outer = self.outer.clone();
        outer.update(&inner_hash);
        outer.finalize()
    }

    fn mac(&self, data: &[u8]) -> [u8; 32] {
        self.mac_parts(&[data])
    }
}

fn hmac_sha256_parts(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    HmacSha256::new(key).mac_parts(parts)
}

/// HMAC-SHA256 (RFC 2104) of `data` under `key`.
pub fn hmac_sha256(key: &[u8], data: &[u8]) -> [u8; 32] {
    hmac_sha256_parts(key, &[data])
}

/// PBKDF2-HMAC-SHA256 (RFC 2898). `iterations` below 1 is treated
/// as 1. Returns exactly `dk_len` bytes.
pub fn pbkdf2_hmac_sha256(
    password: &[u8],
    salt: &[u8],
    iterations: u32,
    dk_len: usize,
) -> Vec<u8> {
    let iterations = iterations.max(1);
    let prf = HmacSha256::new(password);
    let mut out = Vec::with_capacity(dk_len);
    let mut block_index: u32 = 1;
    while out.len() < dk_len {
        let mut u = prf.mac_parts(&[salt, &block_index.to_be_bytes()]);
        let mut t = u;
        for _ in 1..iterations {
            u = prf.mac(&u);
            for i in 0..32 {
                t[i] ^= u[i];
            }
        }
        let take = (dk_len - out.len()).min(32);
        out.extend_from_slice(&t[..take]);
        block_index += 1;
    }
    out
}

fn quarter_round(state: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize) {
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(16);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(12);
    state[a] = state[a].wrapping_add(state[b]);
    state[d] = (state[d] ^ state[a]).rotate_left(8);
    state[c] = state[c].wrapping_add(state[d]);
    state[b] = (state[b] ^ state[c]).rotate_left(7);
}

/// One 64-byte ChaCha20 keystream block (RFC 8439 §2.3).
pub fn chacha20_block(key: &[u8; 32], nonce: &[u8; 12], counter: u32) -> [u8; 64] {
    // "expand 32-byte k"
    let mut state: [u32; 16] = [
        0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574,
        0, 0, 0, 0, 0, 0, 0, 0, counter, 0, 0, 0,
    ];
    for i in 0..8 {
        state[4 + i] = u32::from_le_bytes([
            key[i * 4],
            key[i * 4 + 1],
            key[i * 4 + 2],
            key[i * 4 + 3],
        ]);
    }
    for i in 0..3 {
        state[13 + i] = u32::from_le_bytes([
            nonce[i * 4],
            nonce[i * 4 + 1],
            nonce[i * 4 + 2],
            nonce[i * 4 + 3],
        ]);
    }
    let initial = state;
    for _ in 0..10 {
        // column rounds
        quarter_round(&mut state, 0, 4, 8, 12);
        quarter_round(&mut state, 1, 5, 9, 13);
        quarter_round(&mut state, 2, 6, 10, 14);
        quarter_round(&mut state, 3, 7, 11, 15);
        // diagonal rounds
        quarter_round(&mut state, 0, 5, 10, 15);
        quarter_round(&mut state, 1, 6, 11, 12);
        quarter_round(&mut state, 2, 7, 8, 13);
        quarter_round(&mut state, 3, 4, 9, 14);
    }
    let mut out = [0u8; 64];
    for i in 0..16 {
        let word = state[i].wrapping_add(initial[i]);
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_le_bytes());
    }
    out
}

/// XOR `data` in place with the ChaCha20 keystream starting at
/// `initial_counter` (RFC 8439 §2.4). Encryption and decryption
/// are the same operation.
pub fn chacha20_xor(
    key: &[u8; 32],
    nonce: &[u8; 12],
    initial_counter: u32,
    data: &mut [u8],
) {
    let mut counter = initial_counter;
    for chunk in data.chunks_mut(64) {
        let keystream = chacha20_block(key, nonce, counter);
        for (byte, ks) in chunk.iter_mut().zip(keystream.iter()) {
            *byte ^= ks;
        }
        counter = counter.wrapping_add(1);
    }
}

// ------------------------------------------------------------------
// Encrypted backup (encrypt-then-MAC)
// ------------------------------------------------------------------

/// Backup file magic + format version. Changing the KDF iteration
/// count or layout requires a new magic — the count is not stored.
pub const BACKUP_MAGIC: &[u8; 7] = b"BSMTBK1";
pub const BACKUP_SALT_LEN: usize = 16;
pub const BACKUP_NONCE_LEN: usize = 12;
pub const BACKUP_TAG_LEN: usize = 32;
pub const BACKUP_PBKDF2_ITERATIONS: u32 = 120_000;
const BACKUP_HEADER_LEN: usize = 7 + BACKUP_SALT_LEN + BACKUP_NONCE_LEN; // 35

fn wipe(bytes: &mut [u8]) {
    // Best-effort: keep derived keys from lingering in freed stack.
    for b in bytes.iter_mut() {
        *b = 0;
    }
    std::hint::black_box(bytes);
}

/// Derive separate encryption/MAC keys from the password so the
/// ChaCha20 key and the HMAC key are never the same bytes.
fn backup_keys(password: &str, salt: &[u8; 16], iterations: u32) -> ([u8; 32], [u8; 32]) {
    let mut master = pbkdf2_hmac_sha256(password.as_bytes(), salt, iterations, 32);
    let enc_key = hmac_sha256(&master, b"BSMTBK1 enc");
    let mac_key = hmac_sha256(&master, b"BSMTBK1 mac");
    wipe(&mut master);
    (enc_key, mac_key)
}

fn backup_encrypt_iters(
    password: &str,
    plaintext: &[u8],
    salt: &[u8; 16],
    nonce: &[u8; 12],
    iterations: u32,
) -> Vec<u8> {
    let (mut enc_key, mut mac_key) = backup_keys(password, salt, iterations);
    let mut out = Vec::with_capacity(BACKUP_HEADER_LEN + plaintext.len() + BACKUP_TAG_LEN);
    out.extend_from_slice(BACKUP_MAGIC);
    out.extend_from_slice(salt);
    out.extend_from_slice(nonce);
    let ct_start = out.len();
    out.extend_from_slice(plaintext);
    chacha20_xor(&enc_key, nonce, 0, &mut out[ct_start..]);
    // Encrypt-then-MAC over header + ciphertext (salt/nonce/magic
    // are authenticated too, so tampering with any of them fails).
    let tag = hmac_sha256(&mac_key, &out);
    out.extend_from_slice(&tag);
    wipe(&mut enc_key);
    wipe(&mut mac_key);
    out
}

/// Encrypt a backup. `salt` and `nonce` MUST be fresh random bytes
/// for every backup (the caller owns randomness — no RNG here),
/// and `password` should be non-empty (the UI validates that).
/// Layout: "BSMTBK1" | salt[16] | nonce[12] | ciphertext | tag[32].
pub fn backup_encrypt(
    password: &str,
    plaintext: &[u8],
    salt: &[u8; 16],
    nonce: &[u8; 12],
) -> Vec<u8> {
    backup_encrypt_iters(password, plaintext, salt, nonce, BACKUP_PBKDF2_ITERATIONS)
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for i in 0..a.len() {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn backup_decrypt_iters(
    password: &str,
    bytes: &[u8],
    iterations: u32,
) -> Result<Vec<u8>, String> {
    if bytes.len() < BACKUP_HEADER_LEN + BACKUP_TAG_LEN {
        return Err("الملف ناقص أو تالف — ده مش ملف نسخة احتياطية كامل".to_string());
    }
    if &bytes[..7] != BACKUP_MAGIC.as_slice() {
        return Err("ده مش ملف نسخة احتياطية من بصمتي".to_string());
    }
    let mut salt = [0u8; 16];
    salt.copy_from_slice(&bytes[7..7 + BACKUP_SALT_LEN]);
    let mut nonce = [0u8; 12];
    nonce.copy_from_slice(&bytes[7 + BACKUP_SALT_LEN..BACKUP_HEADER_LEN]);
    let (body, tag) = bytes.split_at(bytes.len() - BACKUP_TAG_LEN);

    let (mut enc_key, mut mac_key) = backup_keys(password, &salt, iterations);
    let expected = hmac_sha256(&mac_key, body);
    let tag_ok = ct_eq(&expected, tag);
    wipe(&mut mac_key);
    if !tag_ok {
        wipe(&mut enc_key);
        // Wrong password and tampering are indistinguishable here —
        // say both, never decrypt unauthenticated bytes.
        return Err(
            "كلمة السر غلط، أو الملف اتعدّل/اتلف — ما قدرناش نفتح النسخة الاحتياطية"
                .to_string(),
        );
    }
    let mut plaintext = body[BACKUP_HEADER_LEN..].to_vec();
    chacha20_xor(&enc_key, &nonce, 0, &mut plaintext);
    wipe(&mut enc_key);
    Ok(plaintext)
}

/// Decrypt a backup made by [`backup_encrypt`]. Wrong password or
/// any tampering (magic/salt/nonce/ciphertext/tag) is rejected
/// with an Arabic error; nothing is returned unauthenticated.
pub fn backup_decrypt(password: &str, bytes: &[u8]) -> Result<Vec<u8>, String> {
    backup_decrypt_iters(password, bytes, BACKUP_PBKDF2_ITERATIONS)
}

// ------------------------------------------------------------------
// Base64 (RFC 4648, standard alphabet, padded)
// ------------------------------------------------------------------

const B64_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding, no line breaks.
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0] as u32,
            *chunk.get(1).unwrap_or(&0) as u32,
            *chunk.get(2).unwrap_or(&0) as u32,
        ];
        let n = (b[0] << 16) | (b[1] << 8) | b[2];
        out.push(B64_ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(B64_ALPHABET[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            B64_ALPHABET[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            B64_ALPHABET[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn b64_value(c: u8) -> Option<u32> {
    match c {
        b'A'..=b'Z' => Some((c - b'A') as u32),
        b'a'..=b'z' => Some((c - b'a') as u32 + 26),
        b'0'..=b'9' => Some((c - b'0') as u32 + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Decode base64. ASCII whitespace is ignored and missing final
/// padding is accepted (paste-friendly); anything else malformed
/// is an Arabic error.
pub fn base64_decode(text: &str) -> Result<Vec<u8>, String> {
    let err = || "النص مش base64 سليم — اتأكد إنك نسخته كامل".to_string();
    let cleaned: Vec<u8> = text
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if cleaned.is_empty() {
        return Ok(Vec::new());
    }
    // Padding only as a 1–2 char suffix completing a 4-char group.
    let pad = cleaned.iter().rev().take_while(|&&b| b == b'=').count();
    if pad > 2 || (pad > 0 && cleaned.len() % 4 != 0) {
        return Err(err());
    }
    let body = &cleaned[..cleaned.len() - pad];
    if body.contains(&b'=') || body.len() % 4 == 1 {
        return Err(err());
    }
    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 3);
    for chunk in body.chunks(4) {
        let mut vals = [0u32; 4];
        for (i, &c) in chunk.iter().enumerate() {
            vals[i] = b64_value(c).ok_or_else(err)?;
        }
        let n = (vals[0] << 18) | (vals[1] << 12) | (vals[2] << 6) | vals[3];
        out.push((n >> 16) as u8);
        if chunk.len() > 2 {
            out.push((n >> 8) as u8);
        }
        if chunk.len() > 3 {
            out.push(n as u8);
        }
    }
    // Reject non-canonical trailing bits (e.g. "Zh==" for "f"):
    // re-encoding must reproduce the body exactly.
    if base64_encode(&out).trim_end_matches('=') != std::str::from_utf8(body).unwrap_or("") {
        return Err(err());
    }
    Ok(out)
}

/// [`backup_encrypt`] as a base64 string (for share/clipboard/file).
pub fn backup_encrypt_base64(
    password: &str,
    plaintext: &[u8],
    salt: &[u8; 16],
    nonce: &[u8; 12],
) -> String {
    base64_encode(&backup_encrypt(password, plaintext, salt, nonce))
}

/// Inverse of [`backup_encrypt_base64`]; whitespace in the pasted
/// text is fine.
pub fn backup_decrypt_base64(password: &str, text: &str) -> Result<Vec<u8>, String> {
    let bytes = base64_decode(text)?;
    backup_decrypt(password, &bytes)
}

// ==================================================================
// 2. Sync age
// ==================================================================

/// Western digits → Arabic-Indic (٠١٢٣…) for pro labels, matching
/// «آخر مزامنة من ١٢ دقيقة». Plural agreement itself comes from
/// core's `fmt_count_ar` / `fmt_minutes_ar` / `fmt_days_ar`.
fn ar_digits(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '0'..='9' => char::from_u32(0x660 + (c as u32 - '0' as u32)).unwrap_or(c),
            c => c,
        })
        .collect()
}

fn ar_count(n: i64, forms: (&str, &str, &str, &str)) -> String {
    ar_digits(&fmt_count_ar(n, forms))
}

fn ar_minutes(m: i32) -> String {
    ar_digits(&fmt_minutes_ar(m))
}

/// Parse "yyyy-MM-dd HH:mm:ss" (T separator and missing seconds
/// also accepted, Arabic-Indic digits normalized). Returns the
/// date and seconds-of-day. Strict ranges; invalid → None.
fn parse_stamp(s: &str) -> Option<(Date, i64)> {
    let normalized: String = s
        .trim()
        .chars()
        .map(|c| match c {
            '\u{660}'..='\u{669}' => {
                char::from_digit(c as u32 - 0x660, 10).unwrap_or(c)
            }
            '\u{6F0}'..='\u{6F9}' => {
                char::from_digit(c as u32 - 0x6F0, 10).unwrap_or(c)
            }
            c => c,
        })
        .collect();
    let (date_part, time_part) = normalized.split_once([' ', 'T'])?;
    let date = Date::parse(date_part)?;
    let mut it = time_part.split(':');
    let h: i64 = it.next()?.parse().ok()?;
    let m: i64 = it.next()?.parse().ok()?;
    let sec: i64 = match it.next() {
        Some(s) => s.parse().ok()?,
        None => 0,
    };
    if it.next().is_some()
        || !(0..24).contains(&h)
        || !(0..60).contains(&m)
        || !(0..60).contains(&sec)
    {
        return None;
    }
    Some((date, h * 3600 + m * 60 + sec))
}

fn sync_age_label(age_minutes: i64) -> String {
    const MIN: (&str, &str, &str, &str) = ("دقيقة", "دقيقتين", "دقائق", "دقيقة");
    const HOUR: (&str, &str, &str, &str) = ("ساعة", "ساعتين", "ساعات", "ساعة");
    const DAY: (&str, &str, &str, &str) = ("يوم", "يومين", "أيام", "يوم");
    if age_minutes < 1 {
        return "آخر مزامنة دلوقتي".to_string();
    }
    if age_minutes < 60 {
        return format!("آخر مزامنة من {}", ar_count(age_minutes, MIN));
    }
    if age_minutes < 24 * 60 {
        let (h, rem) = (age_minutes / 60, age_minutes % 60);
        if rem == 0 {
            return format!("آخر مزامنة من {}", ar_count(h, HOUR));
        }
        return format!(
            "آخر مزامنة من {} و{}",
            ar_count(h, HOUR),
            ar_count(rem, MIN)
        );
    }
    format!("آخر مزامنة من {}", ar_count(age_minutes / (24 * 60), DAY))
}

/// How old the last successful sync is.
///
/// `last_sync_stamp` is "yyyy-MM-dd HH:mm:ss" ("" = never),
/// `today`/`now_minutes` are the caller's local date and
/// minutes-since-midnight (clamped to 0..=1439; seconds of "now"
/// are taken as :00, so the age floors to whole minutes).
///
/// Returns `(label_ar, stale, age_minutes)`:
/// - never/invalid stamp → («لسه ما اتزامنتش», true, None)
/// - otherwise label like «آخر مزامنة من ١٢ دقيقة» / «من ساعتين» /
///   «من ٣ أيام», `stale` when age > 6 hours, age in whole minutes.
/// - a future stamp (clock skew) clamps to age 0, «دلوقتي», fresh.
pub fn sync_age(
    last_sync_stamp: &str,
    today: Date,
    now_minutes: i32,
) -> (String, bool, Option<i64>) {
    let Some((date, secs_of_day)) = parse_stamp(last_sync_stamp) else {
        return ("لسه ما اتزامنتش".to_string(), true, None);
    };
    let now_secs = today.to_epoch_days() * 86_400 + now_minutes.clamp(0, 1439) as i64 * 60;
    let sync_secs = date.to_epoch_days() * 86_400 + secs_of_day;
    let age_minutes = ((now_secs - sync_secs) / 60).max(0);
    (
        sync_age_label(age_minutes),
        age_minutes > 6 * 60,
        Some(age_minutes),
    )
}

// ==================================================================
// 3. Month forecast
// ==================================================================

/// End-of-period balance projection. Sign convention: positive =
/// surplus (فائض), negative = deficit (عجز).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forecast {
    /// Projected balance at period end, minutes (signed).
    pub projected_balance_minutes: i32,
    /// Average daily delta so far, minutes/day (signed, truncated
    /// toward zero; 0 when no completed workdays).
    pub avg_daily_delta: i32,
    /// Remaining workdays used in the projection (clamped ≥ 0).
    pub remaining_workdays: i32,
    /// Arabic label, always marked «توقع تقديري».
    pub label_ar: String,
}

/// Project the period-end balance if the remaining workdays go
/// like the completed ones on average:
/// `avg = balance / completed` (0 if completed ≤ 0),
/// `projected = balance + avg * remaining` (remaining clamped ≥ 0).
pub fn forecast(
    current_balance_minutes: i32,
    completed_workdays: i32,
    remaining_workdays: i32,
) -> Forecast {
    let remaining = remaining_workdays.max(0);
    let avg = if completed_workdays > 0 {
        current_balance_minutes / completed_workdays
    } else {
        0
    };
    let projected = (current_balance_minutes as i64 + avg as i64 * remaining as i64)
        .clamp(i32::MIN as i64, i32::MAX as i64) as i32;

    let outcome = if projected > 0 {
        format!("فائض {}", ar_minutes(projected))
    } else if projected < 0 {
        format!("عجز {}", ar_minutes(projected.saturating_neg()))
    } else {
        "متوازن، من غير عجز ولا فائض".to_string()
    };
    let basis = if completed_workdays <= 0 {
        "لسه مفيش أيام مكتملة لحساب متوسط يومي".to_string()
    } else if avg > 0 {
        format!("بمتوسط {} زيادة في اليوم", ar_minutes(avg))
    } else if avg < 0 {
        format!("بمتوسط {} عجز في اليوم", ar_minutes(avg.saturating_neg()))
    } else {
        "بمتوسط صفر في اليوم".to_string()
    };
    let remaining_phrase = if remaining == 0 {
        "ومفيش أيام عمل فاضلة".to_string()
    } else {
        format!("وفاضل {} عمل", ar_digits(&fmt_days_ar(remaining as i64)))
    };
    let label_ar = format!(
        "توقع تقديري لنهاية الفترة: {outcome} ({basis}، {remaining_phrase})"
    );

    Forecast {
        projected_balance_minutes: projected,
        avg_daily_delta: avg,
        remaining_workdays: remaining,
        label_ar,
    }
}

// ==================================================================
// 4. Offline draft queue
// ==================================================================

/// Offline queue of request drafts waiting to be submitted.
/// Identity/dedupe is exact equality of every draft field
/// (whitespace included); order is insertion order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DraftQueue {
    pub drafts: Vec<RequestDraft>,
}

impl DraftQueue {
    pub fn new() -> DraftQueue {
        DraftQueue { drafts: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.drafts.len()
    }

    pub fn is_empty(&self) -> bool {
        self.drafts.is_empty()
    }

    /// Append a draft unless an identical one is already queued.
    /// Returns true when it was added, false when it was a duplicate.
    pub fn add(&mut self, draft: RequestDraft) -> bool {
        if self.drafts.contains(&draft) {
            return false;
        }
        self.drafts.push(draft);
        true
    }

    /// Remove and return the draft at `index`; None if out of range.
    pub fn remove(&mut self, index: usize) -> Option<RequestDraft> {
        if index < self.drafts.len() {
            Some(self.drafts.remove(index))
        } else {
            None
        }
    }

    /// Drop later exact duplicates, keeping first occurrences and
    /// order. Returns how many were removed. (`add` already
    /// prevents duplicates; this cleans queues built by pushing
    /// into `drafts` directly or loaded from older files.)
    pub fn dedupe(&mut self) -> usize {
        let before = self.drafts.len();
        let mut seen: Vec<RequestDraft> = Vec::with_capacity(before);
        self.drafts.retain(|d| {
            if seen.contains(d) {
                false
            } else {
                seen.push(d.clone());
                true
            }
        });
        before - self.drafts.len()
    }

    /// `{"version":1,"drafts":[…]}` — each draft via
    /// `RequestDraft::to_json`, which preserves every field
    /// (kind/type/attendance/date/dateTo/duration/location/reason).
    pub fn to_json(&self) -> Value {
        Value::obj(vec![
            ("version", Value::Num(1.0)),
            (
                "drafts",
                Value::Arr(self.drafts.iter().map(|d| d.to_json()).collect()),
            ),
        ])
    }

    /// Inverse of [`DraftQueue::to_json`]; a bare JSON array of
    /// drafts is also accepted. Entries that are not valid drafts
    /// (unknown kind, non-object) are skipped rather than losing
    /// the whole queue; the result is deduped. None only when the
    /// top-level shape is neither object-with-drafts nor array.
    pub fn from_json(v: &Value) -> Option<DraftQueue> {
        let items = match v {
            Value::Arr(a) => a,
            Value::Obj(_) => v.get("drafts")?.as_arr()?,
            _ => return None,
        };
        let mut queue = DraftQueue::new();
        for item in items {
            if let Some(draft) = RequestDraft::from_json(item) {
                queue.add(draft);
            }
        }
        Some(queue)
    }

    /// Compact JSON string form, for storing in a file.
    pub fn to_json_string(&self) -> String {
        self.to_json().to_string_compact()
    }

    /// Parse [`DraftQueue::to_json_string`] output; None on
    /// malformed JSON or wrong top-level shape.
    pub fn from_json_string(s: &str) -> Option<DraftQueue> {
        DraftQueue::from_json(&crate::json::parse(s)?)
    }
}

// ==================================================================
// Tests
// ==================================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::requests::RequestKind;

    fn hex(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }
    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn sha256_known_vectors() {
        assert_eq!(
            hex(&sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // 56-byte FIPS vector: padding spills into a second block.
        assert_eq!(
            hex(&sha256(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq")),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        // Streaming across block boundaries (1,000,000 × 'a').
        assert_eq!(
            hex(&sha256(&vec![b'a'; 1_000_000])),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn hmac_and_pbkdf2_known_vectors() {
        // RFC 4231 test cases 1 and 2.
        assert_eq!(
            hex(&hmac_sha256(&[0x0b; 20], b"Hi There")),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
        assert_eq!(
            hex(&hmac_sha256(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Key longer than the 64-byte block (RFC 4231 case 6 shape).
        assert_eq!(
            hex(&hmac_sha256(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
        // RFC 7914 PBKDF2-HMAC-SHA256 vectors.
        assert_eq!(
            hex(&pbkdf2_hmac_sha256(b"password", b"salt", 1, 32)),
            "120fb6cffcf8b32c43e7225256c4f837a86548c92ccc35480805987cb70be17b"
        );
        assert_eq!(
            hex(&pbkdf2_hmac_sha256(b"password", b"salt", 4096, 32)),
            "c5e478d59288c841aa530db6845c4c8d962893a001ce4e11a4963873aa98134a"
        );
        // dk_len beyond one block + zero iterations treated as 1.
        let long = pbkdf2_hmac_sha256(b"password", b"salt", 2, 64);
        assert_eq!(long.len(), 64);
        assert_ne!(&long[..32], &long[32..]);
        assert_eq!(
            pbkdf2_hmac_sha256(b"password", b"salt", 0, 32),
            pbkdf2_hmac_sha256(b"password", b"salt", 1, 32)
        );
    }

    #[test]
    fn chacha20_rfc8439_vectors() {
        // RFC 8439 §2.4.2 encryption example (114 bytes, counter 1).
        let mut key = [0u8; 32];
        for (i, b) in key.iter_mut().enumerate() {
            *b = i as u8;
        }
        let nonce: [u8; 12] = [0, 0, 0, 0, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        let plaintext = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let mut data = plaintext.to_vec();
        chacha20_xor(&key, &nonce, 1, &mut data);
        assert_eq!(
            hex(&data),
            "6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0b\
             f91b65c5524733ab8f593dabcd62b3571639d624e65152ab8f530c359f0861d\
             807ca0dbf500d6a6156a38e088a22b65e52bc514d16ccf806818ce91ab77937\
             365af90bbf74a35be6b40b8eedf2785e42874d"
                .replace(char::is_whitespace, "")
        );
        // Decryption is the same XOR.
        chacha20_xor(&key, &nonce, 1, &mut data);
        assert_eq!(data, plaintext);
        // RFC 8439 A.1 vector #1: zero key/nonce, counter 0.
        assert_eq!(
            hex(&chacha20_block(&[0u8; 32], &[0u8; 12], 0)),
            "76b8e0ada0f13d90405d6ae55386bd28bdd219b8a08ded1aa836efcc8b770dc7\
             da41597c5157488d7724e03fb8d84a376a43b8f41518a11cc387b669b2ee6586"
                .replace(char::is_whitespace, "")
        );
    }

    #[test]
    fn backup_roundtrip_full_strength() {
        let salt = [7u8; 16];
        let nonce = [9u8; 12];
        let plaintext = "بصمتي — نسخة احتياطية {\"days\":[]}".as_bytes();
        let blob = backup_encrypt("كلمة سر قوية 123", plaintext, &salt, &nonce);
        // Exact layout: magic | salt | nonce | ciphertext | tag.
        assert_eq!(&blob[..7], b"BSMTBK1");
        assert_eq!(&blob[7..23], &salt);
        assert_eq!(&blob[23..35], &nonce);
        assert_eq!(blob.len(), 35 + plaintext.len() + 32);
        assert_ne!(&blob[35..35 + plaintext.len()], plaintext);
        assert_eq!(
            backup_decrypt("كلمة سر قوية 123", &blob).unwrap(),
            plaintext
        );
        // Wrong password rejected with the Arabic error.
        let err = backup_decrypt("غلط", &blob).unwrap_err();
        assert!(err.contains("كلمة السر غلط"), "{err}");
        // Base64 flavour round-trips through whitespace too.
        let text = backup_encrypt_base64("pw", b"hello", &salt, &nonce);
        let spaced = format!("  {}\n", text);
        assert_eq!(backup_decrypt_base64("pw", &spaced).unwrap(), b"hello");
    }

    #[test]
    fn backup_tamper_and_garbage_rejected() {
        // Low iteration count via the private core: same format and
        // checks, fast. The public 120k path is covered above.
        let salt = [1u8; 16];
        let nonce = [2u8; 12];
        let blob = backup_encrypt_iters("pw", b"secret data", &salt, &nonce, 1_000);
        assert_eq!(
            backup_decrypt_iters("pw", &blob, 1_000).unwrap(),
            b"secret data"
        );
        // Flip one byte in each region: salt, nonce, ciphertext, tag.
        for pos in [10usize, 30, 40, blob.len() - 1] {
            let mut tampered = blob.clone();
            tampered[pos] ^= 0x01;
            let err = backup_decrypt_iters("pw", &tampered, 1_000).unwrap_err();
            assert!(err.contains("كلمة السر غلط"), "pos {pos}: {err}");
        }
        // Magic, truncation, emptiness, appended junk.
        let mut bad_magic = blob.clone();
        bad_magic[0] = b'X';
        assert!(backup_decrypt_iters("pw", &bad_magic, 1_000)
            .unwrap_err()
            .contains("مش ملف نسخة احتياطية"));
        assert!(backup_decrypt_iters("pw", &blob[..40], 1_000).is_err());
        assert!(backup_decrypt_iters("pw", &[], 1_000).is_err());
        let mut appended = blob.clone();
        appended.push(0);
        assert!(backup_decrypt_iters("pw", &appended, 1_000).is_err());
        // Empty plaintext is a valid backup.
        let empty = backup_encrypt_iters("pw", b"", &salt, &nonce, 1_000);
        assert_eq!(empty.len(), 35 + 32);
        assert_eq!(backup_decrypt_iters("pw", &empty, 1_000).unwrap(), b"");
        // Different salt or nonce → different bytes for same input.
        let other = backup_encrypt_iters("pw", b"secret data", &[3u8; 16], &nonce, 1_000);
        assert_ne!(blob, other);
    }

    #[test]
    fn base64_vectors_and_rejects() {
        for (raw, enc) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foo", "Zm9v"),
            ("foob", "Zm9vYg=="),
            ("fooba", "Zm9vYmE="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(base64_encode(raw.as_bytes()), enc);
            assert_eq!(base64_decode(enc).unwrap(), raw.as_bytes());
        }
        // Whitespace + missing padding tolerated; binary round-trip.
        assert_eq!(base64_decode(" Zm9v\nYmFy ").unwrap(), b"foobar");
        assert_eq!(base64_decode("Zg").unwrap(), b"f");
        let binary: Vec<u8> = (0u8..=255).collect();
        assert_eq!(base64_decode(&base64_encode(&binary)).unwrap(), binary);
        // Malformed: bad char, lone char, misplaced/excess padding,
        // non-canonical trailing bits.
        for bad in ["Zm9v!", "Z", "Z===", "Zg==Zg==", "Zh==", "Zm=v"] {
            assert!(base64_decode(bad).is_err(), "should reject {bad:?}");
        }
        assert_eq!(unhex("00ff"), vec![0, 255]); // helper sanity
    }

    fn d(y: i32, m: u32, day: u32) -> Date {
        Date::new(y, m, day).unwrap()
    }

    #[test]
    fn sync_age_cases() {
        let today = d(2026, 12, 22);
        let now = 14 * 60; // 14:00
        // Never / invalid.
        for stamp in ["", "  ", "مش تاريخ", "2026-13-01 10:00:00", "2026-12-22 25:00:00"] {
            assert_eq!(
                sync_age(stamp, today, now),
                ("لسه ما اتزامنتش".to_string(), true, None),
                "stamp {stamp:?}"
            );
        }
        // Just now / future clock skew clamps to fresh.
        assert_eq!(sync_age("2026-12-22 14:00:00", today, now).0, "آخر مزامنة دلوقتي");
        assert_eq!(
            sync_age("2026-12-22 15:30:00", today, now),
            ("آخر مزامنة دلوقتي".to_string(), false, Some(0))
        );
        // Minutes with Arabic plurals + Arabic-Indic digits.
        assert_eq!(sync_age("2026-12-22 13:59:00", today, now).0, "آخر مزامنة من دقيقة");
        assert_eq!(sync_age("2026-12-22 13:58:00", today, now).0, "آخر مزامنة من دقيقتين");
        assert_eq!(sync_age("2026-12-22 13:55:00", today, now).0, "آخر مزامنة من ٥ دقائق");
        assert_eq!(
            sync_age("2026-12-22 13:48:00", today, now),
            ("آخر مزامنة من ١٢ دقيقة".to_string(), false, Some(12))
        );
        // Seconds floor: 11m30s ago reads as 11 minutes.
        assert_eq!(sync_age("2026-12-22 13:48:30", today, now).2, Some(11));
        // Hours.
        assert_eq!(sync_age("2026-12-22 13:00:00", today, now).0, "آخر مزامنة من ساعة");
        assert_eq!(
            sync_age("2026-12-22 12:00:00", today, now),
            ("آخر مزامنة من ساعتين".to_string(), false, Some(120))
        );
        assert_eq!(sync_age("2026-12-22 12:30:00", today, now).0, "آخر مزامنة من ساعة و٣٠ دقيقة");
        assert_eq!(sync_age("2026-12-22 11:00:00", today, now).0, "آخر مزامنة من ٣ ساعات");
        // Stale boundary: exactly 6h fresh, 6h01 stale.
        assert_eq!(
            sync_age("2026-12-22 08:00:00", today, now),
            ("آخر مزامنة من ٦ ساعات".to_string(), false, Some(360))
        );
        assert_eq!(
            sync_age("2026-12-22 07:59:00", today, now),
            ("آخر مزامنة من ٦ ساعات ودقيقة".to_string(), true, Some(361))
        );
        // Days, across a month boundary.
        assert_eq!(sync_age("2026-12-21 14:00:00", today, now).0, "آخر مزامنة من يوم");
        assert_eq!(sync_age("2026-12-20 14:00:00", today, now).0, "آخر مزامنة من يومين");
        assert_eq!(
            sync_age("2026-12-19 14:00:00", today, now),
            ("آخر مزامنة من ٣ أيام".to_string(), true, Some(3 * 24 * 60))
        );
        assert_eq!(
            sync_age("2026-11-30 14:00:00", today, now).2,
            Some(22 * 24 * 60)
        );
    }

    #[test]
    fn forecast_cases() {
        // Surplus trend: +300 over 10 days, 10 remaining → +600.
        let f = forecast(300, 10, 10);
        assert_eq!(f.avg_daily_delta, 30);
        assert_eq!(f.projected_balance_minutes, 600);
        assert_eq!(f.remaining_workdays, 10);
        assert!(f.label_ar.contains("توقع تقديري"), "{}", f.label_ar);
        assert!(f.label_ar.contains("فائض ١٠ ساعات"), "{}", f.label_ar);
        assert!(f.label_ar.contains("٣٠ دقيقة زيادة"), "{}", f.label_ar);
        assert!(f.label_ar.contains("١٠ أيام عمل"), "{}", f.label_ar);
        // Deficit trend: −200 over 10 days, 5 remaining → −300.
        let f = forecast(-200, 10, 5);
        assert_eq!(f.avg_daily_delta, -20);
        assert_eq!(f.projected_balance_minutes, -300);
        assert!(f.label_ar.contains("عجز ٥ ساعات"), "{}", f.label_ar);
        assert!(f.label_ar.contains("٢٠ دقيقة عجز"), "{}", f.label_ar);
        // Truncation toward zero: −100/3 = −33, projected −100−66.
        let f = forecast(-100, 3, 2);
        assert_eq!(f.avg_daily_delta, -33);
        assert_eq!(f.projected_balance_minutes, -166);
        // No completed days: avg 0, projection = current balance,
        // label admits there is no basis yet.
        let f = forecast(-90, 0, 12);
        assert_eq!(f.avg_daily_delta, 0);
        assert_eq!(f.projected_balance_minutes, -90);
        assert!(f.label_ar.contains("لسه مفيش أيام مكتملة"), "{}", f.label_ar);
        assert!(f.label_ar.contains("عجز ساعة و٣٠ دقيقة"), "{}", f.label_ar);
        // No remaining days / negative remaining clamped.
        let f = forecast(120, 8, 0);
        assert_eq!(f.projected_balance_minutes, 120);
        assert!(f.label_ar.contains("مفيش أيام عمل فاضلة"), "{}", f.label_ar);
        assert_eq!(forecast(120, 8, -3).remaining_workdays, 0);
        // Balanced projection.
        let f = forecast(0, 10, 10);
        assert_eq!(f.projected_balance_minutes, 0);
        assert!(f.label_ar.contains("متوازن"), "{}", f.label_ar);
        assert!(f.label_ar.contains("بمتوسط صفر"), "{}", f.label_ar);
    }

    fn sample_drafts() -> Vec<RequestDraft> {
        let mut trip = RequestDraft::new(RequestKind::BusinessTrip, d(2026, 12, 22));
        trip.attendance = "بصمة دخول".to_string();
        trip.duration = "2.5".to_string();
        trip.location = "مزرعة سيكم".to_string();
        let mut leave = RequestDraft::new(RequestKind::Leave, d(2026, 12, 22));
        leave.type_text = "Emergency Leave 6".to_string();
        leave.date = "2026-12-28".to_string();
        leave.date_to = "2026-12-29".to_string();
        leave.reason = "ظرف عائلي".to_string();
        let mut time_off = RequestDraft::new(RequestKind::TimeOff, d(2026, 12, 22));
        time_off.attendance = "بصمة خروج".to_string();
        time_off.reason = "مشوار".to_string();
        vec![trip, leave, time_off]
    }

    #[test]
    fn draft_queue_roundtrip_and_dedupe() {
        let drafts = sample_drafts();
        let mut q = DraftQueue::new();
        assert!(q.is_empty());
        for draft in &drafts {
            assert!(q.add(draft.clone()));
        }
        assert_eq!(q.len(), 3);
        // Identical draft refused; a changed field is a new draft.
        assert!(!q.add(drafts[0].clone()));
        let mut changed = drafts[0].clone();
        changed.location = "مكان تاني".to_string();
        assert!(q.add(changed));
        assert_eq!(q.len(), 4);
        assert!(q.remove(3).is_some());
        assert!(q.remove(99).is_none());

        // JSON round-trip preserves every field of every kind.
        let back = DraftQueue::from_json(&q.to_json()).unwrap();
        assert_eq!(back, q);
        let back_str = DraftQueue::from_json_string(&q.to_json_string()).unwrap();
        assert_eq!(back_str, q);
        assert_eq!(back.drafts[1].date_to, "2026-12-29");
        assert_eq!(back.drafts[0].duration, "2.5");
        assert_eq!(back.drafts[2].kind, RequestKind::TimeOff);

        // Bare-array shape accepted; invalid entries skipped;
        // duplicates in the file deduped on load.
        let arr = Value::Arr(vec![
            drafts[0].to_json(),
            drafts[0].to_json(),
            Value::obj(vec![("kind", Value::Str("nope".to_string()))]),
            Value::Num(5.0),
            drafts[1].to_json(),
        ]);
        let loaded = DraftQueue::from_json(&arr).unwrap();
        assert_eq!(loaded.drafts, vec![drafts[0].clone(), drafts[1].clone()]);
        // Wrong top-level shapes → None, never a panic.
        assert!(DraftQueue::from_json(&Value::Num(1.0)).is_none());
        assert!(DraftQueue::from_json(&Value::obj(vec![])).is_none());
        assert!(DraftQueue::from_json_string("{not json").is_none());
        assert_eq!(DraftQueue::from_json_string("[]").unwrap().len(), 0);

        // dedupe() cleans a queue built by direct pushes.
        let mut messy = DraftQueue {
            drafts: vec![
                drafts[0].clone(),
                drafts[1].clone(),
                drafts[0].clone(),
                drafts[0].clone(),
                drafts[2].clone(),
            ],
        };
        assert_eq!(messy.dedupe(), 2);
        assert_eq!(messy.drafts, drafts);
        assert_eq!(messy.dedupe(), 0);
    }
}
