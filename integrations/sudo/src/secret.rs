//! The `Secret` type.
//!
//! Everything in this crate that touches plaintext credential material goes
//! through this type. It exists to make the dangerous thing hard to do by
//! accident:
//!
//! * It has no `Debug`, no `Display`, no `Serialize`. You cannot print it,
//!   you cannot `dbg!` it, you cannot accidentally fold it into a JSON
//!   response, and `#[derive(Debug)]` on a struct that contains one will not
//!   compile.
//! * The backing buffer is `mlock`ed, so it is never written to swap, and
//!   marked `MADV_DONTDUMP` so it is excluded from core dumps.
//! * It is zeroed on drop.
//!
//! The only ways to get at the bytes are [`Secret::expose`] (used by the PTY
//! writer and the scrubber, both of which are audited) and
//! [`Secret::fingerprint`], which is a keyed one-way digest safe to log.

use hmac::{Hmac, Mac};
#[cfg(target_os = "linux")]
use memmap2::Advice;
use memmap2::MmapMut;
use nix::unistd::{sysconf, SysconfVar};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

/// Upper bound on a credential we are willing to hold.
///
/// 1023 is not arbitrary: it is `sudo`'s `SUDO_CONV_REPL_MAX`, the point at
/// which sudo silently truncates the reply to a password prompt. Accepting
/// something longer would store a credential that can never authenticate,
/// and the failure would look like a wrong password rather than a length
/// problem.
pub const MAX_SECRET_LEN: usize = 1023;

/// Credentials shorter than this are rejected at setup time. This is not
/// password-strength theatre: the scrubber has to redact this string out of
/// arbitrary command output, and a 3-character secret would shred unrelated
/// text into `[REDACTED]` soup and leak its own length by doing so.
pub const MIN_SECRET_LEN: usize = 6;

/// The size of the mapping when the system will not say what a page is.
const FALLBACK_PAGE: usize = 4096;

/// Why a credential could not be held, or will not be used. None of these
/// ever carries the credential itself.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("cannot allocate memory for the credential")]
    Alloc,
    #[error("credential is {0} bytes; refusing anything over {MAX_SECRET_LEN}")]
    TooLong(usize),
    #[error(
        "credential is only {0} bytes. Redacting a string that short from command \
         output would corrupt unrelated text, so BooCode will not store it."
    )]
    TooShort(usize),
    #[error(
        "credential contains a newline, which would terminate the \
         prompt response early"
    )]
    Newline,
    #[error("credential is entirely whitespace")]
    Blank,
    /// HMAC takes a key of any length, so this is not expected to happen.
    #[error("internal error: the fingerprint key was not accepted")]
    FingerprintKey,
}

pub struct Secret {
    buf: Buffer,
    len: usize,
}

/// One page of anonymous memory, dedicated to a single credential.
///
/// A `Vec` would have been simpler, and was what this used to be, but a
/// malloc'd buffer is the wrong shape for the protections we want:
///
/// * `madvise` requires a **page-aligned** address and silently returns
///   `EINVAL` otherwise, so `MADV_DONTDUMP` on a `Vec`'s pointer never applied
///   at all. The tool claimed a protection the kernel had refused.
/// * `mlock`/`munlock` operate on **whole pages** and are not reference
///   counted, so two credentials that happened to share a heap page meant
///   dropping either one unlocked the other, silently un-pinning a live
///   credential and allowing it into swap.
///
/// A private page per credential removes both problems by construction. The
/// mapping is `memmap2`'s, which owns the pointer and hands out the bytes as
/// an ordinary slice, so nothing here needs `unsafe`.
struct Buffer {
    map: MmapMut,
    locked: bool,
}

impl Buffer {
    fn new() -> Result<Self, Error> {
        let size = page_size();
        debug_assert!(size >= MAX_SECRET_LEN);

        // A fresh anonymous private mapping, readable and writable: one page,
        // page-aligned by construction, which is what madvise requires.
        let mut map = MmapMut::map_anon(size).map_err(|_| Error::Alloc)?;

        let locked = map.lock().is_ok();
        // Keeping the page out of core dumps is asked for and not insisted on:
        // core dumps are switched off for the whole process as well. macOS
        // has no such advice to give, and relies on that alone.
        #[cfg(target_os = "linux")]
        let _ = map.advise(Advice::DontDump);

        map.fill(0);
        Ok(Self { map, locked })
    }
}

impl Drop for Buffer {
    fn drop(&mut self) {
        // A volatile write the optimiser is not permitted to elide.
        self.map.zeroize();
        if self.locked {
            // Nothing can be done about a page that will not unlock, and it
            // is unmapped next either way.
            let _ = self.map.unlock();
        }
        // The mapping itself goes when `map` is dropped, which is now.
    }
}

/// The size of a page of memory here.
fn page_size() -> usize {
    match sysconf(SysconfVar::PAGE_SIZE) {
        Ok(Some(page)) if page > 0 => usize::try_from(page).unwrap_or(FALLBACK_PAGE),
        _ => FALLBACK_PAGE,
    }
}

impl Secret {
    /// Take ownership of `bytes`, wiping the caller's copy.
    ///
    /// # Errors
    ///
    /// Fails when `bytes` is longer than [`MAX_SECRET_LEN`], or when no page
    /// can be had to hold it. The caller's copy is wiped either way.
    pub fn new(bytes: &mut Vec<u8>) -> Result<Self, Error> {
        let len = bytes.len();
        if len > MAX_SECRET_LEN {
            bytes.zeroize();
            // Report the length before wiping, or the message reads
            // "credential is 0 bytes", which helps nobody.
            return Err(Error::TooLong(len));
        }
        let filled = Buffer::new().and_then(|mut buf| {
            // A page is larger than the longest credential, so there is room.
            buf.map
                .get_mut(..len)
                .ok_or(Error::Alloc)?
                .copy_from_slice(bytes);
            Ok(buf)
        });
        bytes.zeroize();

        Ok(Self { buf: filled?, len })
    }

