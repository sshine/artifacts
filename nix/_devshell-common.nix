# Everything the default devshell carries. Not a flake-parts module (import-tree
# skips the underscore prefix) but a devshell submodule, imported by
# nix/devshell.nix.
{
  config,
  pkgs,
}:
{
  packages = [
    (pkgs.rust-bin.fromRustupToolchainFile ../rust-toolchain.toml)
    config.treefmt.build.wrapper
    config.hk-nix.package
    pkgs.deadnix
    # buildRustPackage gets this from stdenv; a bare `cargo build` here needs a
    # linker named on PATH.
    pkgs.stdenv.cc
    pkgs.git
    pkgs.just

    # Pushing an image or a chart by hand, when CI is not the one doing it.
    pkgs.skopeo
    pkgs.kubernetes-helm
    pkgs.yq-go
    pkgs.jq

    # Forgejo releases from a local run, and the OAuth login that the local
    # runner uses for its Forgejo API calls.
    pkgs.forgejo-cli
    pkgs.cacert
  ];

  env = [
    {
      name = "RUST_BACKTRACE";
      value = "1";
    }
    # fj uses native-tls; name the bundle explicitly rather than assuming the
    # host has one at the path reqwest looks at.
    {
      name = "SSL_CERT_FILE";
      value = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
    }
    # Where `just serve` keeps artifact files and the database. Production
    # mounts a PVC on the same path; locally it is a gitignored directory, so
    # `rm -rf` is the whole reset.
    {
      name = "ARTIFACT_DATA_DIR";
      eval = "$PRJ_ROOT/.local";
    }
    # A dev shell must not push to production: the URL a test push answers with
    # is quoted in terminals, so it has to be visibly local.
    {
      name = "ARTIFACT_BASE_URL";
      value = "http://127.0.0.1:8080";
    }
    # What `artifact` talks to by default from here.
    {
      name = "ARTIFACT_SERVER";
      value = "http://127.0.0.1:8080";
    }
  ];

  devshell.motd = "";
  devshell.startup.hk.text = config.hk-nix.shellHook;
}
