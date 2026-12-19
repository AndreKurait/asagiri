//! containerd.services.containers.v1.Containers (DESIGN.md 2.5, 3.3).
//!
//! A container is a record: an image name, a runtime, an OCI spec and the
//! snapshot its task will run on. Nothing runs until Tasks.Create. The spec
//! is checked against Asagiri's policy (`spec::lower`) when the record is
//! made, so a spec Asagiri would refuse fails at `ctr c create`, as runc users
//! expect. In `moby`, Docker's containers are shown read-only.

use std::sync::Arc;

use asagiri_api_proto::containerd::events as ev;
use asagiri_api_proto::containerd::services::containers::v1::{
    container::Runtime, containers_server, Container, CreateContainerRequest, CreateContainerResponse, DeleteContainerRequest, GetContainerRequest, GetContainerResponse,
    ListContainerMessage, ListContainersRequest, ListContainersResponse, UpdateContainerRequest, UpdateContainerResponse,
};
use tonic::codegen::BoxStream;
use tonic::{Request, Response, Status};

use super::{blocking, required, status, Ctx};
use crate::daemon::events::{Event, MOBY};
use crate::daemon::filter::{Fields, Filter};
use crate::daemon::meta::{self, timestamp, AnyRec, ContainerRec, Error, Labels};

#[derive(Debug)]
pub struct Service(pub Arc<Ctx>);

/// The OCI runtime spec's type URL in an `Any`.
pub const SPEC_TYPE: &str = "types.containerd.io/opencontainers/runtime-spec/1/Spec";
/// The runtime names a client may ask for: all are Asagiri's.
pub const RUNTIMES: [&str; 4] = ["io.containerd.runc.v2", "io.containerd.runc.v1", "io.containerd.nerdbox.v1", "io.containerd.asagiri.v1"];
/// What Asagiri reports as the runtime of Docker's containers.
const DOCKER_RUNTIME: &str = "io.containerd.runc.v2";

pub fn check_runtime(name: &str) -> Result<(), Error> {
    if name.is_empty() || RUNTIMES.contains(&name) {
        return Ok(());
    }
    Err(Error::Invalid(format!("runtime {name:?} is not supported: Asagiri runs every container itself ({})", RUNTIMES.join(", "))))
}

fn any_rec(a: Option<prost_types::Any>) -> Option<AnyRec> {
    a.map(|a| AnyRec { type_url: a.type_url, value: a.value })
}

fn any_pb(a: &Option<AnyRec>) -> Option<prost_types::Any> {
    a.as_ref().map(|a| prost_types::Any { type_url: a.type_url.clone(), value: a.value.clone() })
}

pub fn to_pb(id: &str, c: &ContainerRec) -> Container {
    Container {
        id: id.to_owned(),
        labels: c.labels.clone().into_iter().collect(),
        image: c.image.clone(),
        runtime: Some(Runtime { name: c.runtime.clone(), options: any_pb(&c.runtime_options) }),
        spec: any_pb(&c.spec),
        snapshotter: c.snapshotter.clone(),
        snapshot_key: c.snapshot_key.clone(),
        created_at: Some(timestamp(c.created)),
        updated_at: Some(timestamp(c.updated)),
        extensions: c.extensions.iter().map(|(k, v)| (k.clone(), prost_types::Any { type_url: v.type_url.clone(), value: v.value.clone() })).collect(),
        sandbox: c.sandbox.clone(),
    }
}

/// The OCI spec of a record, as JSON.
pub fn spec_json(c: &ContainerRec) -> Result<serde_json::Value, Error> {
    let a = c.spec.as_ref().ok_or_else(|| Error::Invalid("container has no spec".into()))?;
    if a.type_url != SPEC_TYPE && !a.type_url.ends_with("/runtime-spec/1/Spec") {
        return Err(Error::Invalid(format!("spec type {:?} is not an OCI runtime spec", a.type_url)));
    }
    serde_json::from_slice(&a.value).map_err(|e| Error::Invalid(format!("spec: {e}")))
}

/// The largest OCI spec a container record keeps, and the most its
/// extensions may hold together.
const MAX_SPEC: usize = 1 << 20;

