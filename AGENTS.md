# AGENTS.md

## Feature requests are taken end to end

A feature request is an instruction to ship the change, not just to edit code. It
is done when it is tested, committed, published as an image, and running in the
cluster. The cluster's CI cannot build Rust right now, so publish the image
directly from this devshell instead of waiting for it.

1. **Test it.** Run `just ci`: formatting, clippy, tests, a release build, and
   the lockfile and Cargo.nix checks. When the change is user-visible, also run
   the server and exercise the URL or API the request names.

2. **Commit it.** Follow the repository's commit style, one logical change per
   commit.

3. **Push the image directly.** `just image-push` builds `.#image` and pushes
   `git.shine.town/sshine/artifact` as `:latest`, `:<short-sha>`, and on a tag
   `:<version>`. It uses the credentials in `~/.config/containers/auth.json`;
   set `SKOPEO_DEST_CREDS=user:token` to override them.

4. **Roll the deployment.** The `artifact` Deployment tracks `:latest` through
   Keel (`keel.sh/policy=force`, `keel.sh/match-tag=true`). Pushing a new
   `:latest` is what gives it something to roll to; to skip Keel's five-minute
   poll, POST its native webhook from inside the cluster:

   ```sh
   kubectl run keel-poke --rm -i --restart=Never --image=curlimages/curl:latest -- \
     curl -sS -X POST http://keel.keel.svc.cluster.local:9300/v1/webhooks/native \
       -H 'Content-Type: application/json' \
       -d '{"name":"git.shine.town/sshine/artifact","tag":"latest"}'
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
