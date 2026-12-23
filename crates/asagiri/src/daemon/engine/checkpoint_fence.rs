//! Groups of containers in a live checkpoint handoff: captured together,
//! then fenced, so a source whose state may run elsewhere never runs again
//! here until it is released.

use std::collections::BTreeMap;
use std::io;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use asagiri_proto::copy_op;

use super::{Container, Engine, Error, SHUTTING_DOWN, Status, encode_records};

impl Container {
    /// An error while this container is held for a live checkpoint handoff.
    pub(super) fn ensure_unfenced(&self) -> Result<(), Error> {
        match &self.checkpoint.fence {
            Some(name) => Err(Error::Conflict(format!("container {} is fenced for checkpoint {name}", self.name))),
            None => Ok(()),
        }
    }
}

pub enum SourceAction {
    Capture { external_network: bool },
    Fence,
    Release,
    Retire,
}

/// One container of a group about to be captured.
struct Member<'a> {
    id: &'a str,
    paused: bool,
    captured_before: Option<String>,
    volumes: String,
    network: String,
}

fn locked<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(|e| e.into_inner())
}

impl Engine {
    pub(super) fn refuse_fenced(&self, id: &str) -> Result<(), Error> {
        self.lock().containers.get(id).map_or(Ok(()), Container::ensure_unfenced)
    }

