{
  description = "taggr-tui - Taggr in the terminal";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAll (pkgs: rec {
        taggr-tui = pkgs.callPackage ./nix/package.nix { };
        taggr-cli = pkgs.callPackage ./nix/package.nix {
          pname = "taggr-cli";
          description = "Non-interactive Taggr client for coding agents";
        };
        default = taggr-tui;
      });

      apps = forAll (
        pkgs:
        let
          p = self.packages.${pkgs.stdenv.hostPlatform.system};
        in
        {
          default = {
            type = "app";
            program = "${p.taggr-tui}/bin/taggr-tui";
          };
          taggr-cli = {
            type = "app";
            program = "${p.taggr-cli}/bin/taggr-cli";
          };
        }
      );

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            rust-analyzer
            clippy
            rustfmt
          ];
        };
      });

      homeManagerModules.default = import ./nix/hm-module.nix self;
    };
}
