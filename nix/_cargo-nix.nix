# The crate2nix instance, in a plain flavour and a linting one.
#
# Shared between the build and the lint check so the two cannot diverge. The
# linting flavour differs only in what it sets on the workspace's own crates,
# which is the whole point: every third-party dependency keeps the store path
# the plain flavour gave it, so linting costs the three crates here rather
# than the several hundred below them.
#
# `buildRustCrate` drives rustc directly rather than through cargo, so linting
# is a matter of swapping the driver for clippy-driver rather than of running
# `cargo clippy`.
{
  lib,
  pkgs,
  rust-bin,
  ...
}:
let
  toolchain = rust-bin.fromRustupToolchainFile ../rust-toolchain.toml;

  # Read off the directory rather than listed, so a crate added later is linted
  # without anyone remembering to add it here. `members = ["crates/*"]` makes
  # the directory the authority on this already.
  members = builtins.attrNames (builtins.readDir ../crates);

  # The package names are what crate2nix keys its overrides by. Directory names
  # happen to match here, but reading the manifest keeps that a coincidence
  # rather than a rule.
  memberNames = map (
    dir: (lib.importTOML (../crates + "/${dir}/Cargo.toml")).package.name or dir
  ) members;

  manifest = lib.importTOML ../Cargo.toml;

  # crate2nix does not emit rust-version, so CARGO_PKG_RUST_VERSION would come
  # through empty and clippy would lose the floor it suppresses suggestions
  # against. Without it a lint that cargo clippy holds back, because the API it
  # suggests postdates the declared minimum, fires here instead and the two
  # disagree about the same source.
  msrv = manifest.workspace.package.rust-version;

  # `[lints] workspace = true` in a member manifest is resolved by cargo, not by
  # crate2nix, and crate2nix emits no lints at all. Nothing carries the table
  # down to rustc unless it is read here, so a check without this one is blind
  # to exactly the rules the workspace cared enough to write down.
  lints = manifest.workspace.lints or { };
in
{
  lint ? false,
}:
# `allFeatures` is bolted on beside crate2nix's own attributes rather than
# wrapped around them, so callers reach `workspaceMembers` exactly as the
# generated file offers it.
import ../Cargo.nix {
  inherit pkgs;
  # The toolchain from rust-toolchain.toml, not nixpkgs' rustc: the edition and
  # the lints this workspace is written against are the ones the devshell uses.
  buildRustCrateForPkgs =
    p:
    let
      base = p.buildRustCrate.override {
        rustc = toolchain;
        cargo = toolchain;
        # Only consulted when useClippy is set, so naming it here costs the plain
        # flavour nothing and keeps both flavours on one toolchain.
        clippy = toolchain;
      };
    in
    crate:
    base (
      crate
      # crate2nix narrows each crate to its own directory, and the agent skill
      # lives at the repo root so agency-manager can vendor it. The crate
      # carries a symlink for local cargo builds; a sandbox copy cannot follow
      # it out of the store, so the real directory is put in its place here.
      // lib.optionalAttrs (crate.crateName == "artifact-cli") {
        src = pkgs.runCommandLocal "artifact-cli-src" { } ''
          cp -r ${crate.src} $out
          chmod -R u+w $out
          rm -rf $out/skill
          cp -r ${../skills/create-artifact} $out/skill
        '';
      }
      // lib.optionalAttrs (lint && builtins.elem crate.crateName memberNames) {
        useClippy = true;
        # The default cap of "allow" silences every lint including clippy's, which
        # would leave a check that passes because it looked at nothing.
        capLints = "forbid";
        rust-version = msrv;
        inherit lints;
        # Uncapping only lets the warnings through; this is what makes them fail.
        extraRustcOpts = (crate.extraRustcOpts or [ ]) ++ [
          "-D"
          "warnings"
        ];
      }
    );
}
// {
  # Everything `--all-features` would turn on for one workspace crate: its
  # defaults plus every feature its own manifest declares.
  allFeatures =
    crate:
    [ "default" ]
    ++ builtins.attrNames ((lib.importTOML (../crates + "/${crate}/Cargo.toml")).features or { });
}
