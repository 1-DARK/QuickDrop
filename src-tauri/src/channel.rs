//! One ephemeral NaCl box per transfer and recipient. The six-digit code is
//! authorization *inside* the box, never a key or a password-derived key.
use super::Payload;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use crypto_box::{
    aead::{Aead, AeadCore, OsRng},
    PublicKey, SalsaBox, SecretKey,
};

pub struct Sender(SecretKey);

impl Sender {
    pub fn new() -> Self {
        Self(SecretKey::generate(&mut OsRng))
    }

    pub fn public(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.0.public_key().as_bytes())
    }

    // Phone public key (32) || nonce (24) || NaCl box of 0x00 || code/token.
    // The direction byte prevents a claim from being accepted as a response.
    pub fn open_claim(&self, packet: &[u8]) -> Option<(SalsaBox, String)> {
        let (public, rest) = packet.split_at_checked(32)?;
        let (nonce, ciphertext) = rest.split_at_checked(24)?;
        let peer = PublicKey::from_slice(public).ok()?;
        let channel = SalsaBox::new(&peer, &self.0);
        let clear = channel.decrypt(nonce.into(), ciphertext).ok()?;
        let key = std::str::from_utf8(clear.strip_prefix(&[0])?).ok()?;
        Some((channel, key.to_owned()))
    }
}

// Nonce (24) || NaCl box of type byte || file bytes. Authenticate the type
// along with the content, and don't expose it in an HTTP header.
pub fn reply(channel: &SalsaBox, payload: Payload) -> Option<Vec<u8>> {
    let kind = match payload.mime {
        "text/plain; charset=utf-8" => 1,
        "image/jpeg" => 2,
        "image/png" => 3,
        "image/webp" => 4,
        _ => return None,
    };
    let mut clear = payload.bytes;
    clear.insert(0, kind);
    let nonce = SalsaBox::generate_nonce(&mut OsRng);
    let mut packet = nonce.to_vec();
    packet.extend(channel.encrypt(&nonce, clear.as_slice()).ok()?);
    Some(packet)
}

#[cfg(test)]
pub(crate) fn test_claim(sender: &str, key: &str) -> (SalsaBox, Vec<u8>) {
    let phone = SecretKey::generate(&mut OsRng);
    let public = PublicKey::from_slice(&URL_SAFE_NO_PAD.decode(sender).unwrap()).unwrap();
    let channel = SalsaBox::new(&public, &phone);
    let mut packet = phone.public_key().as_bytes().to_vec();
    let nonce = SalsaBox::generate_nonce(&mut OsRng);
    packet.extend(nonce);
    packet.extend(
        channel
            .encrypt(&nonce, format!("\0{key}").as_bytes())
            .unwrap(),
    );
    (channel, packet)
}

#[cfg(test)]
pub(crate) fn test_open(channel: &SalsaBox, packet: &[u8]) -> Option<Vec<u8>> {
    let (nonce, ciphertext) = packet.split_at_checked(24)?;
    channel.decrypt(nonce.into(), ciphertext).ok()
}

#[test]
fn authenticates_both_directions_and_binds_the_recipient() {
    let sender = Sender::new();
    let (phone, request) = test_claim(&sender.public(), "123456");
    let (other, _) = test_claim(&sender.public(), "123456");
    let (channel, code) = sender.open_claim(&request).unwrap();
    assert_eq!(code, "123456");
    assert!(Sender::new().open_claim(&request).is_none());
    assert!(sender.open_claim(code.as_bytes()).is_none());
    let mut bad = request;
    bad[60] ^= 1;
    assert!(sender.open_claim(&bad).is_none());
    let mut response = reply(
        &channel,
        Payload {
            mime: "image/jpeg",
            bytes: b"private photo".to_vec(),
        },
    )
    .unwrap();
    assert_eq!(test_open(&phone, &response).unwrap(), b"\x02private photo");
    assert!(test_open(&other, &response).is_none());
    response[25] ^= 1;
    assert!(test_open(&phone, &response).is_none());
}
