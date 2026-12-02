{ ... }:
{
  flake.overlays.default =
    final: _prev:
    let
      cargoNix = final.callPackage ./_cargo-nix.nix { } { };
    in
    {
      wat-server = cargoNix.workspaceMembers.wat-server.build;
      wat-cli = cargoNix.workspaceMembers.wat-cli.build;
    };
}
