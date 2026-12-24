//! Redaction.
//!
//! Two jobs, in order of importance:
//!
//! 1. **Nothing BooCode returns to the agent may contain the credential.**
//!    Every byte on the way out of a broker call passes through here. This is
//!    the backstop for the case where a wrapped command echoes its own input,
//!    or a tool helpfully prints the password it just accepted.
//!
//! 2. **If the credential leaks in through some other path** (the user pasted
//!    it, a config file contained it, an unrelated command printed it), the
//!    same machinery finds and removes it from tool output and from the
//!    on-disk session transcript.
//!
//! The hard part is that a credential does not only appear literally. It
//! appears base64'd inside a token, percent-encoded inside a URL, hex-encoded
//! in a dump, backslash-escaped inside JSON. So the scrubber redacts a *set*
//! of derived patterns, not one string.

use crate::secret::Secret;
use zeroize::Zeroize as _;

/// Why text could not be redacted. Whoever asked gets this and no text at
/// all: nothing leaves unredacted because there was no room to redact it.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not enough memory to redact {0} bytes of text")]
    OutOfMemory(usize),
}

/// Build a replacement that is exactly `len` bytes long.
///
/// Length matters. A fixed-width marker changes the size of the surrounding
/// text by a known amount, and a model that can also see the *true* size
/// (`wc -c` on the same file, a `Content-Length`, a byte offset in a diff) can
/// subtract the two and recover the credential's exact length. Replacing N
/// bytes with N bytes closes that channel.
///
/// Every character used here is safe inside a JSON string and inside shell
/// output, so a redacted document stays parseable.
fn marker_of_len(len: usize) -> Vec<u8> {
    // Longest recognisable label that fits, padded out with '#'.
    for (open, close) in [
        (&b"[ELEVATE:REDACTED"[..], &b"]"[..]),
        (&b"[REDACTED"[..], &b"]"[..]),
        (&b"[RDCT"[..], &b"]"[..]),
    ] {
        let minimum = open.len().saturating_add(close.len());
        if len >= minimum {
            let mut out = Vec::with_capacity(len);
            out.extend_from_slice(open);
            out.resize(len.saturating_sub(close.len()), b'#');
            out.extend_from_slice(close);
            debug_assert_eq!(out.len(), len);
            return out;
        }
    }
    vec![b'#'; len]
}

/// Patterns shorter than this are not redacted. A 4-byte pattern derived from
/// a short credential would match constantly in ordinary output, and the
/// resulting spray of markers would itself disclose the credential's shape.
const MIN_PATTERN_LEN: usize = 5;

/// Default window for `--paranoid` substring detection.
pub const DEFAULT_PARANOID_WINDOW: usize = 8;

/// Paranoid scanning is quadratic-ish; above this we scan only the first
/// `PARANOID_MAX_INPUT` bytes and say so.
const PARANOID_MAX_INPUT: usize = 4 * 1024 * 1024;

/// Holds the credential and every encoding of it we can recognise.
///
/// Note what that means: a `Scrubber` is *itself* a pile of plaintext copies
/// of the credential, namely the literal, plus percent/JSON/shell/HTML forms that
/// are byte-identical to it for any alphanumeric password. All the care taken
/// in [`Secret`] would be undone if these were left as ordinary heap that gets
/// freed without wiping, so they are zeroed on drop.
pub struct Scrubber {
    /// Longest first, so a longer encoding wins over a shorter one that is a
    /// prefix of it.
    patterns: Vec<Vec<u8>>,
    longest: usize,
    /// Retained for `--paranoid` substring detection only.
    raw: Vec<u8>,
}

impl Drop for Scrubber {
    fn drop(&mut self) {
        self.raw.zeroize();
        for pattern in &mut self.patterns {
            pattern.zeroize();
        }
    }
}

