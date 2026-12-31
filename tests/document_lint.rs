//! Document lint (kaleidl/kaleidl-rs#136): `lint_document` checks a
//! content tree without a profile — missing and duplicate element ids,
//! self and dangling targets — in depth-first pre-order with a fixed
//! per-element finding order, and maps onto the Precono profile.

use kaleidl::{
    diagnostics_sarif, document_lint_diagnostics, lint_document, DocumentFinding, Element,
};
use precono::{Registry, Severity};
use serde_json::Value;

fn element(etype: &str, id: &str) -> Element {
    Element {
        etype: etype.into(),
        id: id.into(),
        context: None,
        definition: None,
        number: None,
        target: None,
        children: Vec::new(),
    }
}

fn targeted(etype: &str, id: &str, target: &str) -> Element {
    let mut element = element(etype, id);
    element.target = Some(target.to_string());
    element
}

fn summary(findings: &[DocumentFinding]) -> Vec<(String, String, Option<String>, String)> {
    findings
        .iter()
        .map(|finding| {
            (
                finding.code.clone(),
                finding.severity.clone(),
                finding.element.clone(),
                finding.message.clone(),
            )
        })
        .collect()
}

fn row(
    code: &str,
    severity: &str,
    element: Option<&str>,
    message: &str,
) -> (String, String, Option<String>, String) {
    (
        code.to_string(),
        severity.to_string(),
        element.map(str::to_string),
        message.to_string(),
    )
}

fn assert_valid_diagnostic(diagnostic: &precono::Diagnostic) {
    let value = diagnostic.to_value();
    let errors = precono::validate("diagnostic", &value);
    assert!(errors.is_empty(), "diagnostic schema: {errors:?}\n{value}");
    let registry = Registry::new([kaleidl::precono_profile().clone()]);
    let errors = registry.validate("diagnostic", &value);
    assert!(
        errors.is_empty(),
        "diagnostic registry: {errors:?}\n{value}"
    );
}

#[test]
fn a_clean_tree_has_no_findings() {
    let mut root = element("document", "doc");
    let mut clause = element("clause", "c1");
    clause.add_child(targeted("note", "n1", "c1"));
    root.add_child(clause);
    root.add_child(targeted("clause", "c2", "n1"));
    assert!(lint_document(&root).is_empty());
}

#[test]
fn missing_element_id_reports_the_element_type_and_no_element() {
    let mut root = element("document", "doc");
    let mut anon = element("clause", "");
    let mut note = element("note", "");
    note.children.push(element("list_item", ""));
    anon.add_child(note);
    root.add_child(anon);
    let findings = lint_document(&root);
    assert_eq!(
        summary(&findings),
        [
            row(
                "missing_element_id",
                "warning",
                None,
                "Element of type 'clause' has no id."
            ),
            row(
                "missing_element_id",
                "warning",
                None,
                "Element of type 'note' has no id."
            ),
            row(
                "missing_element_id",
                "warning",
                None,
                "Element of type 'list_item' has no id."
            ),
        ]
    );
}

#[test]
fn duplicate_element_id_reports_every_occurrence_after_the_first() {
    let mut root = element("document", "doc");
    root.add_child(element("clause", "x"));
    root.add_child(element("note", "x"));
    let mut nested = element("clause", "doc");
    nested.add_child(element("clause", "x"));
    root.add_child(nested);
    let findings = lint_document(&root);
    assert_eq!(
        summary(&findings),
        [
            row(
                "duplicate_element_id",
                "error",
                Some("x"),
                "Element id 'x' is used by more than one element."
            ),
            row(
                "duplicate_element_id",
                "error",
                Some("doc"),
                "Element id 'doc' is used by more than one element."
            ),
            row(
                "duplicate_element_id",
                "error",
                Some("x"),
                "Element id 'x' is used by more than one element."
            ),
        ]
    );
}

