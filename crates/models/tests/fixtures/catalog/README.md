# Catalog Refresh test fixture

`test.pub`, `models.json` and `models.json.minisig` were made with a throwaway
Ed25519 key in minisign's prehashed format. The secret key was discarded. They
exist only so the Refresh path (signature check, then sequence check) can be
tested; the app never trusts this key.

`min-app-version.pub` (0.5.0) is a second throwaway key made the same way, for the
`minAppVersion` tests: it signs `needs-newer-app.json` (a catalog this build can read,
for harnessUI 99.0.0), `unreadable-min-version.json` (`minAppVersion` is not a version)
and `newer-schema.json` (schema version 2, for harnessUI 99.0.0). Each signature is the
file beside it with `.minisig` added. Its secret key was never written down either.
Every name, repository, hash and number in those three catalogs is made up.
