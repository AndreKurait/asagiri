//! `asagiri plugin ...` CLI commands (api/plugins.md §6).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::client;

use super::{bundle, load_manifest, manifest};

const USAGE: &str = "\
usage: asagiri plugin ls                      installed plugins, their state and places
       asagiri plugin search [QUERY]          search the configured plugin directory (none by default)
       asagiri plugin install PATH|NAME [--yes]  installs from a folder, .kpkg, or the configured directory
       asagiri plugin rm NAME
       asagiri plugin on NAME | off NAME
       asagiri plugin show NAME               the manifest's places and permission lines
       asagiri plugin set NAME KEY VALUE      a setting
       asagiri plugin activity [NAME]
       asagiri plugin check [PATH]            reads asagiri-plugin.toml and says what is wrong
       asagiri plugin new NAME [--container]  a starter folder: manifest and program
       asagiri plugin keygen [--out PATH]     generate an Ed25519 publisher signing keypair
       asagiri plugin sign [DIR] [--key PATH] sign a plugin folder (writes asagiri-plugin.sig)
       asagiri plugin sign-index FILE [--key PATH]  sign a directory index.json (writes .sig)
       asagiri plugin pack [DIR] [--out FILE] [--key PATH]  pack a .kpkg bundle
       asagiri plugin NAME COMMAND [ARGS...]  a plugin's own command";

pub fn run(args: &[String]) -> i32 {
    let Some(sub) = args.first().map(String::as_str) else {
        eprintln!("{USAGE}");
        return 2;
    };
    let rest = &args[1..];
    match sub {
        "help" | "-h" | "--help" => {
            println!("{USAGE}");
            0
        }
        "ls" | "list" => cmd_ls(),
        "search" => cmd_search(rest),
        "check" => cmd_check(rest.first().map(String::as_str)),
        "new" => cmd_new(rest),
        "keygen" => cmd_keygen(rest),
        "sign" => cmd_sign(rest),
        "sign-index" => cmd_sign_index(rest),
        "pack" => cmd_pack(rest),
        "install" => cmd_install(rest),
        "rm" | "remove" => cmd_simple_id(rest, "DELETE", ""),
        "on" => cmd_simple_id(rest, "POST", "/on"),
        "off" => cmd_simple_id(rest, "POST", "/off"),
        "show" => cmd_show(rest.first().map(String::as_str)),
        "set" => cmd_set(rest),
        "activity" => cmd_activity(rest.first().map(String::as_str)),
        name => cmd_plugin_command(name, rest),
    }
}

fn cmd_ls() -> i32 {
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let resp = match client::request("GET", "/asagiri/plugins", None) {
        Ok(r) if r.ok() => r.json(),
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            return 1;
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            return 1;
        }
    };
    let list = resp["plugins"].as_array().cloned().unwrap_or_default();
    if list.is_empty() {
        println!("No plugins installed.");
        return 0;
    }
    println!("{:<20} {:<10} {:<10} {:<10} {}", "NAME", "STATE", "RUNS", "VERSION", "DESCRIPTION");
    for p in list {
        let id = sanitize_terminal(p["id"].as_str().unwrap_or(""));
        let state = sanitize_terminal(if p["on"].as_bool().unwrap_or(false) {
            p["state"].as_str().unwrap_or("ready")
        } else {
            "off"
        });
        let runs = sanitize_terminal(p["runs"].as_str().unwrap_or("static"));
        let ver = sanitize_terminal(p["version"].as_str().unwrap_or(""));
        let desc = sanitize_terminal(p["description"].as_str().unwrap_or(""));
        println!("{id:<20} {state:<10} {runs:<10} {ver:<10} {desc}");
    }
    0
}

