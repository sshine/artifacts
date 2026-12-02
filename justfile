image_name := "git.shine.town/sshine/artifact"
chart := "chart/artifact"
# Under charts/ rather than beside the image: helm push appends the chart name, which is
# also the image name, so both would write tags into one OCI repository.
chart_registry := "oci://git.shine.town/sshine/charts"

_list:
    @just --list --unsorted

# Format every file treefmt knows
fmt:
    treefmt

# Check formatting without changing anything
fmt-check:
    treefmt --fail-on-change --no-cache

# Run clippy over everything
lint:
    cargo clippy --all-targets --all-features -- -D warnings

# Run the tests
test:
    cargo test --workspace --all-features

# Build release
build:
    cargo build --release --all-features

# Generate documentation
doc *args='':
    cargo doc --no-deps --all-features {{ args }}

# Verify Cargo.lock is in step with the manifests
lock-check:
    cargo metadata --locked --format-version 1 > /dev/null

# Regenerate Cargo.nix from the manifests (crate2nix builds one derivation per crate)
crate2nix:
    crate2nix generate

# Verify Cargo.nix is in step with the manifests
#
# Committed rather than generated at evaluation time, so evaluation stays fast
# and the file is reviewable, at the cost of a regeneration step that this check
# is what catches.
crate2nix-check:
    #!/usr/bin/env bash
    set -euo pipefail
    before=$(sha256sum Cargo.nix)
    crate2nix generate >/dev/null
    if [ "$before" != "$(sha256sum Cargo.nix)" ]; then
      echo "Cargo.nix is out of step with Cargo.toml/Cargo.lock; run \`just crate2nix\`" >&2
      exit 1
    fi

# Bump the version in the manifests and chart, then regenerate Cargo.lock and Cargo.nix
bump version:
    #!/usr/bin/env bash
    set -euo pipefail

    # Hand-written versions live in three places: [workspace.package], the artifact-*
    # pins in [workspace.dependencies], and the chart's version/appVersion.
    # Cargo.lock and Cargo.nix derive from them, so this edits the three and
    # regenerates the two.
    version={{ quote(version) }}
    # Release tags carry a `v`; accept both `just bump 0.1.3` and `just bump v0.1.3`.
    version="${version#v}"
    if ! [[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.-]+)?(\+[0-9A-Za-z.-]+)?$ ]]; then
      echo "not a semantic version: $version" >&2
      exit 1
    fi

    # Section-scoped: an unanchored s/version/ would also rewrite the dependency
    # versions in [workspace.dependencies], which are other projects'.
    sed -i -E \
      "/^\[workspace\.package\]/,/^\[/ s/^version = \"[^\"]*\"/version = \"$version\"/" \
      Cargo.toml
    sed -i -E \
      "/^\[workspace\.dependencies\]/,/^\[/ s/^(artifact-[a-z-]+ = [{] version = \")[^\"]*/\1$version/" \
      Cargo.toml

    # appVersion is the image tag the chart deploys when values.yaml leaves tag empty,
    # so it has to name the release being tagged.
    sed -i -E \
      "s/^version: .*/version: $version/; s/^appVersion: .*/appVersion: \"$version\"/" \
      chart/artifact/Chart.yaml

    # Cargo.lock records the members' versions; cargo rewrites those entries
    # without resolving any third-party dependency again.
    cargo metadata --format-version 1 > /dev/null
    # The generated file the pre-push hook compares, so regenerate it now rather
    # than discover it at push time.
    crate2nix generate

    git diff --stat -- Cargo.toml Cargo.lock Cargo.nix chart/artifact/Chart.yaml
    echo "bumped to $version"

# Run CI checks locally
ci: fmt-check lint test build lock-check crate2nix-check
    @echo "All CI checks passed!"

# --- running ------------------------------------------------------------------

# Run the server against .local/, with no identity provider to log in at
serve *args='':
    ARTIFACT_DATA_DIR="$PWD/.local" ARTIFACT_BASE_URL="http://127.0.0.1:8080" \
    cargo run -p artifact-server -- serve \
      --bind 127.0.0.1:8080 --health-bind 127.0.0.1:9091 {{ args }}

# Print the skill an agent installs (`artifact instructions`)
instructions:
    cargo run -q -p artifact-cli -- instructions

# --- image --------------------------------------------------------------------

# Build the OCI image (a script that streams a tarball on stdout)
image:
    nix build .#image -o image

# Build the image and load it into the local docker daemon
image-load: image
    ./image | docker load

# SKOPEO_DEST_CREDS ("user:token") is consumed when set; absent, skopeo falls back to
# ambient auth from ~/.config/containers/auth.json.
#
# The local route to a published image: the Forgejo runner builds Rust happily,
# but the cluster has better things to do with its CPU hours, and this is the
# same derivation either way.

# Push the image as :latest, :<short-sha>, and :<tag> when on a tag
image-push: image
    #!/usr/bin/env bash
    set -euo pipefail
    args=()
    if [ -n "${SKOPEO_DEST_CREDS:-}" ]; then
      args=(--dest-creds "$SKOPEO_DEST_CREDS")
    fi
    tags="latest $(git rev-parse --short HEAD)"
    if git describe --exact-match --tags HEAD >/dev/null 2>&1; then
      tags="$tags $(git describe --exact-match --tags HEAD | sed 's/^v//')"
    fi
    # streamLayeredImage writes the tarball to stdout rather than the store, so
    # this re-runs the stream per tag instead of materialising a few hundred MB.
    for tag in $tags; do
      echo "pushing {{ image_name }}:$tag"
      ./image | skopeo copy --insecure-policy "${args[@]}" \
        docker-archive:/dev/stdin "docker://{{ image_name }}:$tag"
    done

