# What `nix flake check` runs, each in its own sandbox.
{ ... }:
{
  perSystem =
    { pkgs, lib, ... }:
    let
      cargoNix = pkgs.callPackage ./_cargo-nix.nix { } { };
      wat-server = cargoNix.workspaceMembers.wat-server.build;
      wat-cli = cargoNix.workspaceMembers.wat-cli.build;
    in
    {
      checks = {
        inherit wat-server;

        # Lints, cached. Without this CI builds the workspace once for clippy
        # and once for the tests.
        clippy = pkgs.callPackage ./_clippy.nix { };

        # A green build says nothing about whether the binary starts.
        # --check-config parses and validates everything and exits before
        # opening a socket or touching the identity provider, so this catches a
        # broken wrapper or a flag that no longer exists. The arguments are the
        # ones the chart renders, which is what the pod would hand it.
        wat-server-starts =
          pkgs.runCommand "wat-server-starts"
            {
              nativeBuildInputs = [ wat-server ];
              meta.description = "The server accepts the chart's arguments";
            }
            ''
              wat-server serve \
                --bind=0.0.0.0:8080 --health-bind=0.0.0.0:9090 \
                --base-url=https://wat.shine.town --data-dir=/data \
                --oidc-issuer=https://zitadel.shine.town --oidc-audience=wat \
                --check-config
              touch $out
            '';

        # Same story for the CLI, plus the two subcommands that print rather
        # than talk: the skill an agent installs is served from here, so it
        # must survive the build.
        wat-cli-starts =
          pkgs.runCommand "wat-cli-starts"
            {
              nativeBuildInputs = [ wat-cli ];
              meta.description = "The CLI runs, and serves its skill";
            }
            ''
              wat --help > /dev/null
              wat completion bash > /dev/null
              wat instructions | head -1 | grep -q '^---$'
              touch $out
            '';

        # The chart and the binary are separate artifacts with no compiler
        # between them; see `just chart-args-check`, which feeds the rendered
        # manifest back to this same derivation.
        chart-lint =
          let
            helm = pkgs.kubernetes-helm;
          in
          pkgs.runCommand "wat-chart-lint"
            {
              nativeBuildInputs = [
                helm
                pkgs.yq-go
              ];
              meta.description = "The chart renders, and everything rendered names a namespace";
            }
            ''
              helm lint ${../chart/wat} \
                --set oidc.issuer=https://zitadel.shine.town \
                --set oidc.audience=lint
              helm template lint-release ${../chart/wat} \
                --namespace lint \
                --set oidc.issuer=https://zitadel.shine.town \
                --set oidc.audience=lint > /dev/null
              missing=$(helm template ns-check ${../chart/wat} --namespace ns-check \
                --set oidc.issuer=https://zitadel.shine.town \
                --set oidc.audience=lint \
                --set serviceAccount.create=true \
                --set serviceMonitor.enabled=true \
                | yq --no-doc 'select(.metadata.namespace == null) | .kind + "/" + .metadata.name')
              if [ -n "$missing" ]; then
                echo "these objects render without a namespace: $missing" >&2
                exit 1
              fi
              touch $out
            '';
      };
    };
}
