{
  description = "cship: a customizable statusline for Claude Code";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs =
    { self, nixpkgs }:
    let
      # x86_64-darwin is left out because nixpkgs 26.11 (nixos-unstable) no
      # longer evaluates for it.
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "aarch64-darwin"
      ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
      cargoToml = builtins.fromTOML (builtins.readFile ./Cargo.toml);
    in
    {
      packages = forAllSystems (
        pkgs:
        let
          inherit (pkgs) lib;
          fs = lib.fileset;
        in
        {
          default = pkgs.rustPlatform.buildRustPackage {
            pname = cargoToml.package.name;
            inherit (cargoToml.package) version;

            # Everything in the repo except build outputs, dependency folders and
            # the Nix files themselves. The tests read README.md, docs/ and
            # presets/, so those stay in.
            src = fs.toSource {
              root = ./.;
              fileset = fs.difference ./. (
                fs.unions [
                  (fs.maybeMissing ./target)
                  (fs.maybeMissing ./result)
                  (fs.maybeMissing ./docs/node_modules)
                  (fs.maybeMissing ./docs/.vitepress/cache)
                  (fs.maybeMissing ./docs/.vitepress/dist)
                  (fs.maybeMissing ./.git)
                  ./flake.nix
                  (fs.maybeMissing ./flake.lock)
                ]
              );
            };

            cargoLock.lockFile = ./Cargo.lock;

            # The `cship explain` tests write a sample context under
            # $HOME/.config/cship. The builder's HOME (/homeless-shelter) does
            # not exist, so give the tests a writable home of their own.
            preCheck = ''
              export HOME="$(mktemp -d)"
            '';

            meta = {
              inherit (cargoToml.package) description homepage;
              license = lib.licenses.asl20;
              mainProgram = "cship";
              platforms = systems;
            };
          };
        }
      );

      apps = forAllSystems (pkgs: {
        default = {
          type = "app";
          program = nixpkgs.lib.getExe self.packages.${pkgs.stdenv.hostPlatform.system}.default;
          meta.description = cargoToml.package.description;
        };
      });

      devShells = forAllSystems (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            cargo
            rustc
            rustfmt
            clippy
            nodejs
          ];
        };
      });
    };
}
