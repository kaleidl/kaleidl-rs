import org.kaleidl.Kaleidl;

/**
 * Smoke test for the Java binding (kaleidl/kaleidl-rs#138).
 *
 * <p>Run from the repository root after building the C ABI:
 *
 * <pre>
 * cargo build --manifest-path c-abi/Cargo.toml
 * javac --release 22 -d /tmp/kaleidl-java \
 *     bindings/java/src/org/kaleidl/Kaleidl.java \
 *     bindings/java/test/KaleidlTest.java
 * java -cp /tmp/kaleidl-java KaleidlTest
 * </pre>
 *
 * <p>The native library is found through {@code KALEIDL_C_LIB}, or the
 * {@code c-abi/target/{debug,release}} directories relative to the working
 * directory.
 */
public final class KaleidlTest {
    private static final String PROFILE =
            """
            LabelStyle "JavaSmokeStyle" {
              name = "Java Smoke"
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
            """;

    private static final String DOCUMENT =
            "{\"root\":{\"type\":\"document\",\"id\":\"doc\",\"context\":\"DocumentContext\","
                    + "\"children\":[{\"type\":\"clause\",\"id\":\"c1\"}]}}";

    private static int failures = 0;

    private static void check(boolean condition, String name, String detail) {
        if (condition) {
            System.out.println("ok - " + name);
        } else {
            System.out.println(
                    "not ok - " + name + (detail == null ? "" : ": " + detail));
            failures++;
        }
    }

    public static void main(String[] args) {
        String version = Kaleidl.version();
        check(version != null && !version.isEmpty(), "version is a non-empty string", version);

        String response = Kaleidl.label(PROFILE, DOCUMENT, null);
        check(response != null && response.contains("\"ok\":true"), "label succeeds", response);
        check(response != null && response.contains("\"c1\""), "label names the element", response);
        check(
                response != null && response.contains("\"assignment\":\"Clause 1\""),
                "label assignment",
                response);
        check(
                response != null && response.contains("\"reference\":\"Clause 1\""),
                "label reference",
                response);
        check(
                response != null && response.contains("\"anchors\":{}"),
                "label anchors member",
                response);

        String sequences = Kaleidl.sequences();
        check(
                sequences != null
                        && sequences.contains("\"ok\":true")
                        && sequences.contains("DecimalNumericSequence"),
                "sequences op succeeds",
                sequences);

        String report = Kaleidl.labelReport(PROFILE, DOCUMENT, null);
        check(
                report != null
                        && report.contains("\"ok\":true")
                        && report.contains("\"assignment\":\"Clause 1\"")
                        && report.contains("\"anchors\":{}")
                        && report.contains("\"errors\":[]"),
                "label_report succeeds",
                report);

        String lintDocument = Kaleidl.lintDocument(DOCUMENT);
        check(
                lintDocument != null
                        && lintDocument.contains("\"ok\":true")
                        && lintDocument.contains("\"findings\":[]"),
                "lint_document reports the clean document",
                lintDocument);

        String direct = Kaleidl.call("manifest", "{\"profile\":" + quote(PROFILE) + ",\"document\":"
                + DOCUMENT + "}");
        check(
                direct != null
                        && direct.contains("\"ok\":true")
                        && direct.contains("\"labeller_id\":\"clause_labeller\""),
                "direct call returns the manifest",
                direct);

        String error = Kaleidl.call("no_such_op", "{}");
        check(
                error != null
                        && error.contains("\"ok\":false")
                        && error.contains("KALEIDL_ERROR"),
                "unknown op is a KALEIDL_ERROR envelope",
                error);

        if (failures == 0) {
            System.out.println("all Java binding checks passed");
            return;
        }
        System.out.println(failures + " Java binding check(s) failed");
        System.exit(1);
    }

    private static String quote(String text) {
        return "\""
                + text.replace("\\", "\\\\").replace("\"", "\\\"").replace("\n", "\\n")
                + "\"";
    }
}
