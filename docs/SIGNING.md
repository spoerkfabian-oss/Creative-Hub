# Signed releases

Owner's decision of 2027-01-02: every update must be approved with a key that only the owner's
devices hold, and the signature must also withstand quantum computers.

Replaces the plan of 2027-01-01, which left open where the key lies. The owner chose their own
devices and not a secret on GitHub: whoever takes over the account could use that one too. The
price: no session can publish alone any more, every build waits for the owner's approval.

State: the crate `suite-signing` is built, nothing uses it yet. Until the hub checks signatures,
the best protection is two-factor sign-in for the GitHub account.

## What it protects against

| Attack | Before | With signatures |
|---|---|---|
| A download is damaged or swapped on the way | refused (SHA-256) | refused |
| Someone takes over the GitHub account or a workflow and publishes a build | **installed** | refused |
| An old, correctly signed build is offered as a new one | installed | refused: app and build number are signed |
| Bad code reaches `main` and the owner approves the build | installed | **installed**: a signature says who approved, not that the code is good |
| The owner's computer is taken over while the key is unlocked | – | **not protected** |

It does not replace a Windows certificate: the warning of Windows stays.
Nothing is encrypted: releases are public. Post-quantum *signatures* are what an update needs.

## Keys

- One key = one Ed25519 key **and** one ML-DSA-65 key (FIPS 204). Both signatures must be right.
  The crate `ml-dsa` has never been audited; with Ed25519 beside it, an error there is not enough.
- Three keys, each able to approve alone: the owner's Linux computer, a spare key on a USB stick
  that is put away, and the owner's Android phone. Every program knows all three public keys from
  its first signed build on, so losing one device does no harm.
- Secret keys are made on the device itself and stored only with a password. They never reach
  GitHub, a workflow, this repository or a Claude session. Only public keys are committed.
- A lost or stolen key is taken out of the list in the next build, signed with another key.
  Programs that were not updated since still trust it.
- If all three are lost, every user has to install the hub again by hand.

## The file `SIGNED-RELEASE.txt`

Part of every approved release, written and read by the crate `suite-signing`:

```
creative-suite-release 1
app creative-hub
build 38
file <sha256> <size> CreativeHub-setup.exe
file <sha256> <size> CreativeHub-portable.zip
signatures
<key id> <Ed25519 signature + ML-DSA-65 signature, hex>
```

- Signed are all lines before `signatures`, with the line break of the last one. Files are sorted
  by name without regard to case; there is exactly one spelling, everything else is refused.
- Key id: the first 16 hex digits of the SHA-256 of both public keys. It only says which key to
  try. Lines with unknown ids are skipped.
- Ed25519 signs `creative-suite-release`, a zero byte and the text. ML-DSA-65 signs the text with
  the context `creative-suite-release`.
- Bytes: a public key is Ed25519 (32) then ML-DSA-65 (1952); a signature is Ed25519 (64) then
  ML-DSA-65 (3309); a stored seed is 32 random bytes for each. Everything as lowercase hex.
- Ed25519 is checked strictly (`verify_strict`): `S` below the group order, and neither the key
  nor `R` of small order. Another implementation must do the same.
- Lines end with a line feed alone, also among the signatures. The file has at most 256 KB.
- File names: letters, digits, `.`, `-`, `_`; no dot first or last; none of Windows' device names.
- `crates/suite-signing/tests/data` holds a signed example that every implementation must accept.
- A program checks the signature first, then app and build number, then size and SHA-256 of the
  download. A build without the file is not installed.

## How a build gets out

1. Reviewed changes with green checks go to `main` at once, as before.
2. The workflow builds and uploads the release as a **pre-release**, so no program offers it yet.
3. The owner opens the approval program, sees the waiting builds of all apps with what is new,
   enters the password once and approves them together.
4. The approval program downloads each file, computes its SHA-256 itself, signs, uploads
   `SIGNED-RELEASE.txt` and turns the pre-release into the newest release.

## Order of the work

1. This crate, with attack tests.
2. The approval program for Linux; the owner makes the keys with it.
3. Approval on the phone, so that all three keys exist before any program trusts a fixed list.
4. The hub checks signatures. At first it only reports a missing one; once an app signs every
   release, the hub refuses that app's unsigned builds.
5. The other apps follow once it has worked in the hub for real. Ungine is written in C++ and
   needs the check there too.
