# asagiri-plugin-sdk

Rust SDK for building Asagiri WebAssembly (`wasm32-unknown-unknown`) plugins.

Documentation: https://github.com/AndreKurait/asagiri/blob/main/api/plugins.md

Not published: this SDK is not on any package registry. Use it from a checkout of
https://github.com/AndreKurait/asagiri (the path below), not from a registry; a package of the same name
there is not Asagiri's.

## Quick start

```toml
[lib]
crate-type = ["cdylib"]

[dependencies]
asagiri-plugin-sdk = { path = "../asagiri/sdk/rust/asagiri-plugin-sdk" }
serde_json = "1"
```

```rust
use asagiri_plugin_sdk::{Job, export_plugin, host};
use serde_json::{Value, json};

fn handle(job: Job) -> Result<Value, String> {
    if job.kind == "check" {
        let image = job.target_ref.as_str();
        if image.ends_with(":latest") || !image.contains(':') {
            let _ = host::log(&format!("blocked unpinned image: {image}"));
            return Ok(json!({ "answer": "block", "reason": "Pin an explicit image tag or digest." }));
        }
        return Ok(json!({ "answer": "allow" }));
    }
    Ok(json!({}))
}

export_plugin!(handle);
```

Compile with:

```sh
rustup target add wasm32-unknown-unknown
cargo build --target wasm32-unknown-unknown --release
```

## License

Apache-2.0
