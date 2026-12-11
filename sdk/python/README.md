# asagiri-plugin-sdk

Zero-dependency Python SDK for building Asagiri plugins.

Documentation: https://developer.runkiri.com/plugins/wasm-sdk/

## Install

```sh
pip install asagiri-plugin-sdk
```

## Example

```python
import asagiri_plugin_sdk as asagiri


def handle(job, host):
    if job["kind"] == "check":
        ref = job.get("ref", "")
        if ":" not in ref.rsplit("/", 1)[-1] or ref.endswith(":latest"):
            return asagiri.block("Pin an explicit tag or @sha256: digest.")
        return asagiri.allow()
    return {}


if __name__ == "__main__":
    asagiri.run(handle)
```
