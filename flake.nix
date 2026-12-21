{
  description = "overtick: deterministic Screeps engine, SDK, and compio+Parquet blackbox collector";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs =
    {
      self,
      nixpkgs,
      rust-overlay,
    }:
    let
      systems = [
        "x86_64-linux"
        "aarch64-linux"
        "x86_64-darwin"
        "aarch64-darwin"
      ];
      forAllSystems =
        f:
        nixpkgs.lib.genAttrs systems (
          system:
          f (
            import nixpkgs {
              inherit system;
              overlays = [ rust-overlay.overlays.default ];
            }
          )
        );
      mkBlackbox =
        pkgs: features:
        let
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = toolchain;
            rustc = toolchain;
          };
        in
        rustPlatform.buildRustPackage {
          pname = if features == [ ] then "overtick-blackbox" else "overtick-blackbox-replay";
          version = "0.1.0";
          src = pkgs.lib.cleanSourceWith {
            src = ./.;
            filter =
              path: type:
              let
                rel = pkgs.lib.removePrefix (toString ./. + "/") (toString path);
              in
              !(
                pkgs.lib.hasPrefix "oracle" rel
                || pkgs.lib.hasPrefix "target" rel
                || pkgs.lib.hasPrefix ".scratch" rel
              )
              && pkgs.lib.cleanSourceFilter path type;
          };
          cargoLock.lockFile = ./Cargo.lock;
          buildAndTestSubdir = "overtick-blackbox";
          cargoBuildFlags = [
            "-p"
            "overtick-blackbox"
          ]
          ++ pkgs.lib.optionals (features != [ ]) [
            "--features"
            (pkgs.lib.concatStringsSep "," features)
          ];
          cargoTestFlags = [
            "-p"
            "overtick-blackbox"
          ];
          nativeBuildInputs = [ pkgs.pkg-config ];
          buildInputs = [
            pkgs.zstd
          ]
          ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isDarwin [
            pkgs.apple-sdk
          ];
          env.ZSTD_SYS_USE_PKG_CONFIG = "1";
          meta = with pkgs.lib; {
            description = "24/7 compio + Parquet Screeps wire blackbox collector";
            license = licenses.mit;
            mainProgram = "overtick-blackbox";
          };
        };
    in
    {
      packages = forAllSystems (pkgs: rec {
        overtick-blackbox = mkBlackbox pkgs [ ];
        overtick-blackbox-replay = mkBlackbox pkgs [ "replay" ];
        default = overtick-blackbox;
      });

      nixosModules = rec {
        overtick-blackbox = import ./nix/blackbox-module.nix { inherit self; };
        default = overtick-blackbox;
      };
    };
}
