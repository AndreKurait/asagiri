# asagiri-plugin-sdk

Zero-dependency TypeScript and JavaScript SDK for building Asagiri plugins.

Documentation: https://github.com/AndreKurait/asagiri/blob/main/api/plugins.md

Not published: this SDK is not on any package registry. Use it from a checkout of
https://github.com/AndreKurait/asagiri (the path below), not from a registry; a package of the same name
there is not Asagiri's.

## Install

```sh
git clone https://github.com/AndreKurait/asagiri
npm install ./asagiri/sdk/ts
```

## Example

```ts
import { run, verdict } from "asagiri-plugin-sdk";

await run(async (job) => {
  if (job.kind === "check" && (!job.ref?.includes(":") || job.ref.endsWith(":latest"))) {
    return verdict.block("Pin an explicit tag or @sha256: digest.");
  }
  return verdict.allow();
});
```