fn cmd_check(path: Option<&str>) -> i32 {
    let dir = PathBuf::from(path.unwrap_or("."));
    match load_manifest(&dir) {
        Ok(m) => {
            println!("ok: {} {} ({})", m.id, m.version, m.run.as_ref().map_or("static", |r| r.kind()));
            if let Some(r) = &m.run {
                if r.is_wasm() && !dir.join(&r.wasm).exists() {
                    eprintln!("warning: {} does not exist yet (build it before installing)", r.wasm);
                }
            }
            for line in m.perms() {
                println!("  • {line}");
            }
            0
        }
        Err(e) => {
            eprintln!("invalid manifest:\n{e}");
            1
        }
    }
}

fn cmd_install(args: &[String]) -> i32 {
    let mut yes = false;
    let mut path_arg: Option<&str> = None;
    for a in args {
        if a == "--yes" || a == "-y" {
            yes = true;
        } else if path_arg.is_none() {
            path_arg = Some(a.as_str());
        }
    }
    let Some(raw_path) = path_arg else {
        eprintln!("usage: asagiri plugin install PATH|NAME [--yes]");
        return 2;
    };
    // A NAME is fetched by the engine from its configured plugin directory (none by
    // default) and staged under the engine's own plugin state folder, never in /tmp.
    let source = match fs::canonicalize(raw_path) {
        Ok(p) => json!({ "path": p.to_string_lossy() }),
        Err(_) if manifest::valid_id(raw_path) => {
            println!("Fetching {raw_path} from the plugin directory...");
            json!({ "id": raw_path })
        }
        Err(e) => {
            eprintln!("asagiri: can't find {raw_path}: {e}");
            return 1;
        }
    };
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let prompt_resp = match client::request("POST", "/asagiri/plugins/prompt", Some(&source)) {
        Ok(r) if r.ok() => r.json(),
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            return 1;
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            return 1;
        }
    };
    let p = &prompt_resp["plugin"];
    println!(
        "Install {} {} ({})?",
        p["name"].as_str().unwrap_or(""),
        p["version"].as_str().unwrap_or(""),
        p["runs"].as_str().unwrap_or("wasm")
    );
    let pk = p["pubkey"].as_str().unwrap_or("");
    if pk.is_empty() {
        println!("Signature: Unsigned (local)");
    } else {
        println!("Signature: Signed ({pk})");
    }
    println!("It will be able to:");
    if let Some(perms) = p["perms"].as_array() {
        for line in perms {
            if let Some(s) = line.as_str() {
                println!("  • {s}");
            }
        }
    }
    if !yes {
        print!("Allow and install? [y/N] ");
        let _ = io::stdout().flush();
        let mut line = String::new();
        if io::stdin().read_line(&mut line).is_err() {
            return 1;
        }
        let ans = line.trim().to_ascii_lowercase();
        if ans != "y" && ans != "yes" {
            println!("Cancelled.");
            return 0;
        }
    }
    let Some(digest) = p["digest"].as_str().filter(|s| !s.is_empty()) else {
        eprintln!("asagiri: refused to install plugin without verified digest");
        return 1;
    };
    let mut install_body = source;
    install_body["sha256"] = json!(digest);
    match client::request("POST", "/asagiri/plugins/install", Some(&install_body)) {
        Ok(r) if r.ok() => {
            let v = r.json();
            println!("Installed {}.", v["plugin"]["id"].as_str().unwrap_or(""));
            0
        }
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            1
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}

fn cmd_simple_id(args: &[String], method: &str, suffix: &str) -> i32 {
    let Some(id) = args.first().map(String::as_str) else {
        eprintln!("asagiri: missing plugin name");
        return 2;
    };
    if !manifest::valid_id(id) {
        eprintln!("asagiri: invalid plugin name `{id}`");
        return 2;
    }
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let path = format!("/asagiri/plugins/{id}{suffix}");
    match client::request(method, &path, None) {
        Ok(r) if r.ok() => 0,
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            1
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}

fn cmd_show(id: Option<&str>) -> i32 {
    let Some(id) = id else {
        eprintln!("usage: asagiri plugin show NAME");
        return 2;
    };
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let resp = match client::request("GET", "/asagiri/plugins", None) {
        Ok(r) if r.ok() => r.json(),
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            return 1;
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            return 1;
        }
    };
    let Some(p) = resp["plugins"].as_array().and_then(|a| a.iter().find(|p| p["id"] == id)) else {
        eprintln!("asagiri: plugin `{id}` is not installed");
        return 1;
    };
    println!("{} ({}) — {}", p["name"].as_str().unwrap_or(id), p["version"].as_str().unwrap_or(""), p["runs"].as_str().unwrap_or(""));
    if let Some(d) = p["description"].as_str().filter(|s| !s.is_empty()) {
        println!("{d}");
    }
    println!("\nPermissions:");
    for line in p["perms"].as_array().into_iter().flatten() {
        if let Some(s) = line.as_str() {
            println!("  • {s}");
        }
    }
    0
}