# --- chart --------------------------------------------------------------------

# Lint the chart, and fail on any object that renders without a namespace
chart-lint:
    #!/usr/bin/env bash
    set -euo pipefail
    helm lint {{ chart }} \
      --set oidc.issuer=https://zitadel.shine.town \
      --set oidc.audience=lint
    helm template lint-release {{ chart }} \
      --set oidc.issuer=https://zitadel.shine.town \
      --set oidc.audience=lint > /dev/null
    # Every object must state its namespace. `helm install` supplies one, but
    # kubenix renders the chart and applies the manifest itself, so an object
    # without one is created wherever kubectl happens to point. Every optional
    # template is switched on here, because the one that regresses is the one
    # nothing renders by default.
    missing=$(helm template ns-check {{ chart }} --namespace ns-check \
      --set oidc.issuer=https://zitadel.shine.town \
      --set oidc.audience=lint \
      --set serviceAccount.create=true \
      --set serviceMonitor.enabled=true \
      | yq --no-doc 'select(.metadata.namespace == null) | .kind + "/" + .metadata.name')
    if [ -n "$missing" ]; then
      echo "these objects render without a namespace:" >&2
      echo "$missing" >&2
      exit 1
    fi

# The chart and the binary are separate artifacts with no compiler between them,
# so without this a renamed flag ships and is discovered as a CrashLoopBackOff.

# Feed the chart's rendered arguments to the binary, and fail if it rejects them.
# No initContainers loop: the chart has none, because the server applies its own
# SQLite migrations at startup — one replica, one writer, no half-migrated
# schema behind a Service while a second container migrates it.
chart-args-check:
    #!/usr/bin/env bash
    set -euo pipefail
    workdir=$(mktemp -d)
    trap 'rm -rf "$workdir"' EXIT

    # nix build rather than cargo build: the release job builds this same
    # derivation for the image, so here it is a store hit.
    binary="$(nix build .#artifact-server --no-link --print-out-paths)/bin/artifact-server"

    helm template check {{ chart }} --namespace check \
      --set oidc.issuer=https://zitadel.shine.town \
      --set oidc.audience=check > "$workdir/rendered.yaml"

    for kind in containers; do
      mapfile -t argv < <(yq --no-doc \
        "select(.kind == \"Deployment\") | .spec.template.spec.$kind[0] | (.command[], .args[])" \
        "$workdir/rendered.yaml")
      [ "${#argv[@]}" -gt 0 ] || { echo "no $kind args rendered" >&2; exit 1; }
      printf '%s renders:\n' "$kind"
      printf '  %s\n' "${argv[@]}"
      # The first element is the binary path inside the image; drop it and hand
      # the rest to the binary that is actually here.
      "$binary" "${argv[@]:1}" --check-config
    done

# Package the chart into dist/
chart-package: chart-lint chart-args-check
    rm -rf dist && mkdir -p dist
    helm package {{ chart }} --destination dist

# Push the chart to the OCI registry (HELM_REGISTRY_USER/PASSWORD in CI)
chart-push: chart-package
    #!/usr/bin/env bash
    set -euo pipefail
    if [ -n "${HELM_REGISTRY_PASSWORD:-}" ]; then
      echo "$HELM_REGISTRY_PASSWORD" | helm registry login git.shine.town \
        --username "${HELM_REGISTRY_USER:-forgejo_admin}" --password-stdin
    fi
    helm push dist/*.tgz {{ chart_registry }}

# FORGEJO_TOKEN needs write:repository. The local runner exports it from the
# repository secret only for the job; a by-hand run can pass it in the shell.

# Create or update the Forgejo release for a tag and attach the packaged chart.
release tag:
    #!/usr/bin/env bash
    set -euo pipefail
    host="${FORGEJO_URL:-https://git.shine.town}"
    repo="${FORGEJO_REPO:-sshine/artifact}"
    : "${FORGEJO_TOKEN:?set FORGEJO_TOKEN to a token with write:repository}"
    command -v fj >/dev/null || { echo "fj is not on PATH" >&2; exit 1; }

    if ! compgen -G "dist/*.tgz" >/dev/null; then
      just chart-package
    fi

    # Keep the release token out of the real fj login. A throwaway HOME also
    # makes this recipe safe to repeat: the temp keys file disappears on exit.
    home=$(mktemp -d)
    trap 'rm -rf "$home"' EXIT
    export HOME="$home"
    # fj follows XDG_DATA_HOME/XDG_CONFIG_HOME when set. Pin both at the temp
    # home too, or this would overwrite the real fj login on such a host.
    export XDG_DATA_HOME="$home/.local/share"
    export XDG_CONFIG_HOME="$home/.config"
    printf '%s' "$FORGEJO_TOKEN" | fj auth add-token --host "$host"

    body="Local release $tag, built in a devshell rather than on the cluster."
    if fj release view "$tag" --by-tag -H "$host" -r "$repo" >/dev/null 2>&1; then
      fj release edit "$tag" -H "$host" -r "$repo" --body "$body"
    else
      fj release create "$tag" --tag "$tag" -H "$host" -r "$repo" --body "$body"
    fi

    for asset in dist/*.tgz; do
      [ -e "$asset" ] || continue
      if fj release asset create "$tag" "$asset" -H "$host" -r "$repo" 2>/dev/null; then
        echo "uploaded $(basename "$asset")"
      else
        echo "kept existing asset $(basename "$asset")" >&2
      fi
    done

# Clean build artifacts
clean:
    cargo clean
    rm -rf dist image .local image.tar.gz
