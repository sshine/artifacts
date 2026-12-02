# The build definitions, shared by this flake's packages and by the overlay.
#
# Taking `pkgs` as arguments rather than closing over this flake's own is what
# lets the overlay build against a consumer's nixpkgs.
#
# Built through crate2nix rather than buildRustPackage: one derivation per
# crate instead of one for the whole workspace, so an unchanged dependency is a
# store hit rather than a recompile, and the lint check gets the same store
# paths rather than a second compile. Cargo.nix is generated and committed;
# `just crate2nix` regenerates it and `just crate2nix-check` is what notices
# when it has fallen behind the manifests.
#
# No wrappers: unlike qr's binary, neither of these reaches for anything
# outside its own store paths, so the crate2nix derivations are the packages.
{ ... }:
{
  perSystem =
    { pkgs, lib, ... }:
    let
      cargoNix = pkgs.callPackage ./_cargo-nix.nix { } { };
    in
    {
      packages = {
        artifact-server = cargoNix.workspaceMembers.artifact-server.build;
        artifact-cli = cargoNix.workspaceMembers.artifact-cli.build;
        # The CLI is what a checkout is usually for; the server ships as an
        # image, which the chart carries.
        default = cargoNix.workspaceMembers.artifact-cli.build;
      }
      # dockerTools only builds on Linux. CI runs there, so the push path has
      # it; a Darwin checkout still gets a devshell, a build and the tests.
      // lib.optionalAttrs pkgs.stdenv.hostPlatform.isLinux {
        image = pkgs.callPackage ./_image.nix {
          artifact-server = cargoNix.workspaceMembers.artifact-server.build;
        };
      };

      apps.default = {
        type = "app";
        # By path rather than getExe: crate2nix carries no mainProgram for getExe
        # to read, and the binary's name is not the package's.
        program = "${cargoNix.workspaceMembers.artifact-cli.build}/bin/artifact";
        meta.description = "Push, list and take back artifacts on artifact.shine.town";
      };
    };
}