/// Asagiri's policy, checked at create and update.
fn check(id: &str, ns: &str, c: &ContainerRec) -> Result<(), Error> {
    check_runtime(&c.runtime)?;
    super::snapshots::check_name(&c.snapshotter).map_err(|s| Error::Invalid(s.message().to_owned()))?;
    if !c.snapshot_key.is_empty() {
        meta::validate_key(&c.snapshot_key)?;
    }
    meta::validate_labels(&c.labels)?;
    // Every record is cloned and rewritten with its namespace on each
    // change: its size is bounded.
    if c.spec.as_ref().is_some_and(|a| a.value.len() > MAX_SPEC) {
        return Err(Error::Invalid(format!("spec over {MAX_SPEC} bytes")));
    }
    if c.extensions.values().map(|a| a.value.len() + a.type_url.len()).sum::<usize>() > MAX_SPEC {
        return Err(Error::Invalid(format!("extensions over {MAX_SPEC} bytes in all")));
    }
    if c.spec.is_some() {
        let owner = crate::daemon::engine::Owner { namespace: ns.to_owned(), id: id.to_owned() };
        crate::daemon::spec::lower(&spec_json(c)?, owner, &c.image).map_err(|r| Error::Invalid(format!("spec refused: {r}")))?;
    }
    if c.extensions.len() > meta::MAX_LABELS {
        return Err(Error::Invalid("too many extensions".into()));
    }
    Ok(())
}

fn read_only() -> Status {
    Status::failed_precondition("the moby namespace is Docker's: its containers are read-only here (use the docker CLI)")
}

/// Docker's containers as containerd sees them in `moby`.
fn moby(ctx: &Ctx) -> Vec<Container> {
    ctx.engine.each(|c| {
        let labels = c.spec.labels.as_object().map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect()).unwrap_or_default();
        let created = c.created.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(0);
        Some(Container {
            id: c.id.clone(),
            labels,
            image: c.spec.image.clone(),
            runtime: Some(Runtime { name: DOCKER_RUNTIME.into(), options: None }),
            spec: None,
            snapshotter: super::snapshots::NAME.into(),
            snapshot_key: c.id.clone(),
            created_at: Some(timestamp(created)),
            updated_at: Some(timestamp(created)),
            extensions: Default::default(),
            sandbox: String::new(),
        })
    })
}

struct F<'a>(&'a Container);

impl Fields for F<'_> {
    fn field(&self, path: &[String]) -> Option<String> {
        let c = self.0;
        let v = match path.first()?.as_str() {
            "id" => c.id.clone(),
            "image" => c.image.clone(),
            "runtime" if path.get(1).map(String::as_str) == Some("name") => c.runtime.as_ref()?.name.clone(),
            "snapshotter" => c.snapshotter.clone(),
            "snapshot_key" | "snapshotkey" => c.snapshot_key.clone(),
            "sandbox" => c.sandbox.clone(),
            "labels" => c.labels.get(&path[1..].join("."))?.clone(),
            _ => return None,
        };
        (!v.is_empty()).then_some(v)
    }
}

fn list(ctx: &Ctx, ns: &str, filters: &[String]) -> Result<Vec<Container>, Status> {
    let filter = Filter::parse_all(filters).map_err(|e| Status::invalid_argument(e.to_string()))?;
    let all = if ns == MOBY { moby(ctx) } else { ctx.meta.read(ns, |s| s.containers.iter().map(|(id, c)| to_pb(id, c)).collect()) };
    Ok(all.into_iter().filter(|c| filter.matches(&F(c))).collect())
}

fn create(ctx: &Ctx, ns: &str, c: Container) -> Result<Container, Error> {
    meta::validate_identifier(&c.id).map_err(Error::Invalid)?;
    let now = meta::now();
    let runtime = c.runtime.unwrap_or_default();
    if runtime.name.is_empty() {
        return Err(Error::Invalid("container.Runtime.Name must be set".into()));
    }
    let rec = ContainerRec {
        labels: c.labels.into_iter().collect(),
        image: c.image,
        runtime: runtime.name,
        runtime_options: any_rec(runtime.options),
        spec: any_rec(c.spec),
        snapshotter: c.snapshotter,
        snapshot_key: c.snapshot_key,
        created: now,
        updated: now,
        extensions: c.extensions.into_iter().map(|(k, v)| (k, AnyRec { type_url: v.type_url, value: v.value })).collect(),
        sandbox: c.sandbox,
    };
    if rec.spec.is_none() {
        return Err(Error::Invalid("container.Spec must be set".into()));
    }
    wasm_refused(ctx, ns, &rec.image)?;
    check(&c.id, ns, &rec)?;
    let id = c.id;
    ctx.meta.mutate(ns, |s| {
        if s.containers.contains_key(&id) {
            return Err(Error::Exists(format!("container {id:?}: already exists")));
        }
        if s.containers.len() >= meta::MAX_CONTAINERS {
            return Err(Error::TooMany(format!("at most {} containers in a namespace", meta::MAX_CONTAINERS)));
        }
        s.containers.insert(id.clone(), rec.clone());
        Ok(())
    })?;
    let pb = to_pb(&id, &rec);
    ctx.engine.bus.publish(&Event::new(
        ns,
        "/containers/create",
        &ev::ContainerCreate { id: id.clone(), image: rec.image.clone(), runtime: Some(ev::container_create::Runtime { name: rec.runtime.clone(), options: any_pb(&rec.runtime_options) }) },
        vec![("id", id), ("image", rec.image.clone())],
    ));
    Ok(pb)
}

