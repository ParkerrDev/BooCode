//! Bitwarden's password-protected export: JSON sealed with a password.
//!
//! The password goes through PBKDF2-SHA256 or Argon2id to 32 bytes, and those
//! through one step of HKDF each to an encryption key and a MAC key. A sealed
//! text is `2.IV|CIPHERTEXT|MAC` in base64: AES-256-CBC, with HMAC-SHA256 over
//! the IV and the ciphertext, checked before anything is decrypted.
//!
//! The file says how hard its password was worked, so whoever wrote the file
//! chooses. Only what Bitwarden's own apps can produce is accepted: their
//! importer has the same limits.

use super::Error;
use crate::wipe::{to_text, Parsed};
use aes::cipher::block_padding::Pkcs7;
use aes::cipher::{BlockDecryptMut as _, BlockEncryptMut as _, KeyIvInit as _};
use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use hmac::{Hmac, Mac as _};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};
use std::ops::RangeInclusive;
use zeroize::Zeroizing;

const PBKDF2_ROUNDS: RangeInclusive<u32> = 5_000..=2_000_000;
const ARGON2_ROUNDS: RangeInclusive<u32> = 2..=10;
const ARGON2_MIB: RangeInclusive<u32> = 16..=1024;
const ARGON2_LANES: RangeInclusive<u32> = 1..=16;

/// How hard keep works a password it seals with: Bitwarden's default.
/// 1Password reads Bitwarden's sealed files only when they use PBKDF2.
pub const ROUNDS: u32 = 600_000;

/// The longest password taken. A longer one is a mistake.
const MAX_PASSWORD: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kdf {
    Pbkdf2 { rounds: u32 },
    Argon2 { rounds: u32, mib: u32, lanes: u32 },
}

fn within(doc: &Value, key: &str, range: &RangeInclusive<u32>) -> Result<u32, Error> {
    doc.get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| range.contains(n))
        .ok_or(Error::Kdf)
}

impl Kdf {
    fn read(doc: &Value) -> Result<Self, Error> {
        match doc.get("kdfType").and_then(Value::as_u64) {
            Some(0) => Ok(Self::Pbkdf2 {
                rounds: within(doc, "kdfIterations", &PBKDF2_ROUNDS)?,
            }),
            Some(1) => Ok(Self::Argon2 {
                rounds: within(doc, "kdfIterations", &ARGON2_ROUNDS)?,
                mib: within(doc, "kdfMemory", &ARGON2_MIB)?,
                lanes: within(doc, "kdfParallelism", &ARGON2_LANES)?,
            }),
            _ => Err(Error::Kdf),
        }
    }

    fn work(self, password: &[u8], salt: &[u8]) -> Result<Zeroizing<[u8; 32]>, Error> {
        let mut out = Zeroizing::new([0u8; 32]);
        match self {
            Self::Pbkdf2 { rounds } => {
                pbkdf2::pbkdf2_hmac::<Sha256>(password, salt, rounds, &mut *out);
            }
            Self::Argon2 { rounds, mib, lanes } => {
                let kib = mib.checked_mul(1024).ok_or(Error::Kdf)?;
                let params =
                    argon2::Params::new(kib, rounds, lanes, Some(32)).map_err(|_| Error::Kdf)?;
                let salt = Sha256::digest(salt);
                argon2::Argon2::new(argon2::Algorithm::Argon2id, argon2::Version::V0x13, params)
                    .hash_password_into(password, &salt, &mut *out)
                    .map_err(|_| Error::Kdf)?;
            }
        }
        Ok(out)
    }
}

struct Keys {
    seal: Zeroizing<[u8; 32]>,
    mac: Zeroizing<[u8; 32]>,
}

fn hmac_of(key: &[u8]) -> Result<Hmac<Sha256>, Error> {
    // HMAC takes a key of any length, so this is not expected to fail.
    Hmac::<Sha256>::new_from_slice(key).map_err(|_| Error::Damaged("its key"))
}

/// One block of HKDF-Expand, which is all 32 bytes need.
fn stretch(key: &[u8; 32], purpose: &[u8]) -> Result<Zeroizing<[u8; 32]>, Error> {
    let mut mac = hmac_of(key)?;
    mac.update(purpose);
    mac.update(&[1]);
    Ok(Zeroizing::new(mac.finalize().into_bytes().into()))
}

