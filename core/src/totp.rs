//! Six-digit codes from an authenticator app (RFC 6238).
use crate::util::random_bytes;
use qrcodegen::{QrCode, QrCodeEcc};
use sha1::{Digest, Sha1};

const ABC: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
pub fn new_secret() -> String { random_bytes::<32>().iter().map(|b| ABC[*b as usize % 32] as char).collect() }

fn unbase32(s: &str) -> Vec<u8> {
    let (mut out, mut acc, mut bits) = (vec![], 0u32, 0);
    for v in s.bytes().filter_map(|b| ABC.iter().position(|x| *x == b)) {
        acc = acc << 5 | v as u32;
        bits += 5;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1 }
    }
    out
}

fn hmac(key: &[u8], msg: &[u8]) -> [u8; 20] {
    let mut k = [0u8; 64];
    k[..key.len().min(64)].copy_from_slice(&key[..key.len().min(64)]);
    let inner = Sha1::new().chain_update(k.map(|b| b ^ 0x36)).chain_update(msg).finalize();
    Sha1::new().chain_update(k.map(|b| b ^ 0x5c)).chain_update(inner).finalize().into()
}

fn code(secret: &str, step: i64) -> String {
    let h = hmac(&unbase32(secret), &step.to_be_bytes());
    let o = (h[19] & 15) as usize;
    format!("{:06}", (u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]) & 0x7fff_ffff) % 1_000_000)
}

/// Gives back the step the code belongs to, so it can't be used twice. Phones may be half a minute off.
pub fn check(secret: &str, given: &str, now_ms: i64, last: i64) -> Option<i64> {
    let given: String = given.chars().filter(char::is_ascii_digit).collect();
    let step = now_ms / 30_000;
    (step - 1..=step + 1).find(|s| *s > last && crate::util::safe_eq(&code(secret, *s), &given))
}

pub fn uri(secret: &str, user: &str) -> String { format!("otpauth://totp/Fetch:{user}?secret={secret}&issuer=Fetch") }

/// The QR code as one SVG path.
pub fn qr(text: &str) -> (i32, String) {
    let q = QrCode::encode_text(text, QrCodeEcc::Medium).expect("short text always fits");
    let mut d = String::new();
    for y in 0..q.size() { for x in 0..q.size() { if q.get_module(x, y) { d += &format!("M{x} {y}h1v1h-1z") } } }
    (q.size(), d)
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_codes() { // From the RFC, with its secret "12345678901234567890".
        let s = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";
        assert_eq!(super::code(s, 59 / 30), "287082");
        assert_eq!(super::code(s, 1111111109 / 30), "081804");
        assert!(super::check(s, "287 082", 59_000, 0).is_some());
        assert!(super::check(s, "287082", 59_000, 1).is_none(), "a code works once");
    }
}