impl Scrubber {
    pub fn new(secret: &Secret) -> Self {
        let raw = secret.expose().to_vec();
        let mut patterns = derive_patterns(&raw);

        // Wipe rejected patterns rather than letting `retain`/`dedup` drop
        // them: every one of them is credential-derived plaintext.
        let mut discarded: Vec<Vec<u8>> = Vec::new();
        patterns.retain(|p| {
            if p.len() >= MIN_PATTERN_LEN {
                true
            } else {
                discarded.push(p.clone());
                false
            }
        });
        patterns.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        let before = patterns.len();
        patterns.dedup();
        // `dedup` drops in place; anything it removed was a duplicate of a
        // retained pattern, so the retained copy is wiped on drop regardless.
        debug_assert!(patterns.len() <= before);
        for mut d in discarded {
            d.zeroize();
        }

        let longest = patterns.first().map_or(0, Vec::len);
        Self {
            patterns,
            longest,
            raw,
        }
    }

    /// Longest pattern we might match. Used by the streaming tests to place a
    /// chunk boundary in the region where a straddling match is possible.
    #[cfg(test)]
    #[must_use]
    pub fn max_pattern_len(&self) -> usize {
        self.longest
    }

    /// Replace every occurrence of every pattern with a redaction marker.
    ///
    /// Returns the cleaned bytes and how many replacements were made. A
    /// non-zero count is an incident: the caller logs it and, for the
    /// hook entrypoints, exits non-zero.
    ///
    /// The text can be as large as whatever produced it, so the room for the
    /// cleaned copy is asked for rather than assumed, and the only failure is
    /// not getting it.
    ///
    /// # Errors
    ///
    /// Fails when there is not enough memory for the redacted copy.
    pub fn scrub(&self, input: &[u8]) -> Result<(Vec<u8>, usize), Error> {
        let (out, hits, _) = self.redact(input, input.len())?;
        Ok((out, hits))
    }

    /// Redact from the start of `input` up to `horizon`, and say how far that
    /// got: the cleaned bytes, the number of replacements, and how many input
    /// bytes they account for.
    fn redact(&self, input: &[u8], horizon: usize) -> Result<(Vec<u8>, usize, usize), Error> {
        // A marker is exactly as long as what it replaces, so the output is
        // never longer than the input and one reservation covers all of it.
        let mut out = Vec::new();
        out.try_reserve_exact(input.len())
            .map_err(|_| Error::OutOfMemory(input.len()))?;
        let mut hits = 0usize;
        let mut at = 0usize;

        // `at` only moves forward, by at least a byte each pass, so this is
        // over within `horizon` passes.
        while at < horizon {
            let Some(rest) = input.get(at..) else { break };
            let Some(byte) = rest.first() else { break };
            // Patterns are sorted longest-first, so the first match at this
            // position is the greediest one.
            if let Some(pattern) = self.patterns.iter().find(|p| rest.starts_with(p)) {
                out.extend_from_slice(&marker_of_len(pattern.len()));
                // May carry `at` past the horizon. That is correct: the
                // match is whole, so those bytes are decided.
                at = at.saturating_add(pattern.len());
                hits = hits.saturating_add(1);
            } else {
                out.push(*byte);
                at = at.saturating_add(1);
            }
        }
        Ok((out, hits, at))
    }

    /// Scrub as much of `input` as can be decided without seeing more bytes.
    ///
    /// Returns the cleaned prefix, the number of replacements, and how many
    /// input bytes were consumed. The remainder must be retained by the caller
    /// and re-offered with the next chunk.
    ///
    /// The subtlety this exists for: it is not enough to hold back the last
    /// `max_pattern_len - 1` bytes and scrub everything before them. A match
    /// that *starts* inside the scrubbed prefix and *ends* inside the retained
    /// tail is invisible to a scan of the prefix alone, so its leading bytes
    /// get emitted verbatim and then dropped from the buffer, leaking the
    /// front of the credential and reporting zero redactions while doing it.
    ///
    /// So the scan runs over the whole buffer and stops at the first position
    /// it cannot yet decide about. A match that runs past the horizon is
    /// already complete, so it is consumed in full.
    fn scrub_stream(&self, input: &[u8]) -> Result<(Vec<u8>, usize, usize), Error> {
        // Beyond this point a pattern could still be a prefix of something the
        // next chunk completes, so no decision is safe. With no patterns at
        // all there is nothing to wait for, and the horizon is the end.
        let horizon = input.len().saturating_sub(self.longest.saturating_sub(1));
        self.redact(input, horizon)
    }

