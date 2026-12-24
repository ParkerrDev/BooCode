# QR pairing review

- Use the platform certificate verifier for every connection, including
  pairing, manual connections and sync. Keep hostname verification, reject
  redirects and disable request retries.
  - Both clients used a built-in root list. A private LAN certificate
    trusted by the owner could still fail on a physical phone. The Linux
    simulator's loopback HTTP path could never exercise this case.
  - The native root loader treats iOS as a Unix certificate directory.
    The platform verifier delegates to Apple's trust evaluation on iOS.
- Keep the two addresses and the granted device key together. Choose a
  route before a request. Give the user a separate retry for the workspace
  read after pairing.
  - The phone discarded both routes when exchanging an invitation. Changing
    networks broke the session. An error loading the first workspace dropped
    the grant and the only remaining action was to redeem a spent ticket.
  - A write may have reached the server before a transport error. Never
    replay it against the other route.
- Reserve a private file in the destination directory before a desktop
  claim. Publish it without overwriting an existing profile.
  - Checking existence alone did not catch a missing parent directory or
    prove the receiving computer could write a profile.
  - If another process wins the final rename, release the unused device
    with its new key. If the grant response is lost, the client has no key
    to release. The host can still remove the device by ID.
- Limit memory-only phone grants and release them on disconnect.
  - Every fresh scan permanently consumed one of 64 shared device slots.
    Lost responses, interrupted sessions and normal disconnects all left
    credentials active after the phone forgot them.
  - A device should only release its own grant. Desktop sync profiles
    persist across restarts and keep their independent revocation model.
  - A phone session lasted at most 24 hours when this was written. Since
    December 23, 2026 a phone stays paired until it is away for 90 days or
    removed. Check expiry on every request
    and reclaim expired slots before counting the 64-device limit.

## Verification

The in-memory gateway tests exercise ticket reuse, profile races, private
file modes, device removal and expiry with all 64 slots occupied. The
Rune test covers the retry screen after a failed first read. The ARM64
build links Security.framework. A signed iPhone with a trusted local CA
is still needed to exercise HTTPS on a physical device.