impl Keys {
    fn new(kdf: Kdf, password: &str, salt: &str) -> Result<Self, Error> {
        let worked = kdf.work(password.as_bytes(), salt.as_bytes())?;
        Ok(Self {
            seal: stretch(&worked, b"enc")?,
            mac: stretch(&worked, b"mac")?,
        })
    }

    /// `None` when the MAC does not agree: another key, or a changed text.
    fn unseal(&self, text: &str) -> Result<Option<Zeroizing<Vec<u8>>>, Error> {
        const BAD: Error = Error::Damaged("a sealed part of it");
        let body = text.strip_prefix("2.").ok_or(BAD)?;
        let mut parts = body.splitn(3, '|').map(|part| STANDARD.decode(part));
        let mut next = || parts.next().and_then(Result::ok).ok_or(BAD);
        let (iv, sealed, tag) = (next()?, next()?, next()?);
        let mut mac = hmac_of(&*self.mac)?;
        mac.update(&iv);
        mac.update(&sealed);
        if mac.verify_slice(&tag).is_err() {
            return Ok(None);
        }
        cbc::Decryptor::<aes::Aes256>::new_from_slices(&*self.seal, &iv)
            .map_err(|_| BAD)?
            .decrypt_padded_vec_mut::<Pkcs7>(&sealed)
            .map(|plain| Some(Zeroizing::new(plain)))
            .map_err(|_| BAD)
    }

    fn seal(&self, plain: &[u8]) -> Result<String, Error> {
        let iv = random::<16>()?;
        let sealed = cbc::Encryptor::<aes::Aes256>::new_from_slices(&*self.seal, &iv)
            .map_err(|_| Error::Damaged("its key"))?
            .encrypt_padded_vec_mut::<Pkcs7>(plain);
        let mut mac = hmac_of(&*self.mac)?;
        mac.update(&iv);
        mac.update(&sealed);
        let tag = mac.finalize().into_bytes();
        let [iv, sealed, tag] = [&iv[..], &sealed, &tag].map(|part| STANDARD.encode(part));
        Ok(format!("2.{iv}|{sealed}|{tag}"))
    }
}

fn random<const N: usize>() -> Result<[u8; N], Error> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|e| Error::Random(e.to_string()))?;
    Ok(bytes)
}

/// A random UUID, as Bitwarden numbers its items.
///
/// # Errors
///
/// When the system has no randomness to give.
pub fn uuid() -> Result<String, Error> {
    let n = u128::from_be_bytes(random::<16>()?);
    // Version 4, and the variant every UUID has.
    let n = (n & !(0xf << 76) | (4 << 76)) & !(0x3 << 62) | (0x2 << 62);
    let mut hex = format!("{n:032x}");
    for at in [20, 16, 12, 8] {
        hex.insert(at, '-');
    }
    Ok(hex)
}

/// Is this a file sealed with a password?
#[must_use]
pub fn is_sealed(doc: &Value) -> bool {
    let yes = |key: &str| doc.get(key).and_then(Value::as_bool) == Some(true);
    yes("encrypted") && yes("passwordProtected")
}

/// Open a sealed file. `None` when `password` is not its password.
///
/// # Errors
///
/// When the file is damaged, or asks for more work than Bitwarden's apps do.
pub fn open(doc: &Value, password: &str) -> Result<Option<Parsed>, Error> {
    let text = |key: &str| {
        let found = doc.get(key).and_then(Value::as_str);
        found.ok_or(Error::Damaged("one of its fields"))
    };
    // Before the password is asked for anything: no work for a bad file.
    let kdf = Kdf::read(doc)?;
    if password.is_empty() || password.len() > MAX_PASSWORD {
        return Ok(None);
    }
    let keys = Keys::new(kdf, password, text("salt")?)?;
    if keys
        .unseal(text("encKeyValidation_DO_NOT_EDIT")?)?
        .is_none()
    {
        return Ok(None);
    }
    // The password is right, so a MAC that does not agree is a changed file.
    let plain = keys
        .unseal(text("data")?)?
        .ok_or(Error::Damaged("its contents were changed"))?;
    Parsed::read(&plain)
        .map(Some)
        .map_err(|_| Error::Damaged("its contents"))
}