/// A container of a WASI/Wasm image is refused at create, as `docker
/// create` refuses it. An image that is not stored is left to the task.
fn wasm_refused(ctx: &Ctx, ns: &str, image: &str) -> Result<(), Error> {
    if image.is_empty() {
        return Ok(());
    }
    let stored = if ns == MOBY {
        super::moby::image(&ctx.engine.store, image)
    } else {
        super::images::get(ctx, ns, image).and_then(|rec| super::moby::image_for(&ctx.engine.store, image, &rec.target).ok())
    };
    match stored.and_then(|i| crate::daemon::api::image_wasm_refusal(&ctx.engine, image, &i)) {
        Some(why) => Err(Error::Invalid(why)),
        None => Ok(()),
    }
}

fn update(ctx: &Ctx, ns: &str, c: Container, paths: Vec<String>) -> Result<Container, Error> {
    let id = c.id.clone();
    let given: Labels = c.labels.clone().into_iter().collect();
    let next = ctx.meta.mutate(ns, |s| {
        let cur = s.containers.get(&id).cloned().ok_or_else(|| Error::NotFound(format!("container {id:?}: not found")))?;
        let mut next = cur.clone();
        if let Some(r) = &c.runtime
            && !r.name.is_empty()
            && r.name != cur.runtime
        {
            return Err(Error::Invalid("container.Runtime.Name field is immutable".into()));
        }
        if !c.snapshotter.is_empty() && c.snapshotter != cur.snapshotter {
            return Err(Error::Invalid("container.Snapshotter field is immutable".into()));
        }
        // No mask: containerd replaces these.
        let paths: Vec<String> = if paths.is_empty() { ["labels", "spec", "extensions", "image", "snapshotkey"].map(String::from).to_vec() } else { paths.clone() };
        next.labels = meta::apply_labels(&cur.labels, &given, &paths, &mut |p| {
            match p {
                "image" => next.image = c.image.clone(),
                "spec" => next.spec = any_rec(c.spec.clone()),
                "snapshotkey" | "snapshot_key" => next.snapshot_key = c.snapshot_key.clone(),
                "runtime" => next.runtime_options = any_rec(c.runtime.clone().and_then(|r| r.options)),
                "extensions" => next.extensions = c.extensions.iter().map(|(k, v)| (k.clone(), AnyRec { type_url: v.type_url.clone(), value: v.value.clone() })).collect(),
                p if p.starts_with("extensions.") => {
                    let k = &p["extensions.".len()..];
                    match c.extensions.get(k) {
                        Some(v) => next.extensions.insert(k.to_owned(), AnyRec { type_url: v.type_url.clone(), value: v.value.clone() }),
                        None => next.extensions.remove(k),
                    };
                }
                p => return Err(Error::Invalid(format!("cannot update {p:?} field on container {id:?}"))),
            }
            Ok(())
        })?;
        check(&id, ns, &next)?;
        next.updated = meta::now();
        s.containers.insert(id.clone(), next.clone());
        Ok(next)
    })?;
    ctx.engine.bus.publish(&Event::new(
        ns,
        "/containers/update",
        &ev::ContainerUpdate { id: id.clone(), image: next.image.clone(), labels: next.labels.clone().into_iter().collect(), snapshot_key: next.snapshot_key.clone() },
        vec![("id", id.clone()), ("image", next.image.clone())],
    ));
    Ok(to_pb(&id, &next))
}

