# Asagiri Plugin SDK for Go

Zero-dependency Go SDK for building Asagiri plugins.

Documentation: https://github.com/AndreKurait/asagiri/blob/main/api/plugins.md

Not published: this SDK is not on any package registry. Use it from a checkout of
https://github.com/AndreKurait/asagiri (the path below), not from a registry; a package of the same name
there is not Asagiri's.

## Install

```sh
git clone https://github.com/AndreKurait/asagiri
go mod edit -require=github.com/AndreKurait/asagiri/sdk/go@v0.0.0 \
  -replace=github.com/AndreKurait/asagiri/sdk/go=./asagiri/sdk/go
```

## Example

```go
package main

import (
	"strings"
	asagiri "github.com/AndreKurait/asagiri/sdk/go"
)

func main() {
	_ = asagiri.Run(func(job asagiri.Job, host *asagiri.Host) (any, error) {
		if job.Kind == "check" && (strings.HasSuffix(job.TargetRef, ":latest") || !strings.Contains(job.TargetRef, ":")) {
			return asagiri.Block("Pin an explicit tag or @sha256: digest."), nil
		}
		return asagiri.Allow(), nil
	})
}
```
