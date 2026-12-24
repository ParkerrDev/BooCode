//! The portable fallback keystore: an encrypted file.
//!
//! Used when there is no OS keystore to talk to: a headless server, a
//! container, a box where the login keyring never gets unlocked. It is the
//! *last* choice, because it is the only backend where BooCode is responsible
//! for the cryptography rather than the operating system.
//!
//! # What the key is made of
//!
//! Argon2id over three inputs:
//!
//! * a 32-byte random salt in its own 0600 file,
//! * machine-binding material (machine ID, uid, hostname),
//! * optionally, a passphrase the user chose at setup.
//!
//! Without a passphrase this protects the credential against every attacker
//! who ends up with the *bytes* but not the machine: a stolen disk, a backup
//! tarball, a synced dotfiles repo, someone grepping `$HOME`. It does not
//! protect against code running as you on this machine, because that code can
//! re-derive the key exactly as we do. That limitation is inherent to
//! unattended decryption and is stated plainly in `boocode sudo doctor` rather than
//! papered over.
//!
//! With a passphrase, the credential is safe even against local code, at the
//! cost of the user typing the passphrase once per login session.

use crate::config;
use crate::secret::{self, Scratch, Secret, MAX_SECRET_LEN};
use argon2::{Algorithm, Argon2, Params, Version};
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use std::path::PathBuf;
use zeroize::Zeroizing;

const MAGIC: &[u8; 8] = b"ELEVATE\x01";
const NONCE_LEN: usize = 24;
const KEY_LEN: usize = 32;
/// The authentication tag the cipher appends to what it seals.
const TAG_LEN: usize = 16;
/// The magic, then one byte saying whether a passphrase is part of the key.
const HEADER_LEN: usize = MAGIC.len() + 1;
/// A vault holding nothing at all is still this long.
const MIN_FILE_LEN: usize = HEADER_LEN + NONCE_LEN + TAG_LEN;
/// Room for the longest passphrase and the machine binding, so the buffer
/// that holds them is never moved while it is being filled.
const MATERIAL_CAPACITY: usize = MAX_SECRET_LEN + 256;

/// Argon2id cost, chosen per mode. The difference matters more than it looks.
///
/// **With a passphrase**, the KDF input contains something a human chose, so
/// it is guessable and the work factor is the entire defence. OWASP's 64 MiB /
/// t=3 / p=1 profile applies, at roughly 200 ms per derivation.
///
/// **Without one**, the input is the 32 random bytes in `vault.salt` plus
/// machine-binding material. An attacker who lacks the salt file faces 256
/// bits of entropy, which no work factor improves on; an attacker who has it
/// has almost certainly also got `/etc/machine-id` from the same disk, which
/// no work factor saves us from either. So the heavy profile buys close to
/// nothing, and it is paid on *every* broker call and *every* redaction hook,
/// which is every tool call the agent makes. Measured on this machine, the
/// heavy profile cost 243 ms per hook invocation; that is half a second added
/// to each of the agent's tool calls, for no real gain.
const ARGON_LANES: u32 = 1;
const ARGON_PASSPHRASE: (u32, u32) = (64 * 1024, 3);
const ARGON_MACHINE_BOUND: (u32, u32) = (8 * 1024, 1);

/// Why the vault could not be sealed, opened or removed. None of these ever
/// carries the credential, a passphrase or a key.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("no system entropy: {0}")]
    Entropy(getrandom::Error),
    #[error("internal error: bad key length")]
    KeyLength,
    #[error("vault encryption failed")]
    Encrypt,
    #[error("cannot read vault: {0}")]
    Read(std::io::Error),
    #[error("vault file is truncated. Re-run: boocode sudo setup")]
    Truncated,
    #[error("vault file is not an BooCode vault (or is from a newer version)")]
    NotAVault,
    #[error("this vault is passphrase-protected. Unlock it with: boocode sudo unlock")]
    NeedsPassphrase,
    #[error("vault did not open: wrong passphrase, or the file was tampered with")]
    WrongPassphrase,
    #[error(
        "vault did not open. It is bound to this machine and user; if you moved it, or \
         the machine ID changed, re-run: boocode sudo setup"
    )]
    WrongMachine,
    #[error("bad Argon2 parameters: {0}")]
    KdfSettings(argon2::Error),
    #[error("key derivation failed: {0}")]
    Kdf(argon2::Error),
    #[error(
        "{} is missing. Without it the vault cannot be opened; re-run: boocode sudo setup",
        .0.display()
    )]
    SaltMissing(PathBuf),
    #[error(transparent)]
    Config(#[from] config::Error),
    #[error(transparent)]
    Secret(#[from] secret::Error),
}

#[must_use]
pub fn is_available() -> bool {
    true
}

/// Encrypt `secret` into the vault file.
///
/// `passphrase` is `None` for machine-bound-only mode.
///
/// # Errors
///
/// Fails when there is no system entropy, when the salt or the key cannot be
/// had, and when the file cannot be written.
pub fn store(secret: &Secret, passphrase: Option<&[u8]>) -> Result<(), Error> {
    let salt = load_or_create_salt()?;
    let key = derive_key(&salt, passphrase)?;

    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(Error::Entropy)?;

    let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| Error::KeyLength)?;
    // The cipher has its own copy now; ours is wiped as it goes.
    drop(key);

    // Bind the header into the tag so a truncated or version-swapped file
    // fails to open rather than silently decrypting under different rules.
    let aad = header_aad(passphrase.is_some());
    let ciphertext = cipher
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: secret.expose(),
                aad: &aad,
            },
        )
        .map_err(|_| Error::Encrypt)?;

    let mut body = Vec::with_capacity(
        HEADER_LEN
            .saturating_add(NONCE_LEN)
            .saturating_add(ciphertext.len()),
    );
    body.extend_from_slice(MAGIC);
    body.push(u8::from(passphrase.is_some()));
    body.extend_from_slice(&nonce);
    body.extend_from_slice(&ciphertext);

    Ok(config::write_private(&config::vault_file(), &body)?)
}