fn delete(ctx: &Ctx, ns: &str, id: &str) -> Result<(), Error> {
    if super::tasks::exists(ns, id) {
        return Err(Error::Precondition(format!("cannot delete container {id:?}: it has a task; delete the task first")));
    }
    ctx.meta.mutate(ns, |s| s.containers.remove(id).map(drop).ok_or_else(|| Error::NotFound(format!("container {id:?}: not found"))))?;
    ctx.engine.bus.publish(&Event::new(ns, "/containers/delete", &ev::ContainerDelete { id: id.to_owned() }, vec![("id", id.to_owned())]));
    Ok(())
}

#[tonic::async_trait]
impl containers_server::Containers for Service {
    async fn get(&self, req: Request<GetContainerRequest>) -> Result<Response<GetContainerResponse>, Status> {
        let ns = required(&req)?;
        let id = req.into_inner().id;
        let found = if ns == MOBY { moby(&self.0).into_iter().find(|c| c.id == id) } else { self.0.meta.read(&ns, |s| s.containers.get(&id).map(|c| to_pb(&id, c))) };
        let container = found.ok_or_else(|| Status::not_found(format!("container \"{id}\" in namespace \"{ns}\": not found")))?;
        Ok(Response::new(GetContainerResponse { container: Some(container) }))
    }

    async fn list(&self, req: Request<ListContainersRequest>) -> Result<Response<ListContainersResponse>, Status> {
        let ns = required(&req)?;
        let ctx = self.0.clone();
        let filters = req.into_inner().filters;
        let containers = blocking(move || list(&ctx, &ns, &filters)).await??;
        Ok(Response::new(ListContainersResponse { containers }))
    }

    async fn list_stream(&self, req: Request<ListContainersRequest>) -> Result<Response<BoxStream<ListContainerMessage>>, Status> {
        let ns = required(&req)?;
        let ctx = self.0.clone();
        let filters = req.into_inner().filters;
        let containers = blocking(move || list(&ctx, &ns, &filters)).await??;
        let msgs: Vec<Result<ListContainerMessage, Status>> = containers.into_iter().map(|c| Ok(ListContainerMessage { container: Some(c) })).collect();
        Ok(Response::new(Box::pin(tokio_stream::iter(msgs))))
    }

    async fn create(&self, req: Request<CreateContainerRequest>) -> Result<Response<CreateContainerResponse>, Status> {
        let ns = required(&req)?;
        if ns == MOBY {
            return Err(read_only());
        }
        let c = req.into_inner().container.ok_or_else(|| Status::invalid_argument("container is required"))?;
        let ctx = self.0.clone();
        let container = blocking(move || create(&ctx, &ns, c)).await?.map_err(status)?;
        Ok(Response::new(CreateContainerResponse { container: Some(container) }))
    }

    async fn update(&self, req: Request<UpdateContainerRequest>) -> Result<Response<UpdateContainerResponse>, Status> {
        let ns = required(&req)?;
        if ns == MOBY {
            return Err(read_only());
        }
        let r = req.into_inner();
        let c = r.container.ok_or_else(|| Status::invalid_argument("container is required"))?;
        let paths = r.update_mask.map(|m| m.paths).unwrap_or_default();
        let ctx = self.0.clone();
        let container = blocking(move || update(&ctx, &ns, c, paths)).await?.map_err(status)?;
        Ok(Response::new(UpdateContainerResponse { container: Some(container) }))
    }

    async fn delete(&self, req: Request<DeleteContainerRequest>) -> Result<Response<()>, Status> {
        let ns = required(&req)?;
        if ns == MOBY {
            return Err(read_only());
        }
        let id = req.into_inner().id;
        let ctx = self.0.clone();
        blocking(move || delete(&ctx, &ns, &id)).await?.map_err(status)?;
        Ok(Response::new(()))
    }
}

