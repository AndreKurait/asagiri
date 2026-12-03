{
  description = "Asagiri container engine";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = nixpkgs.lib.genAttrs systems;
      manifestVersion = (builtins.fromTOML (builtins.readFile ./Cargo.toml)).workspace.package.version;
      asagiriVersion =
        if manifestVersion != "0.0.0" then manifestVersion
        else "0.0.0-${self.shortRev or self.dirtyShortRev or "dev"}";

      mkPackages = pkgs:
        let
          asagiri-lite = pkgs.rustPlatform.buildRustPackage {
            pname = "asagiri-lite";
            version = asagiriVersion;
            src = self;

            cargoLock.lockFile = ./Cargo.lock;
            cargoBuildFlags = [ "-p" "asagiri" "-p" "asagiri-init" ];
            cargoTestFlags = [ "-p" "asagiri" "-p" "asagiri-init" ];

            # Some unit tests inspect /home or require real root namespaces absent in the Nix build sandbox.
            doCheck = false;

            postInstall = ''
              ln -sf asagiri "$out/bin/asagiri-forge"
              ln -sf asagiri-forge "$out/bin/kfg"
              install -Dm644 packaging/linux/dev.asagiri.host-access.policy \
                "$out/share/polkit-1/actions/dev.asagiri.host-access.policy"
              substituteInPlace "$out/share/polkit-1/actions/dev.asagiri.host-access.policy" \
                --replace-fail "/usr/bin/asagiri" "$out/bin/asagiri"
              install -Dm644 packaging/linux/asagiri-nm.conf \
                "$out/lib/NetworkManager/conf.d/asagiri.conf"
            '';

            meta = {
              description = "Small, fast container runtime (engine only)";
              homepage = "https://runkiri.com/";
              license = pkgs.lib.licenses.asl20;
              platforms = systems;
              mainProgram = "asagiri";
            };
          };

          asagiri = pkgs.runCommand "asagiri-${asagiriVersion}" {
            pname = "asagiri";
            version = asagiriVersion;
            meta = asagiri-lite.meta // {
              description = "Small, fast container runtime with bundled Docker CLI, Compose and buildx";
              # Lower priority (higher number) than pkgs.docker (5) so enabling
              # virtualisation.docker alongside Asagiri never causes a bin/docker collision.
              priority = 6;
            };
          } ''
            mkdir -p \
              "$out/bin" \
              "$out/libexec/asagiri/bin" \
              "$out/libexec/asagiri/cli-plugins" \
              "$out/libexec/docker/cli-plugins" \
              "$out/share/polkit-1/actions" \
              "$out/lib/NetworkManager/conf.d"

            # Copy the engine binaries so /proc/self/exe resolves inside $out and
            # finds ../libexec/asagiri/{bin,cli-plugins} directly beside this store path.
            install -m755 "${asagiri-lite}/bin/asagiri" "$out/bin/asagiri"
            install -m755 "${asagiri-lite}/bin/asagiri-init" "$out/bin/asagiri-init"
            ln -sf asagiri "$out/bin/asagiri-forge"
            ln -sf asagiri-forge "$out/bin/kfg"

            install -m644 "${self}/packaging/linux/dev.asagiri.host-access.policy" \
              "$out/share/polkit-1/actions/dev.asagiri.host-access.policy"
            substituteInPlace "$out/share/polkit-1/actions/dev.asagiri.host-access.policy" \
              --replace-fail "/usr/bin/asagiri" "$out/bin/asagiri"
            install -m644 "${self}/packaging/linux/asagiri-nm.conf" \
              "$out/lib/NetworkManager/conf.d/asagiri.conf"

            ln -sf "${pkgs.docker-client}/bin/docker" "$out/libexec/asagiri/bin/docker"

            compose_bin="${pkgs.docker-compose}/libexec/docker/cli-plugins/docker-compose"
            if [ ! -x "$compose_bin" ]; then
              compose_bin="${pkgs.docker-compose}/bin/docker-compose"
            fi
            ln -sf "$compose_bin" "$out/libexec/asagiri/cli-plugins/docker-compose"
            ln -sf "$compose_bin" "$out/libexec/docker/cli-plugins/docker-compose"

            buildx_bin="${pkgs.docker-buildx}/libexec/docker/cli-plugins/docker-buildx"
            if [ ! -x "$buildx_bin" ]; then
              buildx_bin="${pkgs.docker-buildx}/bin/docker-buildx"
            fi
            ln -sf "$buildx_bin" "$out/libexec/asagiri/cli-plugins/docker-buildx"
            ln -sf "$buildx_bin" "$out/libexec/docker/cli-plugins/docker-buildx"

            substitute "${self}/packaging/linux/docker-wrapper" "$out/bin/docker" \
              --replace-fail "#!/bin/sh" "#!${pkgs.runtimeShell}" \
              --replace-fail "/usr/libexec/asagiri/bin/docker" "$out/libexec/asagiri/bin/docker"
            chmod 755 "$out/bin/docker"
          '';
        in
        {
          inherit asagiri asagiri-lite;
        };

      nixosModule = { config, lib, pkgs, ... }:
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
              description = "The Asagiri package to run and install (`asagiri` with bundled Docker CLI, or `asagiri-lite`).";
            };

            enableDockerCli = lib.mkOption {
              type = lib.types.bool;
              default = !(config.virtualisation.docker.enable or false);
              defaultText = lib.literalExpression "!config.virtualisation.docker.enable";
              description = "Whether to install `docker-client`, `docker-compose`, and `docker-buildx` into `environment.systemPackages`.";
            };

            users = lib.mkOption {
              type = lib.types.listOf lib.types.str;
              default = [ ];
              example = [ "alice" ];
              description = "User accounts added declaratively to `services.asagiri.socketGroup` so they can access `/run/asagiri/docker.sock`.";
            };

            socketGroup = lib.mkOption {
              type = lib.types.str;
              default = "asagiri";
              description = "Unix group granted read/write access to `/run/asagiri/docker.sock`.";
            };
          };

          config = lib.mkIf cfg.enable {
            environment.systemPackages =
              [ cfg.package ]
              ++ lib.optionals cfg.enableDockerCli [
                (lib.lowPrio pkgs.docker-client)
                (lib.lowPrio pkgs.docker-compose)
                (lib.lowPrio pkgs.docker-buildx)
              ];

            environment.pathsToLink = [ "/libexec/docker/cli-plugins" ];

            users.groups.${cfg.socketGroup} = {
              members = cfg.users;
            };

            boot.kernelModules = [
              "overlay"
              "br_netfilter"
              "nf_tables"
              "tun"
              "loop"
              "veth"
            ];

            boot.kernel.sysctl."net.ipv4.ip_forward" = lib.mkDefault true;

            security.polkit.enable = lib.mkDefault true;

            environment.etc."NetworkManager/conf.d/asagiri.conf" = lib.mkIf config.networking.networkmanager.enable {
              source = ./packaging/linux/asagiri-nm.conf;
            };

            systemd.services.asagiri = {
              description = "Asagiri container engine";
              documentation = [ "https://runkiri.com" ];
              wantedBy = [ "multi-user.target" ];
              wants = [ "network-online.target" ];
              after = [ "network-online.target" "docker.service" ];
              path = [
                pkgs.kmod
                pkgs.iproute2
                pkgs.util-linux
                pkgs.e2fsprogs
                pkgs.nftables
                pkgs.iptables
                pkgs.coreutils
                pkgs.procps
                pkgs.gnutar
                pkgs.gzip
              ];
              serviceConfig = {
                ExecStart = "${cfg.package}/bin/asagiri daemon";
                ExecStartPost = "-${pkgs.runtimeShell} -c '[ -e /etc/asagiri/no-docker-sock ] || [ \"$(readlink /run/docker.sock)\" = /run/asagiri/docker.sock ] || [ -e /run/docker.sock ] || [ -L /run/docker.sock ] || ln -s /run/asagiri/docker.sock /run/docker.sock'";
                ExecStopPost = "-${pkgs.runtimeShell} -c '[ \"$(readlink /run/docker.sock)\" != /run/asagiri/docker.sock ] || rm -f /run/docker.sock'";
                Environment = [
                  "ASAGIRI_SOCKET=/run/asagiri/docker.sock"
                  "ASAGIRI_SOCKET_GROUP=${cfg.socketGroup}"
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
    in
    {
      packages = forAllSystems (system:
        let
          pkgs = import nixpkgs { inherit system; };
          built = mkPackages pkgs;
        in
        {
          inherit (built) asagiri asagiri-lite;
          default = built.asagiri;
        });

      overlays.default = final: _prev: mkPackages final;

      nixosModules = {
        default = nixosModule;
        asagiri = nixosModule;
      };
    };
}
