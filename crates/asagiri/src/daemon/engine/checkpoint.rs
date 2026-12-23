//! Live checkpoint capture and restore for one container
//! (docs/checkpoint-handoff.md). Reached only through the routes in
//! `checkpoint_api.rs`, which are off by default. Groups of containers, and
//! the fence that holds a captured source, are in `checkpoint_fence.rs`.

use std::io;

use asagiri_proto::copy_op;

use super::super::vmlink::VmLink;
use super::super::{api, checkpoint_api, volumes};
use super::{Container, CopyStream, Engine, Error, Status};

/// What a live capture holds of a container. Empty for every other one.
#[derive(Debug, Default)]
pub struct CheckpointHold {
    /// The checkpoint a paused source is fenced for: it runs again only
    /// after an explicit release, daemon restarts included.
    pub fence: Option<String>,
    /// Its state was handed over: the fence is never released.
    pub(super) retired: bool,
    /// The last capture made during the current, uninterrupted pause.
    pub(super) captured: Option<String>,
}

fn conflict(message: impl Into<String>) -> Error {
    Error::Conflict(message.into())
}

fn receiver_stopped() -> Error {
    conflict("receiver guest stopped")
}

/// The names of the volumes a receiver mounts, each once.
fn receiver_volumes(c: &Container) -> Vec<String> {
    let names = c.spec.mount_info.iter().filter(|mount| mount["Type"] == "volume").filter_map(|mount| mount["Name"].as_str());
    names.map(str::to_owned).collect::<std::collections::BTreeSet<_>>().into_iter().collect()
}

/// A running container made to wait for its checkpointed process.
fn waiting(c: &Container, what: &str) -> Result<(), Error> {
    c.ensure_unfenced()?;
    if c.status != Status::Running || !c.in_guest || !c.spec.checkpoint_wait || c.paused {
        return Err(conflict(format!("{what} requires a running checkpoint receiver")));
    }
    Ok(())
}

impl Engine {
    /// Whether the running guest can capture and restore processes.
    pub fn live_checkpoint(&self) -> bool {
        self.awake().is_some_and(|vm| vm.live_checkpoint)
    }

