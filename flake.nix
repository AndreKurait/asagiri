{
  description = "Asagiri container engine";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      packages = forAllSystems (system:
        let
          pkgs = import nixpkgs { inherit system; };
          manifestVersion = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
          asagiri = pkgs.rustPlatform.buildRustPackage {
            pname = "asagiri";
            version =
              if manifestVersion != "0.0.0" then manifestVersion
              else "0.0.0-${self.shortRev or self.dirtyShortRev or "dev"}";
            src = self;

            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [ "-p" "asagiri" "-p" "asagiri-init" ];
            cargoTestFlags = [ "-p" "asagiri" "-p" "asagiri-init" ];

            # Some unit tests inspect /home or require real root namespaces absent in the Nix build sandbox.
            doCheck = false;

            postInstall = ''
              ln -sf asagiri "$out/bin/asagiri-forge"
              install -Dm644 packaging/linux/dev.asagiri.host-access.policy \
                "$out/share/polkit-1/actions/dev.asagiri.host-access.policy"
            '';

            meta = {
              description = "Small, fast container runtime";
              homepage = "https://runkiri.com/";
              license = pkgs.lib.licenses.asl20;
              platforms = systems;
              mainProgram = "asagiri";
            };
          };
        in
        {
          inherit asagiri;
          default = asagiri;
        });
    in
    {
      packages = packages;

      nixosModules.default = { config, lib, pkgs, ... }:
        let
          cfg = config.services.asagiri;
        in
        {
          options.services.asagiri = {
            enable = lib.mkEnableOption "the Asagiri container engine";
            package = lib.mkOption {
              type = lib.types.package;
              default = self.packages.${pkgs.stdenv.hostPlatform.system}.asagiri;
              defaultText = lib.literalExpression "inputs.asagiri.packages.\${pkgs.stdenv.hostPlatform.system}.asagiri";
              description = "The Asagiri package to run and install.";
            };
          };

          config = lib.mkIf cfg.enable {
            environment.systemPackages = [ cfg.package ];
            users.groups.asagiri = { };

            environment.etc."NetworkManager/conf.d/asagiri.conf" = lib.mkIf config.networking.networkmanager.enable {
              source = ./packaging/linux/asagiri-nm.conf;
            };

            systemd.services.asagiri = {
              description = "Asagiri container engine";
              documentation = [ "https://runkiri.com" ];
              wantedBy = [ "multi-user.target" ];
              wants = [ "network-online.target" ];
              after = [ "network-online.target" "docker.service" ];
              path = [ pkgs.nftables pkgs.iptables pkgs.coreutils ];
              serviceConfig = {
                ExecStart = "${cfg.package}/bin/asagiri daemon";
                ExecStartPost = "-${pkgs.runtimeShell} -c '[ \"$(readlink /run/docker.sock)\" = /run/asagiri/docker.sock ] || [ -e /run/docker.sock ] || [ -L /run/docker.sock ] || ln -s /run/asagiri/docker.sock /run/docker.sock'";
                ExecStopPost = "-${pkgs.runtimeShell} -c '[ \"$(readlink /run/docker.sock)\" != /run/asagiri/docker.sock ] || rm -f /run/docker.sock'";
                Environment = [
                  "ASAGIRI_SOCKET=/run/asagiri/docker.sock"
                  "ASAGIRI_SOCKET_GROUP=asagiri"
                  "HOME=/var/lib/asagiri-daemon"
                ];
                Delegate = true;
                LimitNPROC = "infinity";
                LimitCORE = "infinity";
                TasksMax = "infinity";
                KillMode = "mixed";
                Restart = "on-failure";
                RuntimeDirectory = "asagiri";
                RuntimeDirectoryMode = "0755";
                StateDirectory = "asagiri-daemon";
                StateDirectoryMode = "0700";
                UMask = "0027";
              };
            };
          };
        };
    };
}
