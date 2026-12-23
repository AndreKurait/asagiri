//! The images a classic `POST /build` started from, recorded in the image
//! store. Docker's classic builder pulls each `FROM` (and `COPY --from=`)
//! image, so `docker image inspect` and `docker run` find it afterwards;
//! BuildKit keeps them in its own store only.
//!
//! Which images, and which digests, come from the finished build's own
//! provenance, never from the Dockerfile or the progress text. A name the
//! store already has stays on the image it is on, unless the build asked for
//! `--pull`. The build is done by then: whatever fails here is a warning.

use std::os::unix::net::UnixStream;

use serde_json::Value;

use asagiri_image::store::{digest_hex, sha256_digest};
use asagiri_image::{Cancel, Client, Credentials, Image, Platform, Reference};

use super::{Engine, Options, Out, Request};

/// Largest build record or provenance read from the builder.
const MAX_METADATA: u64 = 16 << 20;

/// An image the build resolved.
#[derive(Debug)]
struct Parent {
    /// As the Dockerfile named it.
    name: Reference,
    /// What the registry answered then: a manifest's digest or an index's.
    digest: String,
    platform: Platform,
}

/// `buildctl build --ref-file`'s file, in the build's work folder.
pub(super) fn ref_file(dir: &str) -> String {
    format!("{dir}/build.ref")
}

/// Undoes the percent-encoding of a package URL's parts.
fn decode(text: &str) -> Result<String, String> {
    let bad = || format!("invalid source package URL: {text}");
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let mut digit = || bytes.next().and_then(|b| (b as char).to_digit(16));
        let (Some(high), Some(low)) = (digit(), digit()) else { return Err(bad()) };
        out.push((high * 16 + low) as u8);
    }
    String::from_utf8(out).map_err(|_| bad())
}

/// The registry images in a build's provenance (SLSA v1, or v0.2 from an
/// older BuildKit), without the image of a `# syntax=` line: Docker's
/// classic builder does not run one.
fn parents(provenance: &Value, asked: &str) -> Result<Vec<Parent>, String> {
    let predicate = provenance.get("predicate").unwrap_or(provenance);
    let materials = predicate
        .pointer("/buildDefinition/resolvedDependencies")
        .or_else(|| predicate.get("materials"))
        .and_then(Value::as_array)
        .ok_or("the provenance lists no sources")?;
    let frontend = predicate
        .pointer("/buildDefinition/externalParameters/request/args/source")
        .or_else(|| predicate.pointer("/invocation/parameters/args/source"))
        .and_then(Value::as_str)
        .and_then(|s| Reference::parse(s).ok());
    let mut found = Vec::new();
    for material in materials {
        let Some(image) = material["uri"].as_str().and_then(|u| u.strip_prefix("pkg:docker/")) else { continue };
        let (image, qualifiers) = image.split_once('?').unwrap_or((image, ""));
        let (name, tag) = image.split_once('@').unwrap_or((image, ""));
        let mut reference = decode(name)?;
        if !tag.is_empty() {
            reference = format!("{reference}:{}", decode(tag)?);
        }
        let mut platform = asked.to_owned();
        for (key, value) in qualifiers.split('&').filter_map(|q| q.split_once('=')) {
            match key {
                "digest" => reference = format!("{reference}@{}", decode(value)?),
                "platform" => platform = decode(value)?,
                _ => {}
            }
        }
        let name = Reference::parse(&reference).map_err(|e| e.to_string())?;
        if frontend.as_ref() == Some(&name) {
            continue;
        }
        let digest = format!("sha256:{}", material["digest"]["sha256"].as_str().ok_or_else(|| format!("{reference} has no digest"))?);
        digest_hex(&digest).map_err(|e| e.to_string())?;
        let platform = if platform.is_empty() {
            Platform::host_linux()
        } else {
            Platform::parse(&platform).ok_or_else(|| format!("{reference} has an invalid platform: {platform}"))?
        };
        found.push(Parent { name, digest, platform });
    }
    Ok(found)
}

