# 0102 — Installers carry GitHub's seal

**Status:** Accepted, built (2026-12-31). Decided by the product owner. Adds to
[0079](0079-releases-built-on-github.md) and [0086](0086-installer-only.md).

## Why

Gracil says that GitHub builds its installer from the public code, and nobody could check it: a
file replaced in the release, or a copy from another site, looked the same as the real one.

## What was decided

1. **Each installer GitHub builds is attested** (`actions/attest` in `release.yml`): GitHub signs the
   file's SHA-256 with the repository, the workflow and the commit it was built from. Anyone can ask
   with `gh attestation verify <installer> --repo alexpaltrc/gracil`.
2. **Trials are sealed too**, so the step is tried before a release. Their seal names the branch they
   came from, not a version's tag; `--source-ref refs/tags/vX.Y.Z` asks for a release's.
3. **The seal is made before the draft**: if it fails, no release is made.
4. **It isn't a Windows signature.** SmartScreen doesn't read it and can still warn, and it says where
   a file was built, not that the code is free of faults. Signing for Windows waits for a decision of
   its own.
