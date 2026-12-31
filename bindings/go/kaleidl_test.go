package kaleidl

import (
	"strings"
	"testing"
)

const smokeProfile = `LabelStyle "GoSmokeStyle" {
  name = "Go Smoke"
  labellers = ["id:clause_labeller"]
  contexts = [DocumentContext]
  templates = [ClauseTemplate]
  sequences = [DecimalNumericSequence]
}
LabelContext "DocumentContext" {
  name = "document"
}
LabelTemplate "ClauseTemplate" {
  pattern = "Clause %n"
}
Labeller "ClauseLabeller" {
  id = "clause_labeller"
  context = ref:(DocumentContext)
  type = "clause"
  sequence = ref:(DecimalNumericSequence)
  template = ref:(ClauseTemplate)
}
`

const smokeDocument = `{"root":{"type":"document","id":"doc","context":"DocumentContext","children":[{"type":"clause","id":"c1"}]}}`

func TestVersion(t *testing.T) {
	if Version() == "" {
		t.Fatal("Version() returned an empty string")
	}
}

func TestLabelAndManifest(t *testing.T) {
	response := Label(smokeProfile, smokeDocument, "")
	for _, want := range []string{
		`"ok":true`,
		`"c1"`,
		`"assignment":"Clause 1"`,
		`"reference":"Clause 1"`,
		`"anchors":{}`,
	} {
		if !strings.Contains(response, want) {
			t.Errorf("label response missing %s: %s", want, response)
		}
	}

	manifest := Manifest(smokeProfile, smokeDocument, "")
	if !strings.Contains(manifest, `"ok":true`) ||
		!strings.Contains(manifest, `"labeller_id":"clause_labeller"`) {
		t.Errorf("manifest response: %s", manifest)
	}
}

func TestVerifyAndErrorEnvelope(t *testing.T) {
	expected := `{"c1":{"assignment":"Clause 1","reference":"Clause 1"}}`
	conformant := Verify(smokeProfile, smokeDocument, expected, "")
	if !strings.Contains(conformant, `"conformant":true`) {
		t.Errorf("verify response: %s", conformant)
	}

	sequences := Sequences()
	if !strings.Contains(sequences, `"ok":true`) ||
		!strings.Contains(sequences, "DecimalNumericSequence") {
		t.Errorf("sequences response: %s", sequences)
	}

	errorResponse := Call("no_such_op", "{}")
	if !strings.Contains(errorResponse, `"ok":false`) ||
		!strings.Contains(errorResponse, "KALEIDL_ERROR") {
		t.Errorf("unknown op response: %s", errorResponse)
	}
}

func TestDocumentReportOps(t *testing.T) {
	lint := LintDocument(smokeDocument)
	if !strings.Contains(lint, `"ok":true`) || !strings.Contains(lint, `"findings":[]`) {
		t.Errorf("lint_document response: %s", lint)
	}

	report := LabelReport(smokeProfile, smokeDocument, "")
	for _, want := range []string{
		`"ok":true`,
		`"assignment":"Clause 1"`,
		`"anchors":{}`,
		`"errors":[]`,
	} {
		if !strings.Contains(report, want) {
			t.Errorf("label_report response missing %s: %s", want, report)
		}
	}
}