/// Seal `contents` with `password`, as Bitwarden's apps do.
///
/// # Errors
///
/// When the contents cannot be written or there is no randomness.
pub fn seal(contents: &Parsed, password: &str, rounds: u32) -> Result<Vec<u8>, Error> {
    let plain = to_text(&contents.0).map_err(|_| Error::Damaged("its contents"))?;
    let salt = STANDARD.encode(random::<16>()?);
    let keys = Keys::new(Kdf::Pbkdf2 { rounds }, password, &salt)?;
    let doc = json!({
        "encrypted": true,
        "passwordProtected": true,
        "salt": salt,
        "kdfType": 0,
        "kdfIterations": rounds,
        "encKeyValidation_DO_NOT_EDIT": keys.seal(uuid()?.as_bytes())?,
        "data": keys.seal(&plain)?,
    });
    serde_json::to_vec_pretty(&doc).map_err(|_| Error::Damaged("its contents"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PASSWORD: &str = "made-up export password";

    /// Sealed by hashlib, OpenSSL and argon2-cffi, not by keep.
    const PBKDF2: &str = include_str!("fixtures/bitwarden-pbkdf2.json");
    const ARGON2: &str = include_str!("fixtures/bitwarden-argon2id.json");

    fn doc(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn files_sealed_by_another_program_open() {
        for file in [PBKDF2, ARGON2] {
            let open = open(&doc(file), PASSWORD).unwrap().unwrap();
            assert_eq!(open.0["items"][0]["login"]["password"], "fixture-pass-0001");
        }
    }

    #[test]
    fn what_keep_seals_opens_with_its_password_only() {
        let contents = Parsed(json!({ "items": [], "folders": [] }));
        let sealed = seal(&contents, "pass word 1", 5000).unwrap();
        let sealed: Value = serde_json::from_slice(&sealed).unwrap();
        assert!(is_sealed(&sealed));
        assert_eq!(open(&sealed, "pass word 1").unwrap().unwrap().0, contents.0);
        assert!(open(&sealed, "pass word 2").unwrap().is_none());
        assert!(open(&sealed, "").unwrap().is_none());
    }

    #[test]
    fn a_changed_file_is_not_decrypted() {
        let mut changed = doc(PBKDF2);
        let data = changed["data"].as_str().unwrap().to_string();
        let (head, tail) = data.split_at(60);
        let flipped = if tail.starts_with('A') { "B" } else { "A" };
        changed["data"] = json!(format!("{head}{flipped}{}", &tail[1..]));
        assert!(matches!(
            open(&changed, PASSWORD),
            Err(Error::Damaged("its contents were changed"))
        ));
        changed["data"] = json!("0.AAAA|BBBB");
        assert!(matches!(open(&changed, PASSWORD), Err(Error::Damaged(_))));
    }

    #[test]
    fn a_file_cannot_ask_for_endless_work() {
        let started = std::time::Instant::now();
        for (key, bad) in [
            ("kdfMemory", json!(4_000_000)),
            ("kdfMemory", json!(-1)),
            ("kdfMemory", json!(null)),
            ("kdfIterations", json!(4_294_967_295_u64)),
            ("kdfIterations", json!(1)),
            ("kdfParallelism", json!(100_000)),
            ("kdfType", json!(7)),
        ] {
            let mut hostile = doc(ARGON2);
            hostile[key] = bad;
            assert!(matches!(open(&hostile, PASSWORD), Err(Error::Kdf)), "{key}");
        }
        let mut hostile = doc(PBKDF2);
        hostile["kdfIterations"] = json!(2_000_001);
        assert!(matches!(open(&hostile, PASSWORD), Err(Error::Kdf)));
        assert!(started.elapsed().as_secs() < 1);
    }

    #[test]
    fn uuids_are_version_four() {
        let id = uuid().unwrap();
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4");
        assert!("89ab".contains(&id[19..20]), "{id}");
        assert_eq!(id.matches('-').count(), 4);
    }
}
