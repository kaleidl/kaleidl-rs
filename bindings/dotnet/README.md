# kaleidl .NET binding (P/Invoke)

Single-file P/Invoke binding for the kaleidl C ABI (kaleidl/kaleidl-rs#138):
[`Kaleidl.cs`](Kaleidl.cs), a static class `Kaleidl.Kaleidl` with no package
dependencies (works on any .NET with `NativeLibrary`, e.g. .NET 6/8+).

## Build the native library

From the repository root:

```sh
cargo build --manifest-path c-abi/Cargo.toml --release
```

This produces the platform library:

| Platform | Library |
| --- | --- |
| Windows | `c-abi/target/release/kaleidl_c.dll` (and `kaleidl_c.lib`) |
| Linux | `c-abi/target/release/libkaleidl_c.so` |
| macOS | `c-abi/target/release/libkaleidl_c.dylib` |

Copy [`Kaleidl.cs`](Kaleidl.cs) into your project and place the native library
where the runtime finds `kaleidl_c` (the application directory or a system
library path), or install a resolver:

```csharp
using System.Runtime.InteropServices;

NativeLibrary.SetDllImportResolver(typeof(Kaleidl.Kaleidl).Assembly,
    (name, assembly, searchPath) =>
    {
        if (name != "kaleidl_c")
        {
            return IntPtr.Zero;
        }
        string path = Path.Combine(AppContext.BaseDirectory, "libkaleidl_c.so");
        return NativeLibrary.Load(path);
    });
```

## API

| Method | Op | Request |
| --- | --- | --- |
| `Kaleidl.Version()` | — | returns the ABI version string |
| `Kaleidl.Call(op, requestJson)` | any | the generic dispatcher; returns the response envelope JSON (`null` for a `null` argument) |
| `Kaleidl.Label(profile, document, labelsJson = null)` | `label` | LML profile source, document JSON, optional host label catalog JSON |
| `Kaleidl.Manifest(profile, document, labelsJson = null)` | `manifest` | LML profile source, document JSON, optional label catalog JSON |
| `Kaleidl.Verify(profile, document, expectedJson, labelsJson = null)` | `verify` | LML profile source, document JSON, expected labels JSON object/string, optional label catalog JSON |
| `Kaleidl.Lint(profile)` | `lint` | LML profile source |
| `Kaleidl.LintDocument(document)` | `lint_document` | document JSON (no profile) |
| `Kaleidl.LabelReport(profile, document, labelsJson = null)` | `label_report` | LML profile source, document JSON, optional label catalog JSON |
| `Kaleidl.Validate(profile)` | `validate` | LML profile source |
| `Kaleidl.Compile(profile)` | `compile` | LML profile source |
| `Kaleidl.ToLml(profile)` | `to_lml` | LML profile source |
| `Kaleidl.Sequences()` | `sequences` | the built-in sequence names |

Every method returns the JSON response envelope as a string; parse it with
`System.Text.Json`. The convenience methods assume an LML profile (`format`
defaults to `"lml"`); for YAML or compiled profiles, build the request yourself
and call `Kaleidl.Call("label", requestJson)` with `"format": "yaml"` /
`"format": "compiled"`.

The envelope and every op's exact request and response shape are documented in
[`../../c-abi/README.md`](../../c-abi/README.md):

```json
{"ok":true,"result":{"labels":{"c1":{"assignment":"Clause 1","reference":"Clause 1","hierarchical":"1","sequence_value":"1","position":1,"labeller_id":"clause_labeller","anchor":null}},"anchors":{}}}
```

```json
{"ok":false,"error":{"code":"KALEIDL_PARSE_ERROR","message":"..."}}
```

## Example

```csharp
using System;
using Kaleidl;

string? response = Kaleidl.Kaleidl.Label(profileLml, documentJson);
Console.WriteLine(response);
```
