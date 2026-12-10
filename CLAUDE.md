## Recipes

Everything runs from the Nix devshell: `nix develop`.

```
just serve     # run the server against .local/
just test      # cargo test --workspace
just ci        # everything the pre-push hook checks
just image-push  # build and push the image from local
```

## The OIDC fixtures

`crates/artifact-server/tests/fixtures/` holds an RSA key pair that exists only to sign
forged JWTs in tests, and the JWKS entry matching it. The auth tests serve the JWKS
from a throwaway listener, so no test reaches zitadel.shine.town.

## The agent skill

`skills/create-artifact/SKILL.md` is the source of truth: it is embedded into the
`artifact` binary and printed by `artifact instructions`, and agency-manager
vendors the same directory. The crate carries `crates/artifact-cli/skill` as a
symlink to it so local cargo builds resolve `include_str!`; `nix/_cargo-nix.nix`
copies the real directory into the crate's sandbox source, since crate2nix
narrows each crate to its own directory and a store symlink cannot point out.
Installing the skill is `artifact instructions > …/SKILL.md`, so edit the
markdown at the repo root, never only the copy the binary prints.