    /// Waits for a group operation under way before the daemon stops its
    /// containers, which thaws the paused ones. Nothing without the feature.
    pub(super) fn after_checkpoints(&self) -> Option<MutexGuard<'_, ()>> {
        super::super::live_checkpoint_enabled().then(|| locked(&self.power))
    }

    /// The containers of a group and their lifecycle locks, by id: taking
    /// the locks in this one order cannot deadlock with another group.
    fn checkpoint_members(&self, keys: &[String], role: &str) -> Result<BTreeMap<String, Arc<Mutex<u64>>>, Error> {
        let mut members = BTreeMap::new();
        let state = self.lock();
        for key in keys {
            let id = super::resolve(&state, key)?;
            let lifecycle = state.containers[&id].lifecycle.clone();
            if members.insert(id, lifecycle).is_some() {
                return Err(Error::BadRequest(format!("duplicate {role}")));
            }
        }
        Ok(members)
    }

    pub fn activate_checkpoint_receivers(&self, keys: &[String]) -> Result<(), Error> {
        // Each id is a length and 64 characters in the one guest frame.
        if keys.is_empty() || keys.len() > asagiri_proto::MAX_FRAME.saturating_sub(32) / 68 {
            return Err(Error::BadRequest("invalid checkpoint receiver group size".into()));
        }
        let _power = locked(&self.power);
        if SHUTTING_DOWN.load(Ordering::SeqCst) {
            return Err(Error::Conflict("daemon is shutting down".into()));
        }
        let members = self.checkpoint_members(keys, "checkpoint receiver")?;
        let _guards: Vec<_> = members.values().map(|lock| locked(lock)).collect();
        for id in members.keys() {
            self.with(id, |c| {
                c.ensure_unfenced()?;
                if c.status != Status::Running || !c.in_guest || !c.spec.checkpoint_wait || c.paused {
                    return Err(Error::Conflict(format!("container {id} is not a running checkpoint receiver")));
                }
                Ok(())
            })??;
        }
        let ids: Vec<_> = members.keys().cloned().collect();
        let vm = self.awake().ok_or_else(|| Error::Conflict("receiver guest stopped".into()))?;
        vm.activate_checkpoint_receivers(&ids).map_err(|error| Error::Conflict(error.to_string()))
    }

    pub fn checkpoint_group(&self, name: &str, keys: &[String], action: SourceAction) -> Result<(), Error> {
        if keys.is_empty() {
            return Err(Error::BadRequest("supply at least one source container".into()));
        }
        // A daemon stop thaws ordinary paused containers.
        let _power = locked(&self.power);
        if SHUTTING_DOWN.load(Ordering::SeqCst) {
            return Err(Error::Conflict("daemon is shutting down".into()));
        }
        let members = self.checkpoint_members(keys, "source container")?;
        // No pause, start, stop or removal of any of them meanwhile.
        let _guards: Vec<_> = members.values().map(|lock| locked(lock)).collect();
        let ids: Vec<_> = members.keys().cloned().collect();
        match action {
            SourceAction::Capture { external_network } => self.capture_group_locked(name, &ids, external_network),
            SourceAction::Fence => self.persist_fence(name, &ids, false),
            SourceAction::Release => self.persist_fence(name, &ids, true),
            SourceAction::Retire => self.retire_checkpoint_sources(name, &ids),
        }
    }

    fn retire_checkpoint_sources(&self, name: &str, ids: &[String]) -> Result<(), Error> {
        let mut running = Vec::new();
        {
            let _writing = locked(&self.saving);
            let watching = self.records_replaceable()?;
            let mut state = self.lock();
            for id in ids {
                let c = state.containers.get(id).ok_or_else(|| Error::NotFound(id.clone()))?;
                if c.checkpoint.fence.as_deref() != Some(name) {
                    return Err(Error::Conflict(format!("source {id} is not fenced for checkpoint {name}")));
                }
                match c.status {
                    Status::Running if c.paused && c.in_guest => running.push(id),
                    Status::Exited => {}
                    _ => return Err(Error::Conflict(format!("source {id} is neither paused nor stopped"))),
                }
            }
            for id in ids {
                state.containers.get_mut(id).expect("source still locked").checkpoint.retired = true;
            }
            let snapshot = encode_records(&state)?;
            drop(state);
            // On disk before any process ends: it cannot be undone.
            self.write_records(&snapshot.0, watching, true)?;
        }
        if !running.is_empty() {
            let vm = self.awake().ok_or_else(|| Error::Conflict("source guest stopped during retirement".into()))?;
            for id in running {
                vm.retire_checkpoint_source(id)?;
            }
        }
        let still_there = |state: &mut super::State| ids.iter().any(|id| state.containers.get(id).is_some_and(|c| c.status != Status::Exited));
        let (_state, wait) = self.changed.wait_timeout_while(self.lock(), Duration::from_secs(10), still_there).unwrap_or_else(|e| e.into_inner());
        if wait.timed_out() {
            return Err(Error::Conflict("source exit was not confirmed after retirement".into()));
        }
        Ok(())
    }

    fn capture_group_locked(&self, name: &str, ids: &[String], external_network: bool) -> Result<(), Error> {
        let vm = self.vm()?;
        if !vm.live_checkpoint {
            return Err(Error::Conflict("source checkpoint runtime is unavailable".into()));
        }
        let mut members = Vec::with_capacity(ids.len());
        for id in ids {
            let (paused, captured_before, auto_remove) = self.with(id, |c| (c.paused, c.checkpoint.captured.clone(), c.spec.auto_remove))?;
            if auto_remove {
                return Err(Error::Conflict(format!("source container {id} must be retained")));
            }
            let (volumes, network) = self.checkpoint_config(id, name, external_network)?;
            if vm.checkpoints(id)?.iter().any(|saved| saved == name) {
                return Err(Error::Conflict(format!("checkpoint {name} already exists on {id}")));
            }
            members.push(Member { id, paused, captured_before, volumes, network });
        }

        let mut frozen = Vec::new();
        let mut captured = Vec::new();
        let capture = (|| {
            for member in &members {
                if !member.paused {
                    self.pause_locked(member.id, true)?;
                    frozen.push(member.id);
                }
            }
            for member in &members {
                self.capture_prepared(member.id, name, external_network, &member.volumes, &member.network)?;
                captured.push(member);
            }
            self.persist_fence(name, ids, false)
        })();
        let Err(error) = capture else { return Ok(()) };
        // A fence that may not have reached the disk stays in memory, and
        // the sources stay frozen until a retry of it succeeds.
        let fenced = |state: &super::State| ids.iter().any(|id| state.containers.get(id).is_some_and(|c| c.checkpoint.fence.as_deref() == Some(name)));
        if fenced(&self.lock()) {
            return Err(error);
        }
        let mut failures = Vec::new();
        // Only the captures this request made, under the locks still held.
        for member in captured.into_iter().rev() {
            if let Err(e) = self.checkpoint_copy(member.id, copy_op::CHECKPOINT_DISCARD, name) {
                failures.push(format!("discard {}/{name}: {e}", member.id));
            }
            if let Some(c) = self.lock().containers.get_mut(member.id) {
                c.checkpoint.captured.clone_from(&member.captured_before);
            }
        }
        for id in frozen.into_iter().rev() {
            if let Err(e) = self.pause_locked(id, false) {
                failures.push(format!("unpause {id}: {e}"));
            }
        }
        if failures.is_empty() {
            return Err(error);
        }
        Err(Error::Io(io::Error::other(format!("{error}; incomplete source rollback: {}", failures.join(", ")))))
    }

    fn persist_fence(&self, name: &str, ids: &[String], release: bool) -> Result<(), Error> {
        // The lock every save takes: a transition that fails is in no other
        // save's snapshot.
        let _writing = locked(&self.saving);
        let watching = self.records_replaceable()?;
        let mut state = self.lock();
        for id in ids {
            let c = state.containers.get(id).ok_or_else(|| Error::NotFound(id.clone()))?;
            if release && c.checkpoint.retired {
                return Err(Error::Conflict(format!("checkpoint source {} has been retired", c.name)));
            }
            if c.checkpoint.fence.as_deref() == Some(name) {
                continue;
            }
            c.ensure_unfenced()?;
            if !release && (c.spec.auto_remove || c.status != Status::Running || !c.paused) {
                return Err(Error::Conflict(format!("container {} must be paused and retained to fence its checkpoint", c.name)));
            }
            if !release && c.checkpoint.captured.as_deref() != Some(name) {
                return Err(Error::Conflict(format!("capture checkpoint {name} on {} during its current pause", c.name)));
            }
        }
        let mut released = Vec::new();
        for id in ids {
            let c = state.containers.get_mut(id).expect("members validated under the state lock");
            if release && c.checkpoint.fence.is_some() {
                released.push(id);
            }
            c.checkpoint.fence = (!release).then(|| name.to_owned());
            if !release {
                c.restart_pending = false;
            }
        }
        let snapshot = encode_records(&state);
        drop(state);
        if let Err(e) = snapshot.and_then(|(json, _)| self.write_records(&json, watching, true)) {
            // A release that failed leaves every source fenced here too.
            let mut state = self.lock();
            for id in released {
                state.containers.get_mut(id).expect("member still locked").checkpoint.fence = Some(name.to_owned());
            }
            return Err(Error::Io(io::Error::other(format!("could not persist checkpoint fence; retry before handoff: {e}"))));
        }
        Ok(())
    }
}
