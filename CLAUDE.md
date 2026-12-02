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

`crates/artifact-cli/skill/SKILL.md` is embedded into the `artifact` binary and printed
by `artifact instructions`. Installing the skill is `artifact instructions > …/SKILL.md`,
so the markdown beside the crate is the source of truth: edit it there, never
only in the binary.