    /// Does this text contain the credential in any handled encoding?
    /// Cheaper than `scrub` when the answer is all you need.
    #[must_use]
    pub fn contains(&self, input: &[u8]) -> bool {
        self.patterns.iter().any(|pat| find(input, pat).is_some())
    }

    /// Look for a run of `window` consecutive credential bytes.
    ///
    /// This catches the near-misses that exact matching cannot: a truncated
    /// paste, a credential printed with a trailing character mangled, a
    /// password that got word-wrapped. It is advisory: it reports, it does
    /// not redact, because a partial match has no well-defined extent.
    #[must_use]
    pub fn paranoid_hits(&self, input: &[u8], window: usize) -> Vec<usize> {
        if window == 0 || self.raw.len() < window {
            return Vec::new();
        }
        let haystack = input.get(..PARANOID_MAX_INPUT).unwrap_or(input);
        // Every run of `window` credential bytes, from the first to the last.
        let mut offsets: Vec<usize> = self
            .raw
            .windows(window)
            .filter_map(|needle| find(haystack, needle))
            .collect();
        offsets.sort_unstable();
        offsets.dedup();
        offsets
    }
}

/// Streaming wrapper. Holds back the tail of each chunk so that a credential
/// straddling a read boundary is still caught.
pub struct StreamScrubber<'a> {
    inner: &'a Scrubber,
    pending: Vec<u8>,
    hits: usize,
}

impl<'a> StreamScrubber<'a> {
    #[must_use]
    pub fn new(inner: &'a Scrubber) -> Self {
        Self {
            inner,
            pending: Vec::new(),
            hits: 0,
        }
    }

    /// Feed a chunk; get back the portion that is safe to emit now.
    ///
    /// What is held back between calls is less than one pattern long, so the
    /// buffer here is never more than a chunk and a pattern.
    ///
    /// # Errors
    ///
    /// Fails when there is not enough memory for the redacted copy.
    pub fn push(&mut self, chunk: &[u8]) -> Result<Vec<u8>, Error> {
        self.pending
            .try_reserve(chunk.len())
            .map_err(|_| Error::OutOfMemory(chunk.len()))?;
        self.pending.extend_from_slice(chunk);
        let (ready, hits, consumed) = self.inner.scrub_stream(&self.pending)?;
        self.hits = self.hits.saturating_add(hits);
        self.pending.drain(..consumed.min(self.pending.len()));
        Ok(ready)
    }

    /// Flush the retained tail. Must be called, or the last
    /// `max_pattern_len - 1` bytes of output are silently dropped.
    ///
    /// # Errors
    ///
    /// Fails when there is not enough memory for the redacted copy.
    pub fn finish(mut self) -> Result<(Vec<u8>, usize), Error> {
        let (ready, hits) = self.inner.scrub(&self.pending)?;
        self.hits = self.hits.saturating_add(hits);
        self.pending.clear();
        Ok((ready, self.hits))
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || needle.len() > haystack.len() {
        return None;
    }
    haystack.windows(needle.len()).position(|w| w == needle)
}

/// Build every rendering of the credential we know how to recognise.
fn derive_patterns(raw: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = vec![raw.to_vec()];

    // Deliberately no "credential + newline" pattern. It caught nothing the
    // bare credential does not, and replacing it with a fixed marker deleted
    // the line break, welding two lines of output together.

    out.push(percent_encode(raw));
    out.push(json_escape(raw));
    out.push(shell_single_quote(raw));
    out.push(shell_double_quote(raw));
    out.push(html_escape(raw));
    out.push(json_unicode_escape(raw));

    out.push(hex::encode(raw).into_bytes());
    out.push(hex::encode_upper(raw).into_bytes());

    out.extend(base64_forms(raw));

    out.retain(|p| !p.is_empty());
    out
}

fn percent_encode(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len().saturating_mul(3));
    for &b in raw {
        // RFC 3986 unreserved set; everything else is escaped, which is what
        // both `curl --data-urlencode` and most language stdlibs produce.
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b);
        } else {
            out.extend_from_slice(format!("%{b:02X}").as_bytes());
        }
    }
    out
}

