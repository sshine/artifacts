# AGENTS.md

## Deploying

When asked to deploy, deploy the container image, not individual crates. Bump the
patch version of the workspace package (`[workspace.package].version` in
`Cargo.toml`) unless explicitly told to bump major/minor or a specific version;
all crates inherit the workspace version. `just bump <version>` updates
`Cargo.toml`, `Cargo.lock`, `Cargo.nix`, and `chart/artifact/Chart.yaml`.

Run `just ci`, then `just image-push` to build and push the image to
`cr.shine.town/sshine/artifact` (tags `:latest`, the short sha, and the version
when on a git tag; skopeo auth comes from the containers auth file). CI is
stripped and builds nothing. Commit and push to GitHub. If the chart changed,
vendor it into kubenix-cluster and deploy `apps/artifacts.nix`; Keel rolls
`:latest` on its poll.

## Feature requests are taken end to end

A feature request is an instruction to ship the change, not just to edit code. It
is done when it is tested, committed, published as an image, and running in the
cluster.

1. **Test it.** Run `just ci`: formatting, clippy, tests, a release build, and
   the lockfile and Cargo.nix checks. When the change is user-visible, also run
   the server and exercise the URL or API the request names.

2. **Commit it.** Follow the repository's commit style, one logical change per
   commit.

3. **Push the image directly.** Follow the Deploying section above:
   `just image-push` pushes `cr.shine.town/sshine/artifact`.

4. **Roll the deployment.** The `artifact` Deployment tracks `:latest` through
   Keel (`keel.sh/policy=force`, `keel.sh/match-tag=true`). Pushing a new
   `:latest` is what gives it something to roll to; to skip Keel's five-minute
   poll, POST its native webhook from inside the cluster:

   ```sh
   kubectl run keel-poke --rm -i --restart=Never --image=curlimages/curl:latest -- \
     curl -sS -X POST http://keel.keel.svc.cluster.local:9300/v1/webhooks/native \
       -H 'Content-Type: application/json' \
       -d '{"name":"cr.shine.town/sshine/artifact","tag":"latest"}'
   ```

   `kubectl` here is the cluster's ZITADEL-authenticated command: the kubenix
   devshell's `kubectl`, or `KUBECONFIG=~/Projects/kubenix-cluster/kubenix-cluster/zitadel.kubeconfig`
   with `kubectl-oidc_login` on `PATH`.

5. **Verify the roll and the request.** Wait for the rollout, then check the live
   URL or API the feature request named:

   ```sh
   kubectl -n artifact rollout status deploy/artifact
   curl -fSs https://artifact.shine.town/…
   ```

   A pushed image behind a Deployment still running the old digest is not done.