#[test]
fn self_target_reports_the_self_targeting_element() {
    let mut root = element("document", "doc");
    root.add_child(targeted("clause", "loop", "loop"));
    let findings = lint_document(&root);
    assert_eq!(
        summary(&findings),
        [row(
            "self_target",
            "error",
            Some("loop"),
            "Element 'loop' targets itself."
        )]
    );
}

#[test]
fn dangling_target_reports_the_unknown_id_with_or_without_an_element_id() {
    let mut root = element("document", "doc");
    root.add_child(targeted("clause", "c1", "ghost"));
    root.add_child(targeted("note", "", "phantom"));
    // A target that exists later in the tree resolves.
    root.add_child(targeted("clause", "c2", "c3"));
    root.add_child(element("clause", "c3"));
    let findings = lint_document(&root);
    assert_eq!(
        summary(&findings),
        [
            row(
                "dangling_target",
                "error",
                Some("c1"),
                "Element 'c1' targets unknown element id 'ghost'."
            ),
            row(
                "missing_element_id",
                "warning",
                None,
                "Element of type 'note' has no id."
            ),
            row(
                "dangling_target",
                "error",
                None,
                "Element without id targets unknown element id 'phantom'."
            ),
        ]
    );
}

#[test]
fn per_element_findings_follow_the_fixed_order_and_preorder() {
    // Rules per element: missing_element_id, duplicate_element_id,
    // self_target, dangling_target, in depth-first pre-order.
    let mut root = element("document", "root");
    // A duplicate id with a dangling target: duplicate then dangling.
    let mut duplicate_dangling = element("clause", "dup");
    duplicate_dangling.target = Some("ghost".to_string());
    root.add_child(duplicate_dangling);
    // An element naming an earlier id: duplicate, then self_target (its
    // target is its own id), then — no dangling since the id exists.
    let mut duplicate_self = element("clause", "dup");
    duplicate_self.target = Some("dup".to_string());
    // A child with a missing id and a dangling target.
    let mut anon = element("note", "");
    anon.target = Some("nobody".to_string());
    duplicate_self.add_child(anon);
    root.add_child(duplicate_self);
    // The first occurrence of "dup" lives under a separate branch: it
    // reports nothing, and its descendant is visited in pre-order.
    let mut branch = element("clause", "branch");
    let mut first_dup = element("clause", "dup");
    first_dup.add_child(element("note", ""));
    branch.add_child(first_dup);
    root.children.insert(0, branch);

    let findings = lint_document(&root);
    assert_eq!(
        summary(&findings),
        [
            // branch subtree first (depth-first pre-order).
            row(
                "missing_element_id",
                "warning",
                None,
                "Element of type 'note' has no id."
            ),
            row(
                "duplicate_element_id",
                "error",
                Some("dup"),
                "Element id 'dup' is used by more than one element."
            ),
            row(
                "dangling_target",
                "error",
                Some("dup"),
                "Element 'dup' targets unknown element id 'ghost'."
            ),
            row(
                "duplicate_element_id",
                "error",
                Some("dup"),
                "Element id 'dup' is used by more than one element."
            ),
            row(
                "self_target",
                "error",
                Some("dup"),
                "Element 'dup' targets itself."
            ),
            row(
                "missing_element_id",
                "warning",
                None,
                "Element of type 'note' has no id."
            ),
            row(
                "dangling_target",
                "error",
                None,
                "Element without id targets unknown element id 'nobody'."
            ),
        ]
    );
}

#[test]
fn the_json_accessor_emits_code_severity_element_and_message() {
    let finding = DocumentFinding {
        code: "missing_element_id".to_string(),
        severity: "warning".to_string(),
        element: None,
        message: "Element of type 'note' has no id.".to_string(),
    };
    let json = finding.to_json();
    assert_eq!(json["code"], "missing_element_id");
    assert_eq!(json["severity"], "warning");
    assert_eq!(json["element"], Value::Null);
    assert_eq!(json["message"], "Element of type 'note' has no id.");
    assert_eq!(
        serde_json::to_string(&finding).expect("serializes"),
        r#"{"code":"missing_element_id","severity":"warning","element":null,"message":"Element of type 'note' has no id."}"#
    );
    let named = DocumentFinding {
        code: "self_target".to_string(),
        severity: "error".to_string(),
        element: Some("loop".to_string()),
        message: "Element 'loop' targets itself.".to_string(),
    };
    assert_eq!(
        named.to_json(),
        serde_json::json!({
            "code": "self_target",
            "severity": "error",
            "element": "loop",
            "message": "Element 'loop' targets itself.",
        })
    );
}