    /// Runs `act` in the guest for a container that passes `check`, holding
    /// off its other lifecycle operations meanwhile.
    fn on_receiver<T>(&self, key: &str, check: impl FnOnce(&Container) -> Result<T, Error>, act: impl FnOnce(&VmLink, &str, T) -> Result<(), Error>) -> Result<(), Error> {
        let id = self.resolve(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _restoring = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let checked = self.with(&id, check)??;
        let vm = self.awake().ok_or_else(receiver_stopped)?;
        act(&vm, &id, checked)
    }

    pub fn verify_checkpoint_receiver(&self, key: &str, name: &str) -> Result<(), Error> {
        let check = |c: &Container| {
            if c.status != Status::Running || !c.in_guest {
                return Err(conflict("mount verification requires a running receiver"));
            }
            Ok(receiver_volumes(c))
        };
        self.on_receiver(key, check, |vm, id, volumes| vm.verify_checkpoint_receiver(id, name, &volumes).map_err(|e| conflict(e.to_string())))
    }

    pub fn install_checkpoint_process(&self, key: &str, name: &str) -> Result<(), Error> {
        let check = |c: &Container| waiting(c, "process installation").map(|()| receiver_volumes(c));
        self.on_receiver(key, check, |vm, id, volumes| {
            vm.install_checkpoint_process(id, name, &volumes).map_err(|e| if e.kind() == io::ErrorKind::WouldBlock { conflict(e.to_string()) } else { Error::Io(e) })
        })
    }

    pub fn fence_checkpoint_receiver(&self, key: &str, fenced: bool) -> Result<(), Error> {
        self.on_receiver(key, |c| waiting(c, "network fencing"), |vm, id, ()| vm.fence_checkpoint_receiver(id, fenced).map_err(|e| conflict(e.to_string())))
    }

    pub fn restore_checkpoint_input(&self, key: &str, name: &str) -> Result<(), Error> {
        let check = |c: &Container| {
            c.ensure_unfenced()?;
            if c.status != Status::Running || !c.in_guest || !c.spec.open_stdin || c.spec.tty {
                return Err(conflict("input replay requires a running receiver with non-TTY stdin"));
            }
            Ok(())
        };
        self.on_receiver(key, check, |vm, id, ()| {
            vm.restore_checkpoint_input(id, name).map_err(|e| match e.to_string().strip_prefix("conflict: ") {
                Some(reason) => conflict(reason),
                None => Error::Io(e),
            })
        })
    }

    /// Restores files into a container that has never started, which stays
    /// so until the guest has published them.
    pub fn restore_checkpoint_files(&self, key: &str, name: &str, op: u8) -> Result<(), Error> {
        let id = self.resolve(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _restoring = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        self.with(&id, |c| {
            if c.status != Status::Created {
                return Err(conflict("checkpoint restore requires a freshly created receiver"));
            }
            if op == copy_op::CHECKPOINT_NETWORK_FILES {
                if c.spec.network_mode.starts_with("container:") {
                    return Err(conflict("receiver uses another container's network files"));
                }
                let covered = c.spec.mounts.iter().filter_map(|m| m.split('\t').nth(1)).any(|target| {
                    ["/etc/hosts", "/etc/hostname", "/etc/resolv.conf"].iter().any(|path| std::path::Path::new(path).starts_with(target))
                });
                if covered {
                    return Err(conflict("a receiver mount covers its network files"));
                }
            }
            Ok(())
        })??;
        self.checkpoint_copy(&id, op, name)
    }

    /// Runs a copy job that answers once, for a caller that already holds
    /// the container's lifecycle lock.
    pub(super) fn checkpoint_copy(&self, id: &str, op: u8, name: &str) -> Result<(), Error> {
        let stream: CopyStream<'_> = self.open_copy(id, op, name, 0)?;
        checkpoint_api::finished(stream.try_clone_file()?)
    }

    /// Restores into a new volume before any container of the destination
    /// uses it. Its name stays reserved in the catalog, so nothing creates,
    /// attaches or removes it during the extraction, and its record is
    /// visible only once the guest has published the data.
    pub fn restore_checkpoint_volume(&self, key: &str, name: &str, source: &str, destination: &str) -> Result<(), Error> {
        if !volumes::is_valid_name(source) || !volumes::is_valid_name(destination) {
            return Err(Error::BadRequest("invalid volume name".into()));
        }
        let id = self.resolve(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _restoring = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        if !self.with(&id, |c| c.status == Status::Created)? {
            return Err(conflict("checkpoint restore requires a freshly created receiver"));
        }
        let _awake = self.hold_awake();
        let vm = self.vm()?;
        vm.wait_cleanup(&id)?;
        {
            let mut volumes = self.lock_volumes();
            if volumes.get(destination).is_some_and(|v| !v.options.is_empty()) {
                return Err(conflict("destination uses external volume driver options"));
            }
            volumes.reserve(destination).map_err(Error::Conflict)?;
        }
        let result = (|| {
            // Volume removal is one-way on the control link: the removals
            // sent before this finish before the archive, on its own
            // connection, is published.
            vm.ping()?;
            let stream = vm.connect(asagiri_proto::COPY_PORT)?;
            let mut guest = std::fs::File::from(stream.fd.try_clone()?);
            let mut frame = Vec::new();
            asagiri_proto::encode_copy(&mut frame, copy_op::CHECKPOINT_VOLUME, &id, name, 0, &[] as &[&str], source, &[destination]);
            io::Write::write_all(&mut guest, &frame)?;
            checkpoint_api::finished(guest)?;
            self.lock_volumes().publish_restored(destination).map_err(Error::Io)
        })();
        self.lock_volumes().release(destination);
        if result? {
            self.emit_volume("create", destination);
        }
        Ok(())
    }

    pub fn checkpoint_live(&self, key: &str, name: &str, external_network: bool) -> Result<(), Error> {
        let id = self.resolve(key)?;
        let lifecycle = self.lifecycle(&id)?;
        let _capture = lifecycle.lock().unwrap_or_else(|e| e.into_inner());
        let (volumes, network) = self.checkpoint_config(&id, name, external_network)?;
        self.capture_prepared(&id, name, external_network, &volumes, &network)
    }

    /// The volume and network descriptions a capture stores beside the
    /// process, each as JSON.
    pub(super) fn checkpoint_config(&self, id: &str, name: &str, external_network: bool) -> Result<(String, String), Error> {
        self.with(id, Container::ensure_unfenced)??;
        let networks = self.lock_net().all().to_vec();
        let overlays: Vec<_> = networks.iter().filter(|n| self.swarm.is_overlay(&n.name)).map(|n| n.name.clone()).collect();
        let (running, mounts, mut network) =
            self.with(id, |c| (c.status == Status::Running, c.spec.mount_info.clone(), api::checkpoint_network(c, &networks, &overlays)))?;
        if !running {
            return Err(conflict("checkpoint capture requires a running container"));
        }
        if external_network {
            let bridges = network["networks"].as_array().is_some_and(|defs| !defs.is_empty() && defs.iter().all(|net| net["Driver"] == "bridge"));
            if !bridges || network["mode"].as_str().is_none_or(|mode| mode == "host" || mode == "none" || mode.starts_with("container:")) {
                return Err(conflict("external-network capture requires a container with its own engine-managed bridge network"));
            }
            network["externalNetwork"] = serde_json::json!(asagiri_proto::CHECKPOINT_NETNS);
        }
        let network = network.to_string();
        let mut volumes = Vec::new();
        for mount in mounts.iter().filter(|m| m["Type"] == "volume") {
            let volume = mount["Name"].as_str().and_then(|name| self.volume_get(name)).ok_or_else(|| conflict("checkpoint volume metadata is missing"))?;
            if !volume.options.is_empty() {
                return Err(conflict(format!("checkpoint of volume {} with external driver options is unsupported", volume.name)));
            }
            volumes.push(serde_json::json!({"name": volume.name, "target": mount["Destination"], "readOnly": mount["RW"] == false}));
        }
        let manifest = if volumes.is_empty() { String::new() } else { serde_json::Value::Array(volumes).to_string() };
        if manifest.len() + network.len() + id.len() + name.len() + 32 > asagiri_proto::MAX_FRAME {
            return Err(conflict("checkpoint configuration exceeds the guest protocol limit"));
        }
        Ok((manifest, network))
    }

    pub(super) fn capture_prepared(&self, id: &str, name: &str, external_network: bool, volumes: &str, network: &str) -> Result<(), Error> {
        match self.vm()?.checkpoint_live(asagiri_proto::CheckpointSpec { id, name, leave_running: true, volume_mounts: volumes, network, external_network }) {
            Ok(()) => {
                if let Some(c) = self.lock().containers.get_mut(id).filter(|c| c.paused) {
                    c.checkpoint.captured = Some(name.to_owned());
                }
                Ok(())
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => Err(conflict(error.to_string())),
            Err(error) => Err(Error::Io(error)),
        }
    }
}
