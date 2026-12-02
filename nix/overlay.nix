{ ... }:
{
  flake.overlays.default =
    final: _prev:
    let
      cargoNix = final.callPackage ./_cargo-nix.nix { } { };
    in
    {
      artifact-server = cargoNix.workspaceMembers.artifact-server.build;
      artifact-cli = cargoNix.workspaceMembers.artifact-cli.build;
    };
}
