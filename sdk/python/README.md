# asagiri-plugin-sdk

Zero-dependency Python SDK for building Asagiri plugins.

Documentation: https://github.com/AndreKurait/asagiri/blob/main/api/plugins.md

Not published: this SDK is not on any package registry. Use it from a checkout of
https://github.com/AndreKurait/asagiri (the path below), not from a registry; a package of the same name
there is not Asagiri's.

## Install

```sh
git clone https://github.com/AndreKurait/asagiri
pip install ./asagiri/sdk/python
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