/// Decrypt the vault. Returns `Ok(None)` if no vault exists.
///
/// # Errors
///
/// Fails when the file cannot be read, is not a vault, needs a passphrase that
/// was not given, or does not open.
pub fn load(passphrase: Option<&[u8]>) -> Result<Option<Secret>, Error> {
    let path = config::vault_file();
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read(&path).map_err(Error::Read)?;
    if raw.len() < MIN_FILE_LEN {
        return Err(Error::Truncated);
    }
    // The length was checked just above, so each piece is there to be taken.
    let (magic, rest) = raw.split_at_checked(MAGIC.len()).ok_or(Error::Truncated)?;
    if magic != MAGIC {
        return Err(Error::NotAVault);
    }
    let (flag, rest) = rest.split_first().ok_or(Error::Truncated)?;
    let needs_passphrase = *flag == 1;
    if needs_passphrase && passphrase.is_none() {
        return Err(Error::NeedsPassphrase);
    }
    let (nonce, ciphertext) = rest.split_at_checked(NONCE_LEN).ok_or(Error::Truncated)?;
    let nonce = <[u8; NONCE_LEN]>::try_from(nonce).map_err(|_| Error::Truncated)?;

    let salt = load_salt()?;
    let key = derive_key(&salt, passphrase)?;
    let cipher = XChaCha20Poly1305::new_from_slice(&key).map_err(|_| Error::KeyLength)?;
    drop(key);

    let aad = header_aad(needs_passphrase);
    let mut plain: Scratch = cipher
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: ciphertext,
                aad: &aad,
            },
        )
        .map_err(|_| {
            if needs_passphrase {
                Error::WrongPassphrase
            } else {
                Error::WrongMachine
            }
        })?
        .into();

    let secret = Secret::new(&mut plain)?;
    Ok(Some(secret))
}

/// Destroy the vault and its salt.
///
/// # Errors
///
/// Fails when a file exists and cannot be removed.
pub fn clear() -> Result<(), Error> {
    config::shred(&config::vault_file())?;
    Ok(config::shred(&config::salt_file())?)
}

#[must_use]
pub fn exists() -> bool {
    config::vault_file().exists()
}

fn header_aad(passphrase_protected: bool) -> Vec<u8> {
    let mut aad = MAGIC.to_vec();
    aad.push(u8::from(passphrase_protected));
    aad
}

/// The key the vault is sealed under. Wiped when the caller lets go of it.
fn derive_key(salt: &[u8], passphrase: Option<&[u8]>) -> Result<Zeroizing<Vec<u8>>, Error> {
    // Sized up front, and wiped on the way out whatever happens: this buffer
    // holds the passphrase.
    let mut material = Zeroizing::new(Vec::with_capacity(MATERIAL_CAPACITY));
    if let Some(p) = passphrase {
        material.extend_from_slice(p);
        material.push(0);
    }
    material.extend_from_slice(machine_binding().as_bytes());

    let (mem, time) = if passphrase.is_some() {
        ARGON_PASSPHRASE
    } else {
        ARGON_MACHINE_BOUND
    };
    let params = Params::new(mem, time, ARGON_LANES, Some(KEY_LEN)).map_err(Error::KdfSettings)?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);

    let mut key = Zeroizing::new(vec![0u8; KEY_LEN]);
    argon
        .hash_password_into(&material, salt, &mut key)
        .map_err(Error::Kdf)?;
    Ok(key)
}

/// Ties the vault to this machine and this user.
///
/// Every component is stable across reboots and non-secret; the secrecy comes
/// from the salt file and (optionally) the passphrase. The point is that
/// copying `vault.bin` and `vault.salt` to another machine is not enough.
fn machine_binding() -> String {
    let mut parts = vec![format!("uid={}", nix::unistd::getuid().as_raw())];

    for candidate in ["/etc/machine-id", "/var/lib/dbus/machine-id"] {
        if let Ok(id) = std::fs::read_to_string(candidate) {
            let id = id.trim();
            if !id.is_empty() {
                parts.push(format!("machine={id}"));
                break;
            }
        }
    }

    if let Ok(host) = nix::unistd::gethostname() {
        parts.push(format!("host={}", host.to_string_lossy()));
    }
    parts.join("|")
}