    /// True if the OS accepted our request to pin these pages out of swap.
    /// Reported by `boocode sudo doctor`; a `false` here is a hardening gap, not a
    /// failure.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.buf.locked
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.len
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Borrow the raw bytes. Every call site is a place plaintext can escape;
    /// there are exactly three in this crate (PTY write, scrubber pattern
    /// construction, keystore round-trip verification).
    #[must_use]
    pub fn expose(&self) -> &[u8] {
        // `len` bytes were copied into the mapping when this was made, so the
        // range is always there.
        self.buf.map.get(..self.len).unwrap_or_default()
    }

    /// A keyed digest of the secret, safe to write to the audit log.
    ///
    /// Keyed with an install-local random value so the digest cannot be
    /// checked against a precomputed dictionary by anyone who reads the log,
    /// and truncated to 8 bytes so it identifies *which* credential is in use
    /// without being a meaningful oracle. Used to detect "the stored password
    /// changed under us" and to correlate audit entries across a rotation.
    ///
    /// # Errors
    ///
    /// Fails when the digest does not accept `key`, which no key of any length
    /// is expected to do.
    pub fn fingerprint(&self, key: &[u8]) -> Result<String, Error> {
        let mut mac =
            <Hmac<Sha256> as Mac>::new_from_slice(key).map_err(|_| Error::FingerprintKey)?;
        mac.update(self.expose());
        let tag = mac.finalize().into_bytes();
        Ok(hex::encode(tag.get(..8).unwrap_or(&tag)))
    }

    /// Reject credentials the rest of the system cannot safely handle.
    ///
    /// # Errors
    ///
    /// Fails when the credential is shorter than [`MIN_SECRET_LEN`], has a
    /// line break in it, or is only whitespace.
    pub fn validate(&self) -> Result<(), Error> {
        if self.len < MIN_SECRET_LEN {
            return Err(Error::TooShort(self.len));
        }
        if self.expose().iter().any(|b| *b == b'\n' || *b == b'\r') {
            return Err(Error::Newline);
        }
        if self.expose().iter().all(u8::is_ascii_whitespace) {
            return Err(Error::Blank);
        }
        Ok(())
    }
}

/// A scratch buffer for plaintext that is not the credential itself but is
/// derived from it (KDF output, decrypted vault contents in flight).
pub type Scratch = Zeroizing<Vec<u8>>;

#[cfg(test)]
mod tests {
    use super::*;

    fn secret_of(text: &str) -> Secret {
        let mut bytes = text.as_bytes().to_vec();
        Secret::new(&mut bytes).unwrap()
    }

    #[test]
    fn the_bytes_come_back_and_the_callers_copy_is_wiped() {
        let mut bytes = b"a-credential-to-hold".to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        assert_eq!(secret.expose(), b"a-credential-to-hold");
        assert_eq!(secret.len(), 20);
        assert!(!secret.is_empty());
        assert!(bytes.is_empty(), "the caller's copy was left in place");
    }

    #[test]
    fn a_credential_has_a_page_to_itself() {
        let secret = secret_of("page-sized-credential");
        assert_eq!(secret.buf.map.len(), page_size());
        assert!(page_size() >= MAX_SECRET_LEN);
        // Page-aligned, which is what MADV_DONTDUMP needs to apply at all.
        assert_eq!(secret.buf.map.as_ptr().align_offset(page_size()), 0);
        // Everything past the credential is zero.
        assert!(secret.buf.map[secret.len()..].iter().all(|b| *b == 0));
    }

    #[test]
    fn the_longest_credential_fits_and_one_byte_more_does_not() {
        let mut longest = vec![b'x'; MAX_SECRET_LEN];
        assert_eq!(Secret::new(&mut longest).unwrap().len(), MAX_SECRET_LEN);

        let mut over = vec![b'x'; MAX_SECRET_LEN + 1];
        let Err(error) = Secret::new(&mut over) else {
            panic!("an over-long credential was accepted");
        };
        assert_eq!(
            error.to_string(),
            "credential is 1024 bytes; refusing anything over 1023"
        );
        assert!(over.is_empty(), "the refused bytes were not wiped");
    }

    #[test]
    fn credentials_the_scrubber_could_not_handle_are_turned_away() {
        assert!(secret_of("abcde")
            .validate()
            .unwrap_err()
            .to_string()
            .starts_with("credential is only 5 bytes. Redacting a string that short"));
        assert_eq!(
            secret_of("line\nbreak").validate().unwrap_err().to_string(),
            "credential contains a newline, which would terminate the prompt response early"
        );
        assert_eq!(
            secret_of("        ").validate().unwrap_err().to_string(),
            "credential is entirely whitespace"
        );
        assert!(secret_of("a fine one").validate().is_ok());
    }

    #[test]
    fn a_fingerprint_depends_on_the_key_and_never_shows_the_credential() {
        let secret = secret_of("fingerprinted-credential");
        let one = secret.fingerprint(&[1u8; 32]).unwrap();
        let two = secret.fingerprint(&[2u8; 32]).unwrap();
        assert_eq!(one.len(), 16, "eight bytes, as hex");
        assert_ne!(one, two);
        assert_eq!(one, secret.fingerprint(&[1u8; 32]).unwrap());
        // HMAC-SHA256 of the credential under an all-ones key, first 8 bytes.
        assert!(one.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
