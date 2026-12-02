{ inputs, ... }:
{
  imports = [ inputs.devshell.flakeModule ];
  perSystem =
    {
      config,
      pkgs,
      system,
      ...
    }:
    {
      devshells.default.imports = [ (import ./_devshell-common.nix { inherit config pkgs; }) ];

      # Regenerates Cargo.nix; see `just crate2nix`. Pinned by this flake rather
      # than fetched ad hoc, so the generator and the committed file cannot
      # disagree.
      devshells.default.packages = [ inputs.crate2nix.packages.${system}.default ];

      # Helm and nothing else. The release workflow pushes the chart from here
      # so an empty-store runner does not fetch a Rust toolchain to run
      # `helm push`.
      devshells.chart = {
        packages = [
          pkgs.kubernetes-helm
          pkgs.yq-go
          pkgs.just
          pkgs.git
          # Publishing the Forgejo release is a chart-shell job: it needs the
          # packaged chart, not the Rust toolchain.
          pkgs.forgejo-cli
          pkgs.cacert
        ];
        env = [
          {
            name = "SSL_CERT_FILE";
            value = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
          }
        ];
        devshell.motd = "";
      };
    };
}
