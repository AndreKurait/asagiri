# Asagiri as a Linux Kubernetes Node Runtime

Asagiri runs natively on Linux hosts (`x86_64` and `arm64`, Debian/Ubuntu and Fedora/RHEL/Rocky) as a standalone Kubernetes CRI v1 container runtime on `unix:///run/asagiri/cri.sock`.

## Off unless switched on

containerd's API and the CRI are served only when the daemon runs with `ASAGIRI_CONTAINERD_API=1` (exactly `1`), or in node mode, which forces it on. That one setting governs every piece:

| Piece | Where | With the setting off |
|---|---|---|
| `cri.sock` (containerd API and CRI, gRPC) | Linux root daemon: `/run/asagiri/cri.sock`; macOS, WSL and a non-root Linux daemon: `~/.asagiri/run/cri.sock` (`ASAGIRI_CRI_SOCKET` moves it). `0600`; outside node mode on Linux also the socket group (`asagiri` as packaged), as for docker.sock; in node mode root only | not created |
| The VM's `/run/host-services/containerd.sock` (macOS) | inside the VM, for containers that bind-mount `/run/containerd/containerd.sock` | not opened; the guest gets `asagiri.containerd_api=1` on its kernel command line only when the setting is on, and the bind is not mapped |
| vsock port 1044 (macOS) | from the VM's agent to the daemon, carrying the VM socket's clients | not registered |
| `\\.\pipe\asagiri-cri` (Windows) | asagiri-win, relayed to `cri.sock` in WSL; asagiri-win reads the same variable. The daemon in WSL is a separate process: asagiri-win does not pass the variable on, so it must be set for the WSL daemon too, or there is no `cri.sock` to relay to. A pipe name another process already holds is logged and Docker's pipe is served as usual | not created |
| Manifest refetch a minute after start | the image's own registry, for images pulled before manifests were kept | no request |
| CRI streaming server (exec, attach, port-forward) | `127.0.0.1`, an ephemeral port, opened on the first such call, single-use tokens | never opened |

Nothing listens on a non-loopback address. Port mappings a kubelet asks for go to the cluster's own CNI `portmap` plugin with the kubelet's `host_ip`.

## Setup

1. Install Asagiri (`asagiri-lite` or `asagiri` `.deb`/`.rpm`, or `/usr/bin/asagiri` + `/usr/bin/asagiri-init` + `asagiri.service`).
2. Install CNI plugins into `/opt/cni/bin` and configure a CNI network in `/etc/cni/net.d` (for example Cilium, Calico, Flannel, or bridge/portmap/loopback).
3. Enable node mode:

```sh
sudo asagiri node enable --yes
```

Node mode needs systemd and a unified cgroup v2 hierarchy at `/sys/fs/cgroup`; cgroup v1 and hybrid trees are refused. `asagiri node enable` writes `node = true` in `/etc/asagiri/cri.toml` and installs the systemd drop-in (`/etc/systemd/system/asagiri.service.d/node.conf`) setting `KillMode=process`, `RestartPreventExitStatus=78`, and `ManagedOOMPreference=omit`, so per-pod `asagiri-keeper` processes survive daemon upgrades and restarts without restarting running pods.

4. Point kubelet (`kubeadm`, `k3s`, or standalone kubelet) at Asagiri's CRI socket:

- **k3s**: `k3s server --container-runtime-endpoint=unix:///run/asagiri/cri.sock`
- **kubeadm**: `kubeadm init --cri-socket=unix:///run/asagiri/cri.sock` (or `criSocket: unix:///run/asagiri/cri.sock` in `InitConfiguration`/`JoinConfiguration`)

Verify runtime readiness and advertised features:

```sh
sudo crictl -r unix:///run/asagiri/cri.sock info
```

## Supported Kubernetes CRI Features (Tested Through Kubernetes 1.37)

- **Per-pod keepers (`asagiri-keeper`)**: Each pod runs under an isolated keeper process with `CLONE_PIDFD` process tracking, zero-allocation CRI log streaming, and daemon restart adoption with zero pod restarts.
- **CNI networking**: Full CNI v0.3.1 through v1.0.0 lifecycle (`ADD`, `DEL`, `CHECK`, `STATUS`, `GC`, `VERSION`), dual-stack IPv4/IPv6, `portMappings`, bandwidth annotations, and Cilium/Calico/Flannel compatibility.
- **Systemd cgroup v2 driver**: Transient systemd scopes per container and pod sandbox (`cgroup_parent`, `cpu`, `memory`, `pids`, `oom_score_adj`, `cpuset.cpus`, `cpuset.mems`, and `hugetlb.<size>.max`).
- **User Namespaces (`hostUsers: false`, KEP-127)**: not supported. `RuntimeHandlerFeatures.user_namespaces` is `false`, and `RunPodSandbox` refuses such a pod ("hostUsers: false is not supported"): its containers would have to be moved into their cgroups after creation, and Asagiri starts every container with `clone3` and `CLONE_INTO_CGROUP` only.
- **Recursive Read-Only Mounts (`recursiveReadOnly: Enabled`, KEP-3857)**:
  - Advertised via `RuntimeHandlerFeatures.recursive_read_only_mounts: true` and enforced with `mount_setattr(MOUNT_ATTR_RDONLY, AT_RECURSIVE)`.
- **Supplemental Groups Policy (`Merge` and `Strict`, KEP-3619)**:
  - Resolves effective `ContainerStatus.User.Linux` (`uid`, `gid`, `supplemental_groups`) from image `/etc/passwd` and `/etc/group`.
- **Container Device Interface (CDI `cdi_devices`)**:
  - Loads JSON CDI specs from `/etc/cdi` and `/var/run/cdi` (override with `ASAGIRI_CDI_SPEC_DIRS`), merges spec-level and device-level environment variables, device nodes, bind mounts, and `additionalGids` from both `cdi_devices` and `cdi.k8s.io/*` annotations.
  - Rejects world-writable CDI directories/files and refuses host-executed CDI hooks by policy.
- **Devices and CSI raw block volumes**: Supports renamed device paths and unprivileged CSI raw block volumes under `/var/lib/kubelet/`.
- **Mandatory Access Control (AppArmor and SELinux)**:
  - **AppArmor** (Ubuntu/Debian): Loads `asagiri-default` and honors CRI `RuntimeDefault`, `Unconfined`, and `Localhost` profiles.
  - **SELinux Enforcing** (Fedora/RHEL/Rocky with `container-selinux`): Assigns unique MCS pairs per pod sandbox, inherits the pod MCS context across all containers in a pod, supports `:Z` / `selinux_relabel` with `EROFS` tolerance on read-only mounts, skips `:Z` relabeling for unconfined privileged containers, and automatically labels unpacked lower layers under `/var/lib/asagiri/layers` with `system_u:object_r:container_ro_file_t:s0`.
- **Seccomp**: Enforces Asagiri's host-boundary filter (blocking `io_uring`, `AF_VSOCK`, and foreign-architecture syscalls) on all containers, plus Docker-compatible `RuntimeDefault` and `Unconfined` (the boundary stays). `Localhost` profiles are refused with a clear error, never replaced by another filter: Asagiri compiles custom profiles in its guest, and the CRI's Localhost path is not wired to that compiler. `seccomp_root` in `cri.toml` is accepted and unused.

## Validation

Run the official CRI conformance suite (`critest v1.37.0`) on a Linux host with Asagiri running in node mode:

```sh
sudo bash tests/cri/critest.sh
```
