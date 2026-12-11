# Asagiri Plugin SDK for Go

Zero-dependency Go SDK for building Asagiri plugins.

Documentation: https://developer.runkiri.com/plugins/wasm-sdk/

## Install

```sh
go get github.com/libracoder/kiri/sdk/go@latest
```

## Example

```go
package main

import (
	"strings"
	asagiri "github.com/libracoder/kiri/sdk/go"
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
