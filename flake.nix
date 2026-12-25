{
  description = "overtick: deterministic Screeps engine, SDK, private server, and compio+Parquet blackbox collector";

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
      mkCrate =
        pkgs: args:
        let
          toolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = toolchain;
            rustc = toolchain;
          };
        in
        rustPlatform.buildRustPackage (
          {
            version = (pkgs.lib.importTOML ./Cargo.toml).workspace.package.version;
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
          }
          // args
        );
      mkBlackbox =
        pkgs: features:
        mkCrate pkgs {
          pname = if features == [ ] then "overtick-blackbox" else "overtick-blackbox-replay";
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
      # The `v8` build script would download this, which the Nix sandbox forbids.
      v8Archive =
        pkgs:
        let
          target = pkgs.stdenv.hostPlatform.rust.rustcTarget;
          lock = pkgs.lib.importTOML ./Cargo.lock;
          version = (pkgs.lib.findFirst (p: p.name == "v8") null lock.package).version;
        in
        pkgs.fetchurl {
          # With the version in its name, a stale hash fails instead of reusing the old file.
          name = "v8-${version}-${target}.a.gz";
          url = "https://github.com/denoland/rusty_v8/releases/download/v${version}/librusty_v8_release_${target}.a.gz";
          hash =
            {
              x86_64-unknown-linux-gnu = "sha256-xRgrabVTDaF9CGqZ3rWVUJr0OcwmzDYScTCH69dbeJQ=";
              aarch64-unknown-linux-gnu = "sha256-y6CEKDhcvNf2Lg69R2RqZWVjctbnYjVvchLLDV36++c=";
              x86_64-apple-darwin = "sha256-ffg5fR5RYjKw13M2jDRvnR4kK8aBmhMEOR0+VlcI5gM=";
              aarch64-apple-darwin = "sha256-8SLcEKcAftL3Rzw/mavvGNco94sSu8EQ6/MlS9XSGYU=";
            }
            .${target};
        };
      mkServer =
        pkgs:
        mkCrate pkgs {
          pname = "overtick";
          buildAndTestSubdir = "overtick";
          env.RUSTY_V8_ARCHIVE = v8Archive pkgs;
          # `scripts/check.sh` runs the tests; here they would compile everything a second time.
          doCheck = false;
          meta = with pkgs.lib; {
            description = "Screeps private server and simulator";
            license = licenses.mit;
            mainProgram = "overtick";
          };
        };
    in
    {
      packages = forAllSystems (pkgs: rec {
        overtick = mkServer pkgs;
        overtick-blackbox = mkBlackbox pkgs [ ];
        overtick-blackbox-replay = mkBlackbox pkgs [ "replay" ];
        default = overtick-blackbox;
      });

      nixosModules = rec {
        overtick = import ./nix/server-module.nix { inherit self; };
        overtick-blackbox = import ./nix/blackbox-module.nix { inherit self; };
        default = overtick-blackbox;
      };
    };
}
