//! NaCl box, interoperable with the receiver's TweetNaCl. The code authorizes
//! one transfer inside the encrypted channel; it is not an encryption key.
use super::Payload;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use dryoc::{
    classic::{
        crypto_box::{
            crypto_box_beforenm, crypto_box_easy_afternm, crypto_box_keypair_inplace,
            crypto_box_open_easy_afternm, Nonce, PublicKey, SecretKey,
        },
        crypto_secretbox::Key,
    },
    constants::{CRYPTO_BOX_MACBYTES, CRYPTO_BOX_NONCEBYTES, CRYPTO_BOX_PUBLICKEYBYTES},
};
use zeroize::Zeroizing;

pub const RECEIPT_LEN: usize = 32;
pub struct Sender {
    public: PublicKey,
    secret: Zeroizing<SecretKey>,
}

impl Sender {
    pub fn new() -> Self {
        let mut public = PublicKey::default();
        let mut secret = Zeroizing::new(SecretKey::default());
        crypto_box_keypair_inplace(&mut public, &mut secret);
        Self { public, secret }
    }

    pub fn public(&self) -> String {
        URL_SAFE_NO_PAD.encode(self.public)
    }

    // Phone public key || nonce || authenticated box of 0x00 || code/token.
    pub fn open_claim(&self, packet: &[u8]) -> Option<(Zeroizing<Key>, Zeroizing<String>)> {
        let (channel, clear) = self.open_request(packet)?;
        let code = std::str::from_utf8(clear.strip_prefix(&[0])?).ok()?;
        Some((channel, Zeroizing::new(code.to_owned())))
    }

    fn open_request(&self, packet: &[u8]) -> Option<(Zeroizing<Key>, Zeroizing<Vec<u8>>)> {
        let (peer, message) = packet.split_first_chunk::<CRYPTO_BOX_PUBLICKEYBYTES>()?;
        let channel = Zeroizing::new(crypto_box_beforenm(peer, &self.secret).ok()?);
        let clear = open(&channel, message)?;
        Some((channel, clear))
    }

    // Uploads have a separate message type. Bind the encrypted acknowledgement
    // to this request's nonce, so an HTTP status alone never confirms receipt.
    pub fn open_upload(&self, packet: &[u8]) -> Option<(Zeroizing<Vec<u8>>, Vec<u8>)> {
        let (channel, clear) = self.open_request(packet)?;
        if clear.len() < 35 || clear[0] != 0x21 {
            return None;
        }
        let mut proof = [0x22; 1 + CRYPTO_BOX_NONCEBYTES];
        proof[1..].copy_from_slice(&packet[CRYPTO_BOX_PUBLICKEYBYTES..][..CRYPTO_BOX_NONCEBYTES]);
        Some((clear, seal(&channel, &proof)?))
    }
}

pub(super) fn open(channel: &Key, packet: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    let (nonce, ciphertext) = packet.split_first_chunk::<CRYPTO_BOX_NONCEBYTES>()?;
    let mut clear = Zeroizing::new(vec![0; ciphertext.len().checked_sub(CRYPTO_BOX_MACBYTES)?]);
    crypto_box_open_easy_afternm(&mut clear, ciphertext, nonce, channel).ok()?;
    Some(clear)
}

pub(super) fn seal(channel: &Key, clear: &[u8]) -> Option<Vec<u8>> {
    let nonce: Nonce = rand::random();
    let mut packet = vec![0; nonce.len() + CRYPTO_BOX_MACBYTES + clear.len()];
    packet[..nonce.len()].copy_from_slice(&nonce);
    crypto_box_easy_afternm(&mut packet[nonce.len()..], clear, &nonce, channel).ok()?;
    Some(packet)
}

// v2: nonce || box(type || random receipt || bytes). Only the browser that
// opens this particular response can return its receipt.
pub fn reply(channel: &Key, payload: Payload, receipt: &[u8; RECEIPT_LEN]) -> Option<Vec<u8>> {
    let kind = match payload.mime {
        "text/plain; charset=utf-8" => 1,
        "image/jpeg" => 2,
        "image/png" => 3,
        "image/webp" => 4,
        super::files::BATCH => 5,
        _ => return None,
    };
    let mut clear = Zeroizing::new(Vec::with_capacity(1 + RECEIPT_LEN + payload.bytes.len()));
    clear.push(0x10 | kind);
    clear.extend_from_slice(receipt);
    clear.extend_from_slice(&payload.bytes);
    drop(payload);
    seal(channel, &clear)
}

#[cfg(test)]
pub(crate) fn test_claim(sender: &str, key: &str) -> (Zeroizing<Key>, Vec<u8>) {
    test_request(sender, format!("\0{key}").as_bytes())
}

#[cfg(test)]
pub(crate) fn test_request(sender: &str, message: &[u8]) -> (Zeroizing<Key>, Vec<u8>) {
    test_request_from(&Sender::new(), sender, message)
}

// One browser uploads several packets with the same key pair.
#[cfg(test)]
pub(crate) fn test_request_from(
    phone: &Sender,
    sender: &str,
    message: &[u8],
) -> (Zeroizing<Key>, Vec<u8>) {
    let public: PublicKey = URL_SAFE_NO_PAD.decode(sender).unwrap().try_into().unwrap();
    let channel = Zeroizing::new(crypto_box_beforenm(&public, &phone.secret).unwrap());
    let mut packet = phone.public.to_vec();
    packet.extend(seal(&channel, message).unwrap());
    (channel, packet)
}

#[cfg(test)]
pub(crate) fn test_open(channel: &Key, packet: &[u8]) -> Option<Zeroizing<Vec<u8>>> {
    open(channel, packet)
}

#[test]
fn authenticates_both_directions_and_binds_the_recipient() {
    let sender = Sender::new();
    let (phone, request) = test_claim(&sender.public(), "123456");
    let (other, _) = test_claim(&sender.public(), "123456");
    let (channel, code) = sender.open_claim(&request).unwrap();
    assert_eq!(code.as_str(), "123456");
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
        &[42; RECEIPT_LEN],
    )
    .unwrap();
    let opened = test_open(&phone, &response).unwrap();
    assert_eq!(opened[0], 0x12);
    assert_eq!(opened[1..33], [42; RECEIPT_LEN]);
    assert_eq!(&opened[33..], b"private photo");
    assert!(test_open(&other, &response).is_none());
    response[25] ^= 1;
    assert!(test_open(&phone, &response).is_none());
}
