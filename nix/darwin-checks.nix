{
  pkgs,
  fenix,
  crane,
  plugins,
}:

let
  inherit (pkgs) lib;
  apple = import ./apple.nix { inherit pkgs fenix crane; };
  members = import ./members.nix { inherit lib; };
  macos = [
    "sunrise-hook"
    "sunrise-sigs"
    "sunrise-runtime"
    "sunrise-runtime-desktop"
    "sunrise-ui-desktop"
    "sunrise-loader"
  ];
  pin = (lib.importJSON ../web/discord.json).distros.macos-aarch64;
  harness = apple.check {
    name = "macos-harness";
    os = "macos";
    roots = [ "plugin-harness" ];
    profile = "release";
    cargoExtraArgs = "--locked -p plugin-harness";
    bin = "release/plugin-harness";
    buildPhaseCargoCommand = "cargoWithProfile build $cargoExtraArgs";
  };
in
lib.fix (self: {
  live-macos-aarch64 = import ./live-macos.nix {
    inherit pkgs harness plugins;
    inherit (pin) version;
    loader = self.macos;
    tls = import ./live-tls.nix { inherit pkgs; };
    distro = pkgs.fetchurl {
      name = "discord-macos-aarch64-${pin.version}.distro";
      inherit (pin) url sha256;
    };
  };

  ios-loader = apple.loader "ios" {
    name = "ios-loader";
    clippy = true;
  };

  ios-sim-loader = apple.loader "simulator" {
    name = "ios-sim-loader";
    profile = "dev-fast";
  };

  macos = apple.check {
    name = "macos";
    os = "macos";
    roots = macos ++ [ "sigscan" ];
    profile = "dev-fast";
    tests = true;
    cargoExtraArgs = "--locked ${members.flags macos}";
    loader = "dev-fast/libsunrise.dylib";
    buildPhaseCargoCommand = ''
      cargoWithProfile clippy $cargoExtraArgs -p sigscan --no-deps -- -D warnings
      cargoWithProfile test $cargoExtraArgs
      cargoWithProfile build --locked -p sunrise-loader
    '';
  };

  macos-x86_64-loader = apple.loader "macos-x86_64" { name = "macos-x86_64-loader"; };
})
