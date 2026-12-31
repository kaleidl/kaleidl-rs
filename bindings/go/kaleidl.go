// Package kaleidl is a cgo binding for the kaleidl C ABI
// (kaleidl/kaleidl-rs#138).
//
// Build the native library first:
//
//	cargo build --manifest-path ../../c-abi/Cargo.toml
//
// The cgo directives link the static library from
// c-abi/target/debug and include c-abi/include/kaleidl.h.
//
// Call dispatches an op with a JSON request and returns the JSON response
// envelope ({"ok":true,"result":...} or
// {"ok":false,"error":{"code":"KALEIDL_*","message":"..."}}). The convenience
// functions build the request JSON for the common ops; the request and
// response shapes of every op are documented in c-abi/README.md.
package kaleidl

/*
#cgo CFLAGS: -I${SRCDIR}/../../c-abi/include
#cgo linux LDFLAGS: ${SRCDIR}/../../c-abi/target/debug/libkaleidl_c.a -lpthread -ldl -lm
#cgo darwin LDFLAGS: ${SRCDIR}/../../c-abi/target/debug/libkaleidl_c.a
#include <stdlib.h>
#include "kaleidl.h"
*/
import "C"

import (
	"encoding/json"
	"strings"
	"unsafe"
)

// Version returns the ABI version string (the crate version).
func Version() string {
	return C.GoString(C.kaleidl_version())
}

// Call dispatches op with requestJSON and returns the JSON response
// envelope. It returns "" when the native library returns NULL (a NULL
// argument).
func Call(op, requestJSON string) string {
	cOp := C.CString(op)
	defer C.free(unsafe.Pointer(cOp))
	cRequest := C.CString(requestJSON)
	defer C.free(unsafe.Pointer(cRequest))
	response := C.kaleidl_call(cOp, cRequest)
	if response == nil {
		return ""
	}
	defer C.kaleidl_free(response)
	return C.GoString(response)
}

// Label labels an LML profile's document JSON with an optional host label
// catalog JSON ("" for none).
func Label(profile, document, labelsJSON string) string {
	return Call("label", requestJSON(profile, document, labelsJSON, ""))
}

// Manifest returns the label manifest of an LML profile's document JSON
// with an optional host label catalog JSON ("" for none).
func Manifest(profile, document, labelsJSON string) string {
	return Call("manifest", requestJSON(profile, document, labelsJSON, ""))
}

// Verify checks an LML profile's document JSON against the expected labels
// JSON object, with an optional host label catalog JSON ("" for none).
func Verify(profile, document, expectedJSON, labelsJSON string) string {
	return Call("verify", requestJSON(profile, document, labelsJSON, expectedJSON))
}

// Lint returns the profile lint findings of an LML profile.
func Lint(profile string) string {
	return Call("lint", requestJSON(profile, "", "", ""))
}

// LintDocument returns the document lint findings of a content tree (no
// profile needed).
func LintDocument(document string) string {
	return Call("lint_document", documentRequest(document))
}

// LabelReport runs error-tolerant labeling of an LML profile's document
// JSON with an optional host label catalog JSON ("" for none): the labels
// that succeeded, their anchors and the per-element errors.
func LabelReport(profile, document, labelsJSON string) string {
	return Call("label_report", requestJSON(profile, document, labelsJSON, ""))
}

// Validate validates an LML profile; a load failure is an error envelope.
func Validate(profile string) string {
	return Call("validate", requestJSON(profile, "", "", ""))
}

// Compile compiles an LML profile to the cache form.
func Compile(profile string) string {
	return Call("compile", requestJSON(profile, "", "", ""))
}

// ToLML returns the canonical LML realization of an LML profile.
func ToLML(profile string) string {
	return Call("to_lml", requestJSON(profile, "", "", ""))
}

// Sequences lists the built-in sequence instance names.
func Sequences() string {
	return Call("sequences", "{}")
}

func documentRequest(document string) string {
	var builder strings.Builder
	builder.WriteString("{\"document\":")
	builder.WriteString(rawOrString(document))
	builder.WriteString("}")
	return builder.String()
}

func requestJSON(profile, document, labelsJSON, expectedJSON string) string {
	var builder strings.Builder
	builder.WriteString("{\"profile\":")
	builder.WriteString(quote(profile))
	if document != "" {
		builder.WriteString(",\"document\":")
		builder.WriteString(rawOrString(document))
	}
	if labelsJSON != "" {
		builder.WriteString(",\"labels\":")
		builder.WriteString(rawOrString(labelsJSON))
	}
	if expectedJSON != "" {
		builder.WriteString(",\"expected\":")
		builder.WriteString(rawOrString(expectedJSON))
	}
	builder.WriteString("}")
	return builder.String()
}

func quote(text string) string {
	data, _ := json.Marshal(text)
	return string(data)
}

// rawOrString embeds JSON object/array text as-is; anything else is quoted
// as a JSON string.
func rawOrString(text string) string {
	trimmed := strings.TrimSpace(text)
	if strings.HasPrefix(trimmed, "{") || strings.HasPrefix(trimmed, "[") {
		return trimmed
	}
	return quote(text)
}