/// A booted engine without a VM, as the containerd services see it, and a
/// WASI/Wasm image `wasi:1` stored with its manifest and recorded in
/// `k8s.io` too; with an `alpine:1` Linux image beside it.
#[cfg(test)]
pub(crate) fn wasm_fixture(root: &std::path::Path) -> Arc<Ctx> {
    use std::io::Write;
    let engine = crate::daemon::engine::boot_without_vm(root);
    let put = |bytes: &[u8]| {
        let mut w = engine.store.ingest().unwrap();
        w.write_all(bytes).unwrap();
        w.finish().unwrap()
    };
    for (name, os, arch) in [("wasi:1", "wasi", "wasm"), ("alpine:1", "linux", "arm64")] {
        let cfg = serde_json::json!({"os": os, "architecture": arch, "created": "2026-01-01T00:00:00Z", "config": {"Cmd": ["/app.wasm"]}, "rootfs": {"type": "layers", "diff_ids": []}});
        let (config, config_size) = put(&serde_json::to_vec(&cfg).unwrap());
        let manifest = serde_json::json!({"schemaVersion": 2, "mediaType": "application/vnd.oci.image.manifest.v1+json", "config": {"mediaType": "application/vnd.oci.image.config.v1+json", "digest": config, "size": config_size}, "layers": []});
        let (manifest, manifest_size) = put(&serde_json::to_vec(&manifest).unwrap());
        let mut image = asagiri_image::archive::from_config(name.into(), &config, &cfg, Vec::new());
        image.digest = manifest.clone();
        engine.store.put_image(image).unwrap();
        let target = meta::Target { media_type: "application/vnd.oci.image.manifest.v1+json".into(), digest: manifest, size: manifest_size as i64, annotations: Labels::new() };
        engine
            .meta
            .mutate(crate::daemon::cri::NS, |s| {
                s.images.insert(format!("docker.io/library/{name}"), meta::ImageRec { target, ..Default::default() });
                Ok(())
            })
            .unwrap();
    }
    Arc::new(Ctx {
        meta: engine.meta.clone(),
        engine,
        uuid: String::new(),
        cri: Default::default(),
        streams: Default::default(),
        cgroups: Default::default(),
        keepers: Default::default(),
    })
}

#[cfg(test)]
mod wasm_tests {
    use super::*;

    /// The containerd API's container create refuses a WASI/Wasm image as
    /// `docker create` does, in Docker's namespace and in another; a Linux
    /// image, and one not stored, are taken.
    #[test]
    fn a_wasm_image_is_refused_at_container_create() {
        let root = std::env::temp_dir().join(format!("asagiri-ctrd-wasm-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let ctx = wasm_fixture(&root);
        for (ns, name) in [(MOBY, "wasi:1"), (crate::daemon::cri::NS, "docker.io/library/wasi:1")] {
            match wasm_refused(&ctx, ns, name) {
                Err(Error::Invalid(m)) => assert!(m.contains("is a WASI/Wasm image (wasi/wasm)") && m.contains("does not run WebAssembly"), "{ns}: {m}"),
                other => panic!("{ns} {name}: {other:?}"),
            }
        }
        for (ns, name) in [(MOBY, "alpine:1"), (crate::daemon::cri::NS, "docker.io/library/alpine:1"), (MOBY, "missing:1"), (MOBY, "")] {
            assert!(wasm_refused(&ctx, ns, name).is_ok(), "{ns} {name}");
        }
        // Through create itself: refused before the record is kept.
        let spec = Some(prost_types::Any { type_url: "types.containerd.io/opencontainers/runtime-spec/1/Spec".into(), value: br#"{"ociVersion": "1.2.0"}"#.to_vec() });
        let c = |id: &str, image: &str| Container { id: id.into(), image: image.into(), runtime: Some(Runtime { name: "io.containerd.runc.v2".into(), options: None }), spec: spec.clone(), ..Default::default() };
        match create(&ctx, MOBY, c("w2", "wasi:1")) {
            Err(Error::Invalid(m)) => assert!(m.contains("WASI/Wasm"), "{m}"),
            other => panic!("{other:?}"),
        }
        assert!(ctx.meta.read(MOBY, |s| !s.containers.contains_key("w2")));
        drop(ctx);
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[cfg(test)]
mod size_tests {
    use super::*;

    #[test]
    fn a_container_record_is_bounded_in_size() {
        let big = meta::AnyRec { type_url: "types.containerd.io/opencontainers/runtime-spec/1/Spec".into(), value: vec![b' '; 15 << 20] };
        let c = ContainerRec { runtime: Default::default(), spec: Some(big), ..Default::default() };
        let e = check("c1", "default", &c).err().map(|e| format!("{e:?}")).unwrap_or_default();
        assert!(e.contains("spec over"), "a 15 MiB spec was taken: {e}");
        let mut c = ContainerRec::default();
        for i in 0..20 {
            c.extensions.insert(format!("e{i}"), meta::AnyRec { type_url: "x".into(), value: vec![0; 100 << 10] });
        }
        let e = check("c1", "default", &c).err().map(|e| format!("{e:?}")).unwrap_or_default();
        assert!(e.contains("extensions over"), "{e}");
    }
}
