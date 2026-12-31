# kaleidl Go binding (cgo)

cgo binding for the kaleidl C ABI (kaleidl/kaleidl-rs#138). The package links
the C static library `c-abi/target/debug/libkaleidl_c.a` and includes
`c-abi/include/kaleidl.h` through cgo directives.

## Build the native library and run the tests

```sh
cargo build --manifest-path c-abi/Cargo.toml
cd bindings/go
go test ./...
```

The cgo directives (`kaleidl.go`) link the debug static library:

```
#cgo CFLAGS: -I${SRCDIR}/../../c-abi/include
#cgo linux LDFLAGS: ${SRCDIR}/../../c-abi/target/debug/libkaleidl_c.a -lpthread -ldl -lm
#cgo darwin LDFLAGS: ${SRCDIR}/../../c-abi/target/debug/libkaleidl_c.a
```

For a release build, build `c-abi` with `--release` and point the `LDFLAGS`
directive at `c-abi/target/release/libkaleidl_c.a` (or link the cdylib with
`-L<dir> -lkaleidl_c` instead).

## API

| Function | Op | Request |
| --- | --- | --- |
| `Version()` | — | returns the ABI version string |
| `Call(op, requestJSON)` | any | the generic dispatcher; returns the response envelope JSON (`""` when the native library returns NULL) |
| `Label(profile, document, labelsJSON)` | `label` | LML profile source, document JSON, host label catalog JSON (`""` for none) |
| `Manifest(profile, document, labelsJSON)` | `manifest` | LML profile source, document JSON, optional label catalog JSON |
| `Verify(profile, document, expectedJSON, labelsJSON)` | `verify` | LML profile source, document JSON, expected labels JSON object, optional label catalog JSON |
| `Lint(profile)` | `lint` | LML profile source |
| `LintDocument(document)` | `lint_document` | document JSON (no profile) |
| `LabelReport(profile, document, labelsJSON)` | `label_report` | LML profile source, document JSON, optional label catalog JSON |
| `Validate(profile)` | `validate` | LML profile source |
| `Compile(profile)` | `compile` | LML profile source |
| `ToLML(profile)` | `to_lml` | LML profile source |
| `Sequences()` | `sequences` | the built-in sequence names |

Every function returns the JSON response envelope as a string. The convenience
functions assume an LML profile (`format` defaults to `"lml"`); for YAML or
compiled profiles, build the request yourself and call
`Call("label", requestJSON)` with `"format": "yaml"` / `"format": "compiled"`.
The envelope and every op's request and response shape are documented in
[`../../c-abi/README.md`](../../c-abi/README.md).

## Example

```go
package main

import (
	"fmt"

	"github.com/kaleidl/kaleidl-rs/bindings/go"
)

func main() {
	response := kaleidl.Label(profileLML, documentJSON, "")
	fmt.Println(response)
}
```
