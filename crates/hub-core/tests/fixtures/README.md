# Fixtures

Stored GitHub API answers (`releases/latest`) used by the tests and by `MockSource::demo()`.
Written by hand in the shape of real answers; no network is used in tests. The checksums are
SHA-256 values of the file *names* (placeholders, not of real files).

| File | What it shows |
|------|---------------|
| `musiton-build-42.json` | Musiton `build-42`, all five files with GitHub `digest` (first one in upper case), notes with CRLF |
| `no-digest.json` | Musiton `build-43`; one asset with `"digest": null`, one without the field |
| `bad-tag.json` | Tag `nightly`: not a known tag form (`BadTag`) |
| `broken.json` | Cut-off JSON (`BadJson`) |
| `ungine-v-tag.json` | Ungine `v1.2.0`: versioned file names, no digests, a `SHA256SUMS.txt` asset |
| `ungine-SHA256SUMS.txt` | The checksum list belonging to `ungine-v-tag.json` |
| `ungine-build.json` | Ungine `v1.3.0-build.57` with digests |
| `ambiton-build.json` | Ambiton `build-12`, Musiton-style file names |
| `soundify-build.json` | Soundify `build-7`: only setup and tar.gz, `"body": null` |
| `creative-hub-build-2.json` | the hub itself, `build-2`, for its own update in the demo |

Timesaver has no fixture on purpose: the demo answers "no release yet" for it.