/// The descriptors (digest, size) of the provenance of build `reference`,
/// from `buildctl debug histories`' JSON lines. A build of nothing but
/// `FROM scratch` has none.
fn provenance(history: &str, reference: &str) -> Result<Vec<(String, u64)>, String> {
    let mut found = Vec::new();
    for line in history.lines().filter(|l| !l.trim().is_empty()) {
        let event: Value = serde_json::from_str(line).map_err(|e| e.to_string())?;
        let record = &event["record"];
        if record["Ref"] != reference {
            continue;
        }
        let platforms = record["Results"].as_object().into_iter().flat_map(|m| m.values());
        for item in std::iter::once(&record["Result"]).chain(platforms).filter_map(|r| r["Attestations"].as_array()).flatten() {
            if !item["annotations"]["in-toto.io/predicate-type"].as_str().is_some_and(|t| t.starts_with("https://slsa.dev/provenance/")) {
                continue;
            }
            let digest = item["digest"].as_str().ok_or("the provenance has no digest")?;
            digest_hex(digest).map_err(|e| e.to_string())?;
            let size = item["size"].as_u64().filter(|s| *s <= MAX_METADATA).ok_or("the provenance has no valid size")?;
            let entry = (digest.to_owned(), size);
            if !found.contains(&entry) {
                found.push(entry);
            }
        }
    }
    Ok(found)
}

/// The credentials for `registry` in the CLI's `X-Registry-Config`; never
/// another registry's.
fn credentials(header: Option<&str>, registry: &str) -> Option<Credentials> {
    let servers: Value = serde_json::from_slice(&asagiri_image::b64::decode(header?)?).ok()?;
    servers.as_object()?.iter().find_map(|(server, value)| {
        let host = server.trim_start_matches("https://").trim_start_matches("http://").split('/').next().unwrap_or_default();
        let hub = registry == "docker.io" && matches!(host, "index.docker.io" | "registry-1.docker.io");
        (host == registry || hub).then(|| Credentials::from_header(&asagiri_image::b64::encode(value.to_string().as_bytes())))?
    })
}

/// Whether the store's image of that name stays as it is.
fn keeps(existing: Option<&Image>, parent: &Parent, pull: bool) -> bool {
    existing.is_some_and(|i| {
        !pull
            // Built or loaded here: no registry has a newer one.
            || i.local_tag
            || i.repo_digest().is_none()
            || i.digest == parent.digest
            || i.index_digest.as_deref() == Some(&parent.digest)
    })
}

fn capture(engine: &Engine, id: &str, argv: &[&str]) -> Result<String, String> {
    match engine.exec_capture(id, argv).map_err(|e| format!("{e:?}"))? {
        (0, text) if text.len() as u64 <= MAX_METADATA => Ok(text),
        (0, _) => Err(format!("{} answered more than {} MiB", argv[0], MAX_METADATA >> 20)),
        (code, text) => Err(format!("{} exited with code {code}: {}", argv[0], text.trim())),
    }
}

fn resolved(engine: &Engine, id: &str, dir: &str, o: &Options) -> Result<Vec<Parent>, String> {
    let reference = capture(engine, id, &["cat", &ref_file(dir)])?;
    let reference = reference.trim();
    // It goes into the template below.
    if reference.is_empty() || !reference.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("the build has no valid reference".into());
    }
    // `histories` cannot select one build; its template can (an empty line
    // for each of the others).
    let format = format!("{{{{if eq .Record.Ref \"{reference}\"}}}}{{{{json .}}}}{{{{end}}}}");
    let history = capture(engine, id, &["buildctl", "debug", "histories", "--format", &format])?;
    let mut found = Vec::new();
    for (digest, size) in provenance(&history, reference)? {
        let text = capture(engine, id, &["buildctl", "debug", "get", &digest])?;
        if text.len() as u64 != size || sha256_digest(text.as_bytes()) != digest {
            return Err("the provenance does not match its digest".into());
        }
        found.extend(parents(&serde_json::from_str(&text).map_err(|e| e.to_string())?, &o.platform)?);
    }
    Ok(found)
}