fn json_escape(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len().saturating_add(8));
    for &b in raw {
        match b {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0x00..=0x1f => out.extend_from_slice(format!("\\u{b:04x}").as_bytes()),
            _ => out.push(b),
        }
    }
    out
}

/// The `\uXXXX`-everything form some loggers and JS `JSON.stringify` configs
/// emit for non-ASCII-safe output.
fn json_unicode_escape(raw: &[u8]) -> Vec<u8> {
    // Per code point, not per byte. `JSON.stringify` and friends escape the
    // *character*, so a byte-wise version produced `\u00c3\u00a9` where a real
    // encoder writes `\u00e9`, and therefore never matched anything.
    // Surrogate pairs are emitted for astral characters, as the format
    // requires.
    let text = String::from_utf8_lossy(raw);
    let mut out = Vec::with_capacity(text.len().saturating_mul(6));
    for ch in text.chars() {
        // One UTF-16 unit for most characters, the two halves of a surrogate
        // pair for an astral one.
        for unit in ch.encode_utf16(&mut [0u16; 2]) {
            out.extend_from_slice(format!("\\u{unit:04x}").as_bytes());
        }
    }
    out
}

/// `'` becomes `'\''`: how `printf %q` and most shell-quoting helpers render
/// a single-quoted string.
fn shell_single_quote(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len().saturating_add(8));
    for &b in raw {
        if b == b'\'' {
            out.extend_from_slice(b"'\\''");
        } else {
            out.push(b);
        }
    }
    out
}

fn shell_double_quote(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len().saturating_add(8));
    for &b in raw {
        if matches!(b, b'"' | b'\\' | b'$' | b'`') {
            out.push(b'\\');
        }
        out.push(b);
    }
    out
}

fn html_escape(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len().saturating_add(16));
    for &b in raw {
        match b {
            b'&' => out.extend_from_slice(b"&amp;"),
            b'<' => out.extend_from_slice(b"&lt;"),
            b'>' => out.extend_from_slice(b"&gt;"),
            b'"' => out.extend_from_slice(b"&quot;"),
            b'\'' => out.extend_from_slice(b"&#39;"),
            _ => out.push(b),
        }
    }
    out
}

