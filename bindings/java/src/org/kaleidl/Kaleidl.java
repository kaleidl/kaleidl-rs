package org.kaleidl;

import java.lang.foreign.Arena;
import java.lang.foreign.FunctionDescriptor;
import java.lang.foreign.Linker;
import java.lang.foreign.MemorySegment;
import java.lang.foreign.SymbolLookup;
import java.lang.foreign.ValueLayout;
import java.lang.invoke.MethodHandle;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Locale;

/**
 * Zero-dependency Java binding for the kaleidl C ABI (kaleidl/kaleidl-rs#138),
 * using the Foreign Function &amp; Memory API ({@code java.lang.foreign}, final
 * since JDK 22).
 *
 * <p>{@link #version()} returns the ABI version; {@link #call(String, String)}
 * dispatches an op with a JSON request and returns the JSON response envelope
 * ({@code {"ok":true,"result":...}} or
 * {@code {"ok":false,"error":{"code":"KALEIDL_*","message":"..."}}}). The
 * convenience methods build the request JSON for the common ops. The request
 * and response shapes of every op are documented in {@code c-abi/README.md}.
 *
 * <p>The native library is located from the {@code KALEIDL_C_LIB} environment
 * variable (a path to the cdylib/staticlib) or the cargo target directories of
 * {@code c-abi}:
 *
 * <pre>{@code
 * String response = Kaleidl.label(profileLml, documentJson, null);
 * if (response.contains("\"ok\":true")) { ... }
 * }</pre>
 */
public final class Kaleidl {
    private static final Linker LINKER = Linker.nativeLinker();
    private static final MethodHandle CALL;
    private static final MethodHandle VERSION_HANDLE;
    private static final MethodHandle FREE;

    static {
        SymbolLookup lookup = SymbolLookup.libraryLookup(locateLibrary(), Arena.global());
        CALL = LINKER.downcallHandle(
                lookup.find("kaleidl_call")
                        .orElseThrow(() -> new UnsatisfiedLinkError(
                                "kaleidl_call is not exported by the kaleidl C library")),
                FunctionDescriptor.of(ValueLayout.ADDRESS, ValueLayout.ADDRESS, ValueLayout.ADDRESS));
        VERSION_HANDLE = LINKER.downcallHandle(
                lookup.find("kaleidl_version")
                        .orElseThrow(() -> new UnsatisfiedLinkError(
                                "kaleidl_version is not exported by the kaleidl C library")),
                FunctionDescriptor.of(ValueLayout.ADDRESS));
        FREE = LINKER.downcallHandle(
                lookup.find("kaleidl_free")
                        .orElseThrow(() -> new UnsatisfiedLinkError(
                                "kaleidl_free is not exported by the kaleidl C library")),
                FunctionDescriptor.ofVoid(ValueLayout.ADDRESS));
    }

    private Kaleidl() {}

    private static Path locateLibrary() {
        String configured = System.getenv("KALEIDL_C_LIB");
        if (configured != null && !configured.isBlank()) {
            return Path.of(configured).toAbsolutePath();
        }
        String os = System.getProperty("os.name", "").toLowerCase(Locale.ROOT);
        String name;
        if (os.contains("mac") || os.contains("darwin")) {
            name = "libkaleidl_c.dylib";
        } else if (os.contains("win")) {
            name = "kaleidl_c.dll";
        } else {
            name = "libkaleidl_c.so";
        }
        String[] directories = {
            "c-abi/target/release",
            "c-abi/target/debug",
            "../../c-abi/target/release",
            "../../c-abi/target/debug",
        };
        for (String directory : directories) {
            Path candidate = Path.of(directory, name);
            if (Files.isRegularFile(candidate)) {
                return candidate.toAbsolutePath();
            }
        }
        throw new UnsatisfiedLinkError(
                "cannot find " + name + " in the c-abi cargo target directories; build it with"
                        + " `cargo build --manifest-path c-abi/Cargo.toml` or set KALEIDL_C_LIB to"
                        + " its path");
    }

    /**
     * The ABI version (the crate version), or {@code null} when the native
     * library returns NULL.
     */
    public static String version() {
        try {
            MemorySegment pointer = (MemorySegment) VERSION_HANDLE.invokeExact();
            if (pointer.equals(MemorySegment.NULL)) {
                return null;
            }
            return pointer.reinterpret(Long.MAX_VALUE).getString(0);
        } catch (Throwable throwable) {
            throw new IllegalStateException("kaleidl_version failed", throwable);
        }
    }

    /**
     * Dispatches {@code op} with the JSON request {@code requestJson} and
     * returns the JSON response envelope, or {@code null} when either argument
     * is {@code null}.
     *
     * @see <a href="../../../../c-abi/README.md">c-abi/README.md</a> for the ops
     *     and their request/response shapes
     */
    public static String call(String op, String requestJson) {
        if (op == null || requestJson == null) {
            return null;
        }
        try (Arena arena = Arena.ofConfined()) {
            MemorySegment opSegment = cString(arena, op);
            MemorySegment requestSegment = cString(arena, requestJson);
            MemorySegment pointer = (MemorySegment) CALL.invokeExact(opSegment, requestSegment);
            if (pointer.equals(MemorySegment.NULL)) {
                return null;
            }
            try {
                return pointer.reinterpret(Long.MAX_VALUE).getString(0);
            } finally {
                FREE.invokeExact(pointer);
            }
        } catch (Throwable throwable) {
            throw new IllegalStateException("kaleidl_call(" + op + ") failed", throwable);
        }
    }