/// Pulls exactly what the build used, by digest, and records it by name.
fn record(engine: &Engine, req: &Request, parent: &Parent, probe: &UnixStream) -> Result<(), String> {
    let name = parent.name.short();
    // The same plugin checks as `docker pull`.
    if let Some(b) = engine.plugins.run_checks("before-pull", &name).into_iter().find(|c| c.answer == "block") {
        return Err(format!("{} blocked pulling it: {}", b.plugin_name, b.reason));
    }
    let client = Client::new().with_credentials(credentials(req.header("X-Registry-Config"), &parent.name.registry));
    let pinned = Reference { reference: parent.digest.clone(), ..parent.name.clone() };
    let cancel = Cancel::new();
    let progress = |_| {
        if super::super::ops::gone(probe) {
            cancel.cancel();
        }
    };
    let (mut image, pins) = client.fetch_tee(&engine.store, &pinned, &parent.platform, &progress, &cancel, None).map_err(|e| e.to_string())?;
    image.name = name;
    engine.prepare_and_record(&image, pins, &|| cancel.is_cancelled()).map_err(|e| e.to_string())?;
    engine.emit_image("pull", &image.config_digest, &image.name);
    Ok(())
}

/// Records the parents of the build that just finished in `dir`.
pub(super) fn register(engine: &Engine, id: &str, dir: &str, req: &Request, o: &Options, out: &mut Out<'_>, probe: &UnixStream) {
    let found = match resolved(engine, id, dir, o) {
        Ok(found) => found,
        Err(e) => {
            crate::diag::warn!("the images a build started from are unknown", error = e);
            return;
        }
    };
    // Blobs land before the image is recorded: hold the collector off them.
    let _gc = engine.gc.job();
    for parent in found {
        if out.broken || super::super::ops::gone(probe) {
            return;
        }
        let name = parent.name.short();
        let result = match engine.image(&name) {
            Ok(existing) if keeps(existing.as_ref(), &parent, o.pull) => continue,
            Ok(_) => {
                if !o.quiet {
                    out.stream(&format!("Adding {name} to the images\n"));
                }
                record(engine, req, &parent, probe)
            }
            Err(e) => Err(e.to_string()),
        };
        if let Err(e) = result {
            crate::diag::warn!("an image a build started from was not recorded", image = name, error = e);
            if !o.quiet {
                out.stream(&format!("Warning: the build is complete, but {name} was not added to the images: {e}\n"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn material(uri: &str) -> Value {
        json!({"uri": uri, "digest": {"sha256": "a".repeat(64)}})
    }

    fn v1(materials: Value) -> Value {
        json!({"buildDefinition": {"resolvedDependencies": materials}})
    }

    #[test]
    fn a_tag_keeps_its_name_and_the_digest_the_build_resolved() {
        // As the pinned BuildKit writes it (`buildctl debug get`).
        let found = parents(&v1(json!([material("pkg:docker/registry.example/team/base@stable?platform=linux%2Farm64")])), "linux/amd64").unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].name.short(), "registry.example/team/base:stable");
        assert_eq!(found[0].digest, format!("sha256:{}", "a".repeat(64)));
        assert_eq!(found[0].platform.to_string(), "linux/arm64");
    }

    #[test]
    fn a_digest_is_named_by_digest_with_or_without_a_tag() {
        for uri in ["pkg:docker/alpine?digest=sha256:", "pkg:docker/alpine@3.21?digest=sha256%3A"] {
            let uri = format!("{uri}{}&platform=linux%2Famd64", "a".repeat(64));
            let found = parents(&v1(json!([material(&uri)])), "").unwrap();
            assert_eq!(found[0].name.short(), format!("alpine@sha256:{}", "a".repeat(64)), "{uri}");
        }
    }

    #[test]
    fn only_registry_images_the_dockerfile_names_are_parents() {
        let materials = json!([
            material("pkg:docker/docker/dockerfile@1"),
            material("pkg:docker/alpine@3.21?platform=linux%2Famd64"),
            {"uri": "pkg:oci/local@latest"},
            {"uri": "git+https://example.org/source"},
        ]);
        let mut proof = v1(materials.clone());
        proof["buildDefinition"]["externalParameters"] = json!({"request": {"frontend": "gateway.v0", "args": {"source": "docker/dockerfile:1"}}});
        let old = json!({"predicate": {"materials": materials, "invocation": {"parameters": {"args": {"source": "docker/dockerfile:1"}}}}});
        for proof in [proof, old] {
            let names: Vec<String> = parents(&proof, "").unwrap().iter().map(|p| p.name.short()).collect();
            assert_eq!(names, ["alpine:3.21"]);
        }
        assert!(parents(&v1(json!([])), "").unwrap().is_empty());
    }

    #[test]
    fn a_source_without_a_valid_digest_or_name_is_refused() {
        assert!(parents(&json!({}), "").is_err());
        assert!(parents(&v1(json!([{"uri": "pkg:docker/alpine@latest"}])), "").is_err());
        assert!(parents(&v1(json!([{"uri": "pkg:docker/alpine@latest", "digest": {"sha256": "bad"}}])), "").is_err());
        assert!(parents(&v1(json!([material("pkg:docker/alpine@%XY")])), "").is_err());
        assert!(parents(&v1(json!([material("pkg:docker/alpine@%4")])), "").is_err());
    }

    fn attested(size: u64) -> Value {
        json!({"Attestations": [{
            "media_type": "application/vnd.in-toto+json", "digest": format!("sha256:{}", "c".repeat(64)), "size": size,
            "annotations": {"in-toto.io/predicate-type": "https://slsa.dev/provenance/v1"},
        }]})
    }

    #[test]
    fn provenance_is_read_from_this_builds_record_only() {
        let row = |r: &str, result: Value| json!({"type": 1, "record": {"Ref": r, "Result": result}});
        let rows = format!("\n{}\n\n{}\n", row("other", attested(1)), row("mine", attested(2)));
        assert_eq!(provenance(&rows, "mine").unwrap(), [(format!("sha256:{}", "c".repeat(64)), 2)]);
        assert!(provenance(&rows, "neither").unwrap().is_empty());
        assert!(provenance(&row("mine", attested(MAX_METADATA + 1)).to_string(), "mine").is_err());
        let platforms = json!({"record": {"Ref": "mine", "Result": null, "Results": {"linux/amd64": attested(3)}}});
        assert_eq!(provenance(&platforms.to_string(), "mine").unwrap()[0].1, 3);
        assert!(provenance("not json", "mine").is_err());
    }

    #[test]
    fn a_build_from_scratch_has_no_parents() {
        // The pinned BuildKit's record of `FROM scratch` with one LABEL.
        let result = json!({"ResultDeprecated": {"digest": "sha256:x", "size": 288}, "Results": {"0": {"digest": "sha256:x", "size": 288}}});
        assert!(provenance(&json!({"record": {"Ref": "mine", "Result": result}}).to_string(), "mine").unwrap().is_empty());
    }

    #[test]
    fn a_registry_gets_its_own_credentials_only() {
        let header = asagiri_image::b64::encode(
            json!({
                "https://registry.example/": {"username": "alice", "password": "one"},
                "https://index.docker.io/v1/": {"auth": asagiri_image::b64::encode(b"bob:two")},
            })
            .to_string()
            .as_bytes(),
        );
        assert_eq!(credentials(Some(&header), "registry.example").unwrap().username, "alice");
        assert_eq!(credentials(Some(&header), "docker.io").unwrap().username, "bob");
        assert!(credentials(Some(&header), "other.example").is_none());
        assert!(credentials(None, "registry.example").is_none());
    }

    #[test]
    fn a_name_in_use_moves_only_on_pull_to_another_registry_image() {
        let parent = &parents(&v1(json!([material("pkg:docker/alpine@3.21")])), "linux/amd64").unwrap()[0];
        let mut image = Image {
            name: "alpine:3.21".into(),
            digest: format!("sha256:{}", "b".repeat(64)),
            index_digest: None,
            local_tag: false,
            config_digest: format!("sha256:{}", "d".repeat(64)),
            layers: Vec::new(),
            size: 0,
            platform: "linux/amd64".into(),
            created: String::new(),
            pulled_at: 0,
            config: Default::default(),
            mirror: None,
        };
        assert!(!keeps(None, parent, false), "an absent image is added");
        assert!(keeps(Some(&image), parent, false), "without --pull the name stays");
        assert!(!keeps(Some(&image), parent, true), "--pull moves it");
        image.index_digest = Some(parent.digest.clone());
        assert!(keeps(Some(&image), parent, true), "already the one the build used");
        image.index_digest = None;
        image.local_tag = true;
        assert!(keeps(Some(&image), parent, true), "a local tag stays");
        image.local_tag = false;
        image.digest = image.config_digest.clone();
        assert!(keeps(Some(&image), parent, true), "an image no registry has stays");
    }
}