fn load_or_create_salt() -> Result<Vec<u8>, Error> {
    let path = config::salt_file();
    if let Ok(existing) = std::fs::read(&path) {
        if existing.len() == 32 {
            return Ok(existing);
        }
    }
    let mut salt = vec![0u8; 32];
    getrandom::fill(&mut salt).map_err(Error::Entropy)?;
    config::write_private(&path, &salt)?;
    Ok(salt)
}

fn load_salt() -> Result<Vec<u8>, Error> {
    let path = config::salt_file();
    std::fs::read(&path).map_err(|_| Error::SaltMissing(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Point every path at a scratch directory so the test never touches a
    /// real install.
    ///
    /// `ELEVATE_HOME` is process-global while the test harness runs threads in
    /// parallel, so this takes its turn with every other test that moves the
    /// paths, and holds it for the whole body. Otherwise one test redirects
    /// the paths out from under another and the failure looks like a crypto
    /// bug rather than a harness bug.
    fn with_temp_home<T>(f: impl FnOnce() -> T) -> T {
        crate::testing::sandbox(|home| {
            std::env::set_var("ELEVATE_HOME", home.path().join("elevate"));
            f()
        })
    }

    fn secret_of(s: &str) -> Secret {
        let mut b = s.as_bytes().to_vec();
        Secret::new(&mut b).unwrap()
    }

    #[test]
    fn round_trips_without_passphrase() {
        with_temp_home(|| {
            let pw = "machine-bound-credential";
            store(&secret_of(pw), None).unwrap();
            let got = load(None).unwrap().unwrap();
            assert_eq!(got.expose(), pw.as_bytes());
        });
    }

    #[test]
    fn round_trips_with_passphrase() {
        with_temp_home(|| {
            let pw = "passphrase-protected-credential";
            store(&secret_of(pw), Some(b"unlock me")).unwrap();
            assert!(load(None).is_err(), "must not open without the passphrase");
            assert!(load(Some(b"wrong one")).is_err());
            let got = load(Some(b"unlock me")).unwrap().unwrap();
            assert_eq!(got.expose(), pw.as_bytes());
        });
    }

    #[test]
    fn tampering_is_detected() {
        with_temp_home(|| {
            store(&secret_of("integrity-protected"), None).unwrap();
            let path = config::vault_file();
            let mut raw = std::fs::read(&path).unwrap();
            let last = raw.len() - 1;
            raw[last] ^= 0xff;
            std::fs::write(&path, &raw).unwrap();
            assert!(load(None).is_err(), "AEAD tag must reject a flipped bit");
        });
    }

    #[test]
    fn clear_removes_both_files() {
        with_temp_home(|| {
            store(&secret_of("to-be-destroyed"), None).unwrap();
            assert!(exists());
            clear().unwrap();
            assert!(!exists());
            assert!(!config::salt_file().exists());
        });
    }

    /// The file is the magic, the passphrase flag, the nonce, and the sealed
    /// credential with its tag: the layout every earlier version wrote, and
    /// the one this version has to keep reading.
    #[test]
    fn the_file_is_laid_out_as_it_always_was() {
        with_temp_home(|| {
            let pw = "layout-check-credential";
            store(&secret_of(pw), None).unwrap();
            let raw = std::fs::read(config::vault_file()).unwrap();
            assert_eq!(&raw[..8], b"ELEVATE\x01");
            assert_eq!(raw[8], 0, "no passphrase, so the flag is clear");
            assert_eq!(raw.len(), 8 + 1 + 24 + pw.len() + 16);
            assert_eq!(std::fs::read(config::salt_file()).unwrap().len(), 32);
        });
    }

    #[test]
    fn a_file_that_is_not_a_vault_is_refused_in_so_many_words() {
        with_temp_home(|| {
            store(&secret_of("soon-to-be-damaged"), None).unwrap();
            let path = config::vault_file();
            let whole = std::fs::read(&path).unwrap();

            std::fs::write(&path, &whole[..40]).unwrap();
            assert_eq!(
                load(None).err().unwrap().to_string(),
                "vault file is truncated. Re-run: boocode sudo setup"
            );

            let mut other = whole.clone();
            other[0] = b'X';
            std::fs::write(&path, &other).unwrap();
            assert_eq!(
                load(None).err().unwrap().to_string(),
                "vault file is not an BooCode vault (or is from a newer version)"
            );

            let mut flagged = whole.clone();
            flagged[8] = 1;
            std::fs::write(&path, &flagged).unwrap();
            assert_eq!(
                load(None).err().unwrap().to_string(),
                "this vault is passphrase-protected. Unlock it with: boocode sudo unlock"
            );

            std::fs::write(&path, &whole).unwrap();
            std::fs::remove_file(config::salt_file()).unwrap();
            assert!(load(None)
                .err()
                .unwrap()
                .to_string()
                .ends_with("vault.salt is missing. Without it the vault cannot be opened; re-run: boocode sudo setup"));
        });
    }
}