#[test]
fn document_lint_diagnostics_map_codes_severities_and_the_element_metadata() {
    let mut root = element("document", "doc");
    root.add_child(targeted("clause", "loop", "loop"));
    root.add_child(targeted("clause", "c1", "ghost"));
    root.add_child(element("note", ""));
    root.add_child(element("clause", "dup"));
    root.add_child(element("clause", "dup"));
    let findings = lint_document(&root);
    let diagnostics = document_lint_diagnostics(&findings);
    assert_eq!(diagnostics.len(), findings.len());
    for (finding, diagnostic) in findings.iter().zip(&diagnostics) {
        assert_eq!(diagnostic.source, "kaleidl");
        assert_eq!(diagnostic.message, finding.message);
        assert_eq!(diagnostic.severity.as_str(), finding.severity);
        assert_eq!(
            diagnostic
                .metadata
                .as_ref()
                .and_then(|metadata| metadata.get("kaleidl.element"))
                .and_then(Value::as_str),
            finding.element.as_deref()
        );
        assert_valid_diagnostic(diagnostic);
    }
    let codes: Vec<&str> = diagnostics.iter().map(|d| d.code.as_str()).collect();
    assert_eq!(
        codes,
        [
            "KALEIDL_SELF_TARGET",
            "KALEIDL_DANGLING_TARGET",
            "KALEIDL_MISSING_ELEMENT_ID",
            "KALEIDL_DUPLICATE_ELEMENT_ID",
        ]
    );
    assert_eq!(diagnostics[0].severity, Severity::Error);
    assert_eq!(diagnostics[2].severity, Severity::Warning);
    assert!(
        diagnostics[2].metadata.is_none(),
        "the idless note has no element metadata"
    );
    assert_eq!(
        diagnostics[0]
            .metadata
            .as_ref()
            .and_then(|metadata| metadata.get("kaleidl.element"))
            .and_then(Value::as_str),
        Some("loop")
    );
}

#[test]
fn document_lint_sarif_projects_through_the_existing_sarif_helper() {
    let mut root = element("document", "doc");
    root.add_child(targeted("clause", "loop", "loop"));
    root.add_child(element("note", ""));
    let findings = lint_document(&root);
    let diagnostics = document_lint_diagnostics(&findings);
    let sarif = diagnostics_sarif(&diagnostics);
    let payload = serde_json::json!({
        "diagnostics": diagnostics.iter().map(precono::Diagnostic::to_value).collect::<Vec<_>>(),
    });
    assert_eq!(sarif, precono::to_sarif(&payload));
    assert_eq!(sarif["version"], "2.1.0");
    let rule_ids: Vec<&str> = sarif["runs"][0]["tool"]["driver"]["rules"]
        .as_array()
        .expect("rules")
        .iter()
        .filter_map(|rule| rule["id"].as_str())
        .collect();
    assert!(rule_ids.contains(&"KALEIDL_SELF_TARGET"), "{rule_ids:?}");
    assert!(
        rule_ids.contains(&"KALEIDL_MISSING_ELEMENT_ID"),
        "{rule_ids:?}"
    );
    let results = sarif["runs"][0]["results"].as_array().expect("results");
    assert_eq!(results.len(), 2);
    assert_eq!(results[0]["ruleId"], "KALEIDL_SELF_TARGET");
    assert_eq!(results[1]["ruleId"], "KALEIDL_MISSING_ELEMENT_ID");
}