fn sanitize_terminal(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            (!c.is_control() || matches!(c, '\n' | '\t'))
                && !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}')
        })
        .collect()
}

fn cmd_set(args: &[String]) -> i32 {
    if args.len() < 3 {
        eprintln!("usage: asagiri plugin set NAME KEY VALUE");
        return 2;
    }
    let (id, key, raw_val) = (&args[0], &args[1], &args[2]);
    if !manifest::valid_id(id) {
        eprintln!("asagiri: invalid plugin id `{id}`");
        return 2;
    }
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let val: Value = if raw_val == "true" {
        json!(true)
    } else if raw_val == "false" {
        json!(false)
    } else if let Ok(n) = raw_val.parse::<f64>() {
        json!(n)
    } else {
        json!(raw_val)
    };
    let body = json!({ key: val });
    match client::request("PUT", &format!("/asagiri/plugins/{id}/settings"), Some(&body)) {
        Ok(r) if r.ok() => 0,
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            1
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}

fn cmd_activity(id: Option<&str>) -> i32 {
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let path = match id {
        Some(name) => {
            if !manifest::valid_id(name) {
                eprintln!("asagiri: invalid plugin id `{name}`");
                return 2;
            }
            format!("/asagiri/plugins/activity?id={name}")
        }
        None => "/asagiri/plugins/activity".into(),
    };
    let resp = match client::request("GET", &path, None) {
        Ok(r) if r.ok() => r.json(),
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            return 1;
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            return 1;
        }
    };
    let lines = resp["lines"].as_array().cloned().unwrap_or_default();
    if lines.is_empty() {
        println!("No plugin activity yet.");
        return 0;
    }
    for l in lines {
        let ok = if l["ok"].as_bool().unwrap_or(false) { "ok" } else { "err" };
        println!(
            "{:<16} {:<12} {:<4} {:>4}ms  {}",
            sanitize_terminal(l["id"].as_str().unwrap_or("")),
            sanitize_terminal(l["kind"].as_str().unwrap_or("")),
            ok,
            l["ms"].as_u64().unwrap_or(0),
            sanitize_terminal(l["text"].as_str().unwrap_or(""))
        );
    }
    0
}