    /** Labels an LML profile's document; {@code labelsJson} may be {@code null}. */
    public static String label(String profile, String document) {
        return label(profile, document, null);
    }

    /** Labels an LML profile's document with an optional host label catalog JSON. */
    public static String label(String profile, String document, String labelsJson) {
        return call("label", request(profile, document, labelsJson, null));
    }

    /** The label manifest of an LML profile's document. */
    public static String manifest(String profile, String document) {
        return manifest(profile, document, null);
    }

    /** The label manifest of an LML profile's document with an optional label catalog. */
    public static String manifest(String profile, String document, String labelsJson) {
        return call("manifest", request(profile, document, labelsJson, null));
    }

    /** Verifies an LML profile's document against the expected labels JSON object or string. */
    public static String verify(String profile, String document, String expectedJson) {
        return verify(profile, document, expectedJson, null);
    }

    /** Verifies an LML profile's document against expected labels with an optional label catalog. */
    public static String verify(
            String profile, String document, String expectedJson, String labelsJson) {
        return call("verify", request(profile, document, labelsJson, expectedJson));
    }

    /** The profile lint findings of an LML profile. */
    public static String lint(String profile) {
        return call("lint", request(profile, null, null, null));
    }

    /** The document lint findings of a content tree (no profile needed). */
    public static String lintDocument(String document) {
        if (document == null) {
            throw new IllegalArgumentException("document is required");
        }
        return call("lint_document", "{\"document\":" + rawOrString(document) + "}");
    }

    /** Error-tolerant labeling of an LML profile's document with an optional label catalog. */
    public static String labelReport(String profile, String document) {
        return labelReport(profile, document, null);
    }

    /**
     * Error-tolerant labeling: the labels that succeeded, their anchors and the per-element
     * errors, for an LML profile's document with an optional label catalog JSON.
     */
    public static String labelReport(String profile, String document, String labelsJson) {
        return call("label_report", request(profile, document, labelsJson, null));
    }

    /** Validates an LML profile; a load failure is an error envelope. */
    public static String validate(String profile) {
        return call("validate", request(profile, null, null, null));
    }

    /** Compiles an LML profile to the cache form. */
    public static String compile(String profile) {
        return call("compile", request(profile, null, null, null));
    }

    /** The canonical LML realization of an LML profile. */
    public static String toLml(String profile) {
        return call("to_lml", request(profile, null, null, null));
    }

    /** The built-in sequence instance names. */
    public static String sequences() {
        return call("sequences", "{}");
    }

    private static MemorySegment cString(Arena arena, String text) {
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        MemorySegment segment = arena.allocate(bytes.length + 1L);
        for (int index = 0; index < bytes.length; index++) {
            segment.set(ValueLayout.JAVA_BYTE, index, bytes[index]);
        }
        segment.set(ValueLayout.JAVA_BYTE, bytes.length, (byte) 0);
        return segment;
    }

    private static String request(
            String profile, String document, String labelsJson, String expectedJson) {
        if (profile == null) {
            throw new IllegalArgumentException("profile is required");
        }
        StringBuilder builder = new StringBuilder();
        builder.append("{\"profile\":").append(quote(profile));
        if (document != null) {
            builder.append(",\"document\":").append(rawOrString(document));
        }
        if (labelsJson != null && !labelsJson.isBlank()) {
            builder.append(",\"labels\":").append(rawOrString(labelsJson));
        }
        if (expectedJson != null && !expectedJson.isBlank()) {
            builder.append(",\"expected\":").append(rawOrString(expectedJson));
        }
        builder.append('}');
        return builder.toString();
    }

    /** Embeds JSON object/array text as-is; anything else is quoted as a JSON string. */
    private static String rawOrString(String text) {
        String trimmed = text.trim();
        if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
            return trimmed;
        }
        return quote(text);
    }

    private static String quote(String text) {
        StringBuilder builder = new StringBuilder(text.length() + 2);
        builder.append('"');
        for (int index = 0; index < text.length(); index++) {
            char c = text.charAt(index);
            switch (c) {
                case '"':
                    builder.append("\\\"");
                    break;
                case '\\':
                    builder.append("\\\\");
                    break;
                case '\n':
                    builder.append("\\n");
                    break;
                case '\r':
                    builder.append("\\r");
                    break;
                case '\t':
                    builder.append("\\t");
                    break;
                case '\b':
                    builder.append("\\b");
                    break;
                case '\f':
                    builder.append("\\f");
                    break;
                default:
                    if (c < 0x20) {
                        builder.append(String.format("\\u%04x", (int) c));
                    } else {
                        builder.append(c);
                    }
                    break;
            }
        }
        builder.append('"');
        return builder.toString();
    }
}