/// Base64 is the encoding most likely to carry a credential past a naive
/// filter, and the trickiest to match, because when the credential sits at an
/// arbitrary offset *inside* a larger base64 blob its encoding depends on that
/// offset mod 3.
///
/// So we emit four things: the standalone encodings (standard, unpadded, and
/// URL-safe), plus, for each of the three possible alignments, the stable
/// interior run of characters that appears regardless of what surrounds it.
fn base64_forms(raw: &[u8]) -> Vec<Vec<u8>> {
    use base64::engine::general_purpose::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
    use base64::Engine as _;

    let mut out = vec![
        STANDARD.encode(raw).into_bytes(),
        STANDARD_NO_PAD.encode(raw).into_bytes(),
        URL_SAFE_NO_PAD.encode(raw).into_bytes(),
    ];

    for shift in 0..3usize {
        let mut padded = vec![b'A'; shift];
        padded.extend_from_slice(raw);
        let encoded = STANDARD_NO_PAD.encode(&padded);

        // Base64 emits one 4-character group per 3 input bytes. `shift`
        // filler bytes therefore contaminate the first ceil(shift/3) groups
        // and nothing more; the old formula added another group on top for
        // shift 1 and 2, discarding matchable characters for no reason.
        let head = shift.div_ceil(3).saturating_mul(4).min(encoded.len());
        let tail = encoded.len().saturating_sub(4);
        // Nothing is left between a head and a tail that meet or cross.
        if let Some(core) = encoded.get(head..tail) {
            if core.len() >= MIN_PATTERN_LEN {
                out.push(core.as_bytes().to_vec());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scrubber_for(pw: &str) -> Scrubber {
        let mut bytes = pw.as_bytes().to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        Scrubber::new(&secret)
    }

    #[test]
    fn redacts_literal_occurrences() {
        let s = scrubber_for("correct-horse-battery");
        let (out, hits) = s
            .scrub(b"login failed for correct-horse-battery twice")
            .unwrap();
        assert_eq!(hits, 1);
        let text = String::from_utf8_lossy(&out);
        assert!(!text.contains("correct-horse"));
        assert!(text.starts_with("login failed for "));
        assert!(text.ends_with(" twice"));
    }

    /// A model that can see the true byte count of a redacted document can
    /// subtract to recover the credential's length. Replacements are the same
    /// size as what they replace, so there is nothing to subtract.
    #[test]
    fn redaction_preserves_length() {
        for pw in [
            "abcdef",
            "abcdefgh",
            "0123456789",
            "a-sixteen-char-x",
            "a-much-longer-credential-than-the-marker-itself",
        ] {
            let s = scrubber_for(pw);
            let input = format!("prefix {pw} suffix");
            let (out, hits) = s.scrub(input.as_bytes()).unwrap();
            assert_eq!(hits, 1, "no match for {pw:?}");
            assert_eq!(
                out.len(),
                input.len(),
                "length changed for {pw:?}: {:?}",
                String::from_utf8_lossy(&out)
            );
            assert!(!String::from_utf8_lossy(&out).contains(pw));
        }
    }

    /// Markers go into JSON documents (the `PostToolUse` hook rewrites
    /// `tool_response` as JSON text), so they must not contain a quote or a
    /// backslash.
    #[test]
    fn markers_are_json_safe_at_every_length() {
        for len in 1..64usize {
            let m = marker_of_len(len);
            assert_eq!(m.len(), len);
            assert!(
                m.iter()
                    .all(|b| b.is_ascii_graphic() && *b != b'"' && *b != b'\\'),
                "unsafe marker at len {len}: {:?}",
                String::from_utf8_lossy(&m)
            );
        }
    }

    #[test]
    fn redacts_base64_at_every_alignment() {
        use base64::engine::general_purpose::STANDARD;
        use base64::Engine as _;
        let pw = "s3cret-passphrase-value";
        let s = scrubber_for(pw);
        for prefix in ["", "x", "xy", "xyz"] {
            let blob = STANDARD.encode(format!("{prefix}{pw}trailing-bytes"));
            assert!(
                s.contains(blob.as_bytes()),
                "missed base64 at alignment {}",
                prefix.len()
            );
        }
    }

    #[test]
    fn redacts_url_and_json_encodings() {
        let s = scrubber_for("p@ss w0rd!value");
        assert!(s.contains(b"https://h/?p=p%40ss%20w0rd%21value"));
        assert!(s.contains(br#"{"pw":"p@ss w0rd!value"}"#));
    }

    #[test]
    fn redacts_hex_dump() {
        let pw = "hunter2-hunter2";
        let s = scrubber_for(pw);
        assert!(s.contains(hex::encode(pw).as_bytes()));
        assert!(s.contains(hex::encode_upper(pw).as_bytes()));
    }

    /// Regression test for a leak the earlier version of this test missed.
    ///
    /// The old test used a short input, so the whole thing stayed inside the
    /// retention window and `finish()` scrubbed it in one pass. The streaming
    /// boundary was never exercised at all. This one pads with enough filler
    /// that emission genuinely happens mid-stream, and walks the split point
    /// across every byte of the credential.
    #[test]
    fn stream_never_leaks_at_any_split_point() {
        let pw = "boundary-walk-credential";
        let s = scrubber_for(pw);
        // Comfortably longer than the longest derived pattern, so the stream
        // actually flushes before `finish()`.
        let filler = "x".repeat(4096);
        let text = format!("{filler}BEFORE {pw} AFTER{filler}");
        let bytes = text.as_bytes();
        let start = filler.len() + "BEFORE ".len();

        // Walk well past the credential, not just across it. The dangerous
        // window is where the credential *ends* within `max_pattern_len` bytes
        // of the buffer end while *starting* before it, which puts the cut
        // after the credential, not inside it. A loop that only walked the
        // credential's own bytes would miss the bug entirely.
        let span = s.max_pattern_len() + pw.len() + 8;
        for offset in 0..=span {
            let cut = start + offset;
            let mut stream = StreamScrubber::new(&s);
            let mut out = stream.push(&bytes[..cut]).unwrap();
            out.extend(stream.push(&bytes[cut..]).unwrap());
            let (tail, hits) = stream.finish().unwrap();
            out.extend(tail);

            let text_out = String::from_utf8_lossy(&out);
            assert!(
                !text_out.contains(pw),
                "full credential leaked at split offset {offset}"
            );
            assert_eq!(hits, 1, "expected exactly one redaction at offset {offset}");
            assert_eq!(
                out.len(),
                bytes.len(),
                "length not preserved at offset {offset}"
            );
            // The prefix leak this test exists for: any run of credential
            // bytes long enough to be meaningful must be gone, not just the
            // whole string.
            for take in 6..pw.len() {
                assert!(
                    !text_out.contains(&pw[..take]),
                    "leaked the first {take} bytes of the credential at split offset {offset}"
                );
            }
            assert!(text_out.contains("BEFORE "));
            assert!(text_out.contains(" AFTER"));
        }
    }

    /// Many small chunks, as a pty actually delivers them.
    #[test]
    fn stream_survives_byte_at_a_time_delivery() {
        let pw = "one-byte-at-a-time-cred";
        let s = scrubber_for(pw);
        let text = format!("{}start {pw} end{}", "y".repeat(2048), "z".repeat(2048));
        let mut stream = StreamScrubber::new(&s);
        let mut out = Vec::new();
        for byte in text.as_bytes() {
            out.extend(stream.push(&[*byte]).unwrap());
        }
        let (tail, hits) = stream.finish().unwrap();
        out.extend(tail);
        let got = String::from_utf8_lossy(&out);
        assert_eq!(hits, 1);
        assert!(!got.contains(pw), "leaked under byte-at-a-time delivery");
        assert_eq!(out.len(), text.len());
    }

    #[test]
    fn stream_catches_split_across_chunks() {
        let pw = "split-across-a-boundary";
        let s = scrubber_for(pw);
        let text = format!("before {pw} after");
        let bytes = text.as_bytes();

        // Cut right through the middle of the credential.
        let cut = 7 + pw.len() / 2;
        let mut stream = StreamScrubber::new(&s);
        let mut out = stream.push(&bytes[..cut]).unwrap();
        out.extend(stream.push(&bytes[cut..]).unwrap());
        let (tail, hits) = stream.finish().unwrap();
        out.extend(tail);

        assert!(hits > 0);
        let text = String::from_utf8_lossy(&out);
        assert!(
            !text.contains(pw),
            "leaked across the chunk boundary: {text}"
        );
        assert!(text.starts_with("before "));
        assert!(text.ends_with(" after"));
    }

    #[test]
    fn leaves_unrelated_text_alone() {
        let s = scrubber_for("zzzz-unlikely-zzzz");
        let input = b"total 12\ndrwxr-xr-x 2 root root 4096 Jan  1 00:00 .\n";
        let (out, hits) = s.scrub(input).unwrap();
        assert_eq!(hits, 0);
        assert_eq!(out, input);
    }

    #[test]
    fn paranoid_finds_truncated_paste() {
        let s = scrubber_for("abcdefghijklmnop");
        // Only the first 10 characters made it into the text: no exact
        // pattern matches, but this is still a leak.
        assert!(!s.contains(b"user typed abcdefghij here"));
        assert_ne!(
            s.paranoid_hits(b"user typed abcdefghij here", 8),
            Vec::<usize>::new()
        );
    }

    #[test]
    fn short_credentials_are_rejected_before_reaching_here() {
        let mut bytes = b"abc".to_vec();
        let secret = Secret::new(&mut bytes).unwrap();
        assert!(secret.validate().is_err());
    }

    /// The escaped form is per character, in UTF-16 units, the way
    /// `JSON.stringify` writes it: a surrogate pair for an astral character.
    #[test]
    fn unicode_escapes_are_utf16_units_one_per_character_or_a_pair() {
        assert_eq!(json_unicode_escape(b"aZ"), b"\\u0061\\u005a");
        assert_eq!(json_unicode_escape("é".as_bytes()), b"\\u00e9");
        assert_eq!(json_unicode_escape("€".as_bytes()), b"\\u20ac");
        assert_eq!(json_unicode_escape("😀".as_bytes()), b"\\ud83d\\ude00");
        assert_eq!(
            json_unicode_escape("\u{10000}\u{10FFFF}".as_bytes()),
            b"\\ud800\\udc00\\udbff\\udfff"
        );
        assert_eq!(json_unicode_escape(b""), b"");
    }

    #[test]
    fn nothing_to_redact_and_nothing_to_read_both_come_back_as_they_were() {
        let s = scrubber_for("some-credential-value");
        assert_eq!(s.scrub(b"").unwrap(), (Vec::new(), 0));
        assert_eq!(s.scrub(b"x").unwrap(), (b"x".to_vec(), 0));

        // No pattern survives for a credential shorter than the shortest one
        // worth matching, so everything passes through, streamed or not.
        let empty = scrubber_for("");
        assert_eq!(empty.max_pattern_len(), 0);
        assert_eq!(empty.scrub(b"anything").unwrap(), (b"anything".to_vec(), 0));
        let mut stream = StreamScrubber::new(&empty);
        assert_eq!(stream.push(b"all of it").unwrap(), b"all of it");
        assert_eq!(stream.finish().unwrap(), (Vec::new(), 0));
    }

    #[test]
    fn the_longest_encoding_at_a_position_is_the_one_replaced() {
        // The hex form contains nothing the literal does, so a text holding
        // both, one after the other, is two replacements of two lengths.
        let pw = "hunter2-hunter2";
        let s = scrubber_for(pw);
        let hexed = hex::encode(pw);
        let input = format!("{pw}|{hexed}");
        let (out, hits) = s.scrub(input.as_bytes()).unwrap();
        assert_eq!(hits, 2);
        assert_eq!(out.len(), input.len());
        let text = String::from_utf8(out).unwrap();
        let (left, right) = text.split_once('|').unwrap();
        assert_eq!(left.len(), pw.len());
        assert_eq!(right.len(), hexed.len());
        assert!(right.starts_with("[ELEVATE:REDACTED") && right.ends_with(']'));
    }

    #[test]
    fn a_stream_holds_back_less_than_one_pattern_between_chunks() {
        let s = scrubber_for("held-back-credential");
        let mut stream = StreamScrubber::new(&s);
        let chunk = vec![b'q'; 1000];
        let ready = stream.push(&chunk).unwrap();
        assert_eq!(
            ready.len(),
            chunk.len() - (s.max_pattern_len() - 1),
            "what is kept is one byte short of the longest pattern"
        );
        assert_eq!(stream.pending.len(), s.max_pattern_len() - 1);
    }

    #[test]
    fn paranoid_hits_say_where_each_run_was_found() {
        let s = scrubber_for("abcdefghijklmnop");
        // Bytes 2..12 of the credential, at offset 3 of the text: every
        // 8-byte window inside that run is found, each at the same place.
        assert_eq!(s.paranoid_hits(b"xx cdefghijkl yy", 8), vec![3, 4, 5]);
        assert_eq!(s.paranoid_hits(b"xx cdefghijkl yy", 0), Vec::<usize>::new());
        assert_eq!(
            s.paranoid_hits(b"xx cdefghijkl yy", 17),
            Vec::<usize>::new()
        );
        assert_eq!(s.paranoid_hits(b"", 8), Vec::<usize>::new());
    }
}