fn cmd_plugin_command(name: &str, args: &[String]) -> i32 {
    if !manifest::valid_id(name) {
        eprintln!("asagiri: invalid plugin id `{name}`");
        return 2;
    }
    let Some(cmd) = args.first().map(String::as_str) else {
        eprintln!("usage: asagiri plugin {name} COMMAND [ARGS...]");
        return 2;
    };
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let body = json!({
        "kind": "command",
        "name": cmd,
        "args": &args[1..],
    });
    match client::request("POST", &format!("/asagiri/plugins/{name}/job"), Some(&body)) {
        Ok(r) if r.ok() => {
            let v = r.json();
            if let Some(err) = v["error"].as_str() {
                eprintln!("{}", sanitize_terminal(err));
                return 1;
            }
            if let Some(out) = v["result"]["out"].as_str() {
                let clean = sanitize_terminal(out);
                print!("{clean}");
                if !clean.ends_with('\n') && !clean.is_empty() {
                    println!();
                }
            }
            v["result"]["code"].as_i64().unwrap_or(0) as i32
        }
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            1
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}

fn cmd_new(args: &[String]) -> i32 {
    let container = args.iter().any(|a| a == "--container");
    let Some(name) = args.iter().find(|a| !a.starts_with('-')).map(String::as_str) else {
        eprintln!("usage: asagiri plugin new NAME [--container]");
        return 2;
    };
    if !manifest::valid_id(name) {
        eprintln!("asagiri: plugin name must be 2–32 lowercase letters, digits, or '-' (not a asagiri plugin verb)");
        return 2;
    }
    let dir = Path::new(name);
    if dir.exists() {
        eprintln!("asagiri: folder `{name}` already exists");
        return 1;
    }
    if let Err(e) = scaffold(dir, name, container) {
        eprintln!("asagiri: failed to create starter plugin: {e}");
        return 1;
    }
    println!("Created `{name}`.");
    if container {
        println!("Next:\n  asagiri plugin check {name}\n  asagiri plugin install {name}");
    } else {
        println!("Next:\n  cd {name} && cargo build --target wasm32-unknown-unknown --release && cp target/wasm32-unknown-unknown/release/*.wasm plugin.wasm\n  asagiri plugin check .\n  asagiri plugin install .");
    }
    0
}

fn scaffold(dir: &Path, name: &str, container: bool) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let letters: String = name.chars().filter(|c| c.is_ascii_alphanumeric()).take(2).collect::<String>().to_ascii_uppercase();
    let run_block = if container {
        "image = \"Dockerfile\"\nmemory = \"128MB\"\nwhile = \"job\""
    } else {
        "wasm = \"plugin.wasm\"\nmemory = \"64MB\""
    };
    let manifest_toml = format!(
        r##"name = "{name}"
version = "0.1.0"
publisher = "local"
description = "Starter Asagiri plugin."
api = "1"
mark = {{ letters = "{letters}", colour = "#2563EB" }}

[run]
{run_block}

[window]
status = true
notices = true
page = {{ label = "{name}", icon = "plug" }}

[needs]
containers = "read"
"##
    );
    fs::write(dir.join(manifest::FILE), manifest_toml)?;

    if container {
        fs::write(
            dir.join("Dockerfile"),
            "FROM python:3.12-alpine\nCOPY plugin.py /plugin.py\nENTRYPOINT [\"python3\", \"-u\", \"/plugin.py\"]\n",
        )?;
        fs::write(
            dir.join("plugin.py"),
            r#"import json, sys

def send(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

for line in sys.stdin:
    msg = json.loads(line)
    if "job" not in msg:
        continue
    jid, kind = msg["job"], msg["kind"]
    if kind == "hello":
        send({"job": jid, "result": {}})
    elif kind == "page":
        send({"job": jid, "result": {
            "blocks": [
                {"h": "Hello from Asagiri plugin"},
                {"text": "Edit plugin.py and reinstall to update this page."}
            ]
        }})
    else:
        send({"job": jid, "result": {}})
"#,
        )?;
    } else {
        fs::create_dir_all(dir.join("src"))?;
        fs::write(
            dir.join("Cargo.toml"),
            format!(
                r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[lib]
crate-type = ["cdylib"]
"#
            ),
        )?;
        fs::write(
            dir.join("src/lib.rs"),
            r##"//! Starter Asagiri WebAssembly plugin (compile with `--target wasm32-unknown-unknown --release`).

#[link(wasm_import_module = "asagiri")]
extern "C" {
    fn asagiri_call(ptr: i32, len: i32) -> i64;
}

#[no_mangle]
pub extern "C" fn asagiri_alloc(len: i32) -> i32 {
    let mut buf = Vec::<u8>::with_capacity(len.max(0) as usize);
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr as i32
}

fn call_host(json: &str) -> String {
    let packed = unsafe { asagiri_call(json.as_ptr() as i32, json.len() as i32) } as u64;
    let ptr = (packed >> 32) as usize as *const u8;
    let len = (packed & 0xFFFF_FFFF) as usize;
    if ptr.is_null() || len == 0 {
        return String::new();
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    String::from_utf8_lossy(slice).into_owned()
}

fn return_json(s: &str) -> i64 {
    let bytes = s.as_bytes();
    let ptr = asagiri_alloc(bytes.len() as i32) as *mut u8;
    unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), ptr, bytes.len()) };
    (((ptr as u32 as u64) << 32) | (bytes.len() as u32 as u64)) as i64
}

#[no_mangle]
pub extern "C" fn asagiri_handle(ptr: i32, len: i32) -> i64 {
    let input = unsafe { std::slice::from_raw_parts(ptr as *const u8, len.max(0) as usize) };
    let text = core::str::from_utf8(input).unwrap_or("");
    if text.contains("\"kind\":\"page\"") {
        let _ = call_host(r#"{"op":"status.set","args":{"text":"Plugin active","tone":"good"}}"#);
        return return_json(
            r#"{"result":{"count":1,"blocks":[{"h":"Hello from WebAssembly"},{"text":"This page was rendered by a sandboxed Wasmtime plugin."}]}}"#,
        );
    }
    return_json(r#"{"result":{}}"#)
}
"##,
        )?;
    }
    Ok(())
}

fn cmd_keygen(args: &[String]) -> i32 {
    let mut out = bundle::default_key_path();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--out" || args[i] == "-o" {
            let Some(p) = args.get(i + 1) else {
                eprintln!("usage: asagiri plugin keygen [--out PATH]");
                return 2;
            };
            out = PathBuf::from(p);
            i += 2;
        } else {
            eprintln!("usage: asagiri plugin keygen [--out PATH]");
            return 2;
        }
    }
    match bundle::keygen(&out) {
        Ok(pubkey) => {
            println!("Private key written to {} (mode 0600)", out.display());
            println!("Public key: {pubkey}");
            println!("Keep the private key secret. Submit the public key to register your publisher ID.");
            0
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}

fn cmd_sign(args: &[String]) -> i32 {
    let mut dir = PathBuf::from(".");
    let mut key = bundle::default_key_path();
    let mut i = 0;
    let mut saw_dir = false;
    while i < args.len() {
        if args[i] == "--key" || args[i] == "-k" {
            let Some(p) = args.get(i + 1) else {
                eprintln!("usage: asagiri plugin sign [DIR] [--key PATH]");
                return 2;
            };
            key = PathBuf::from(p);
            i += 2;
        } else if !saw_dir && !args[i].starts_with('-') {
            dir = PathBuf::from(&args[i]);
            saw_dir = true;
            i += 1;
        } else {
            eprintln!("usage: asagiri plugin sign [DIR] [--key PATH]");
            return 2;
        }
    }
    match bundle::sign_dir(&dir, &key) {
        Ok(res) => {
            println!("Signed {} {} -> {}", res.id, res.version, res.sig_path.display());
            println!("  digest: {}", res.digest);
            println!("  pubkey: {}", res.pubkey);
            0
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}

fn cmd_sign_index(args: &[String]) -> i32 {
    let mut index_path: Option<PathBuf> = None;
    let mut key = bundle::default_key_path();
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--key" || args[i] == "-k" {
            let Some(p) = args.get(i + 1) else {
                eprintln!("usage: asagiri plugin sign-index FILE [--key PATH]");
                return 2;
            };
            key = PathBuf::from(p);
            i += 2;
        } else if index_path.is_none() && !args[i].starts_with('-') {
            index_path = Some(PathBuf::from(&args[i]));
            i += 1;
        } else {
            eprintln!("usage: asagiri plugin sign-index FILE [--key PATH]");
            return 2;
        }
    }
    let Some(idx) = index_path else {
        eprintln!("usage: asagiri plugin sign-index FILE [--key PATH]");
        return 2;
    };
    match bundle::sign_index(&idx, &key) {
        Ok((sig_path, pubkey)) => {
            println!("Signed {} -> {}", idx.display(), sig_path.display());
            println!("  pubkey: {pubkey}");
            0
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}

fn cmd_search(args: &[String]) -> i32 {
    let query = args.join(" ").trim().to_ascii_lowercase();
    // The engine reads its configured directory (none by default; then it answers
    // 404 without a request), so search and `install NAME` use the same one.
    if let Err(e) = client::check_alive() {
        eprintln!("asagiri: {e}");
        return 1;
    }
    let (dir, verified_by) = match client::request("GET", "/asagiri/plugins/directory", None) {
        Ok(r) if r.ok() => {
            let v = r.json();
            (v["directory"].clone(), v["verified_by"].as_str().unwrap_or("").to_owned())
        }
        Ok(r) => {
            eprintln!("asagiri: {}", r.error());
            return 1;
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            return 1;
        }
    };
    let list = dir["plugins"].as_array().cloned().unwrap_or_default();
    let mut matches = Vec::new();
    for p in list {
        if !query.is_empty() {
            let hay = format!(
                "{} {} {} {} {}",
                p["id"].as_str().unwrap_or(""),
                p["title"].as_str().unwrap_or(""),
                p["category"].as_str().unwrap_or(""),
                p["description"].as_str().unwrap_or(""),
                p["publisher"].as_str().unwrap_or(""),
            )
            .to_ascii_lowercase();
            if !hay.contains(&query) {
                continue;
            }
        }
        matches.push(p);
    }
    if matches.is_empty() {
        println!("No plugins found in the plugin directory.");
        return 0;
    }
    println!("Plugin directory (verified by {verified_by})");
    println!("{:<20} {:<16} {:<8} {:<10} {}", "ID", "CATEGORY", "RUNTIME", "NETWORK", "DESCRIPTION");
    for p in matches {
        let id = sanitize_terminal(p["id"].as_str().unwrap_or(""));
        let cat = sanitize_terminal(p["category"].as_str().unwrap_or(""));
        let rt = sanitize_terminal(p["runtime"].as_str().unwrap_or("wasm"));
        let net = if p["sites"].as_array().is_none_or(Vec::is_empty) { "offline" } else { "https" };
        let desc = sanitize_terminal(p["description"].as_str().unwrap_or(""));
        println!("{id:<20} {cat:<16} {rt:<8} {net:<10} {desc}");
    }
    0
}

fn cmd_pack(args: &[String]) -> i32 {
    let mut dir = PathBuf::from(".");
    let mut out: Option<PathBuf> = None;
    let mut key: Option<PathBuf> = None;
    let mut i = 0;
    let mut saw_dir = false;
    while i < args.len() {
        if args[i] == "--out" || args[i] == "-o" {
            let Some(p) = args.get(i + 1) else {
                eprintln!("usage: asagiri plugin pack [DIR] [--out FILE.kpkg] [--key PATH]");
                return 2;
            };
            out = Some(PathBuf::from(p));
            i += 2;
        } else if args[i] == "--key" || args[i] == "-k" {
            let Some(p) = args.get(i + 1) else {
                eprintln!("usage: asagiri plugin pack [DIR] [--out FILE.kpkg] [--key PATH]");
                return 2;
            };
            key = Some(PathBuf::from(p));
            i += 2;
        } else if !saw_dir && !args[i].starts_with('-') {
            dir = PathBuf::from(&args[i]);
            saw_dir = true;
            i += 1;
        } else {
            eprintln!("usage: asagiri plugin pack [DIR] [--out FILE.kpkg] [--key PATH]");
            return 2;
        }
    }
    match bundle::pack_dir(&dir, out.as_deref(), key.as_deref()) {
        Ok(res) => {
            println!("Packed {} {} -> {} ({} bytes)", res.id, res.version, res.out_path.display(), res.bytes);
            println!("  digest: {}", res.digest);
            if let Some(pk) = res.pubkey {
                println!("  pubkey: {pk}");
            } else {
                println!("  pubkey: unsigned (pass --key PATH to sign)");
            }
            0
        }
        Err(e) => {
            eprintln!("asagiri: {e}");
            1
        }
    }
}
