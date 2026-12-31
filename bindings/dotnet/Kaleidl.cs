#nullable enable
using System;
using System.Runtime.InteropServices;
using System.Text;

namespace Kaleidl
{
    /// <summary>
    /// P/Invoke binding for the kaleidl C ABI (kaleidl/kaleidl-rs#138).
    ///
    /// <para><see cref="Version"/> returns the ABI version.
    /// <see cref="Call"/> dispatches an op with a JSON request and returns the
    /// JSON response envelope (<c>{"ok":true,"result":...}</c> or
    /// <c>{"ok":false,"error":{"code":"KALEIDL_*","message":"..."}}</c>). The
    /// convenience methods build the request JSON for the common ops. The
    /// request and response shapes of every op are documented in
    /// c-abi/README.md.</para>
    ///
    /// <para>Place <c>kaleidl_c.dll</c> (Windows) / <c>libkaleidl_c.so</c>
    /// (Linux) / <c>libkaleidl_c.dylib</c> (macOS) where the runtime resolves
    /// <c>kaleidl_c</c>, or install a resolver with
    /// <see cref="NativeLibrary.SetDllImportResolver"/> (see README.md).</para>
    /// </summary>
    public static class Kaleidl
    {
        private const string LibraryName = "kaleidl_c";

        [DllImport(LibraryName, EntryPoint = "kaleidl_version", CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr kaleidl_version();

        [DllImport(LibraryName, EntryPoint = "kaleidl_call", CallingConvention = CallingConvention.Cdecl)]
        private static extern IntPtr kaleidl_call(IntPtr op, IntPtr requestJson);

        [DllImport(LibraryName, EntryPoint = "kaleidl_free", CallingConvention = CallingConvention.Cdecl)]
        private static extern void kaleidl_free(IntPtr pointer);

        /// <summary>The ABI version string (the crate version).</summary>
        public static string Version()
        {
            return Marshal.PtrToStringUTF8(kaleidl_version()) ?? string.Empty;
        }

        /// <summary>
        /// Dispatches <paramref name="op"/> with the JSON request
        /// <paramref name="requestJson"/> and returns the JSON response
        /// envelope, or <c>null</c> when either argument is <c>null</c>.
        /// </summary>
        public static string? Call(string op, string requestJson)
        {
            if (op == null || requestJson == null)
            {
                return null;
            }
            IntPtr opPointer = Marshal.StringToCoTaskMemUTF8(op);
            IntPtr requestPointer = Marshal.StringToCoTaskMemUTF8(requestJson);
            try
            {
                IntPtr response = kaleidl_call(opPointer, requestPointer);
                if (response == IntPtr.Zero)
                {
                    return null;
                }
                try
                {
                    return Marshal.PtrToStringUTF8(response);
                }
                finally
                {
                    kaleidl_free(response);
                }
            }
            finally
            {
                Marshal.FreeCoTaskMem(opPointer);
                Marshal.FreeCoTaskMem(requestPointer);
            }
        }

        /// <summary>Labels an LML profile's document; <paramref name="labelsJson"/> is the optional host label catalog JSON.</summary>
        public static string? Label(string profile, string document, string? labelsJson = null)
        {
            return Call("label", Request(profile, document, labelsJson, null));
        }

        /// <summary>The label manifest of an LML profile's document.</summary>
        public static string? Manifest(string profile, string document, string? labelsJson = null)
        {
            return Call("manifest", Request(profile, document, labelsJson, null));
        }

        /// <summary>Verifies an LML profile's document against the expected labels JSON.</summary>
        public static string? Verify(
            string profile, string document, string expectedJson, string? labelsJson = null)
        {
            return Call("verify", Request(profile, document, labelsJson, expectedJson));
        }

        /// <summary>The profile lint findings of an LML profile.</summary>
        public static string? Lint(string profile)
        {
            return Call("lint", Request(profile, null, null, null));
        }

        /// <summary>The document lint findings of a content tree (no profile needed).</summary>
        public static string? LintDocument(string document)
        {
            if (document == null)
            {
                throw new ArgumentNullException(nameof(document));
            }
            return Call("lint_document", "{\"document\":" + RawOrString(document) + "}");
        }

        /// <summary>
        /// Error-tolerant labeling of an LML profile's document: the labels
        /// that succeeded, their anchors and the per-element errors.
        /// </summary>
        public static string? LabelReport(string profile, string document, string? labelsJson = null)
        {
            return Call("label_report", Request(profile, document, labelsJson, null));
        }

        /// <summary>Validates an LML profile; a load failure is an error envelope.</summary>
        public static string? Validate(string profile)
        {
            return Call("validate", Request(profile, null, null, null));
        }

        /// <summary>Compiles an LML profile to the cache form.</summary>
        public static string? Compile(string profile)
        {
            return Call("compile", Request(profile, null, null, null));
        }

        /// <summary>The canonical LML realization of an LML profile.</summary>
        public static string? ToLml(string profile)
        {
            return Call("to_lml", Request(profile, null, null, null));
        }

        /// <summary>The built-in sequence instance names.</summary>
        public static string? Sequences()
        {
            return Call("sequences", "{}");
        }

        private static string Request(
            string profile, string? document, string? labelsJson, string? expectedJson)
        {
            if (profile == null)
            {
                throw new ArgumentNullException(nameof(profile));
            }
            var builder = new StringBuilder();
            builder.Append("{\"profile\":").Append(Quote(profile));
            if (document != null)
            {
                builder.Append(",\"document\":").Append(RawOrString(document));
            }
            if (!string.IsNullOrWhiteSpace(labelsJson))
            {
                builder.Append(",\"labels\":").Append(RawOrString(labelsJson));
            }
            if (!string.IsNullOrWhiteSpace(expectedJson))
            {
                builder.Append(",\"expected\":").Append(RawOrString(expectedJson));
            }
            builder.Append('}');
            return builder.ToString();
        }

        /// <summary>Embeds JSON object/array text as-is; anything else is quoted as a JSON string.</summary>
        private static string RawOrString(string text)
        {
            string trimmed = text.Trim();
            if (trimmed.StartsWith("{", StringComparison.Ordinal)
                || trimmed.StartsWith("[", StringComparison.Ordinal))
            {
                return trimmed;
            }
            return Quote(text);
        }

        private static string Quote(string text)
        {
            var builder = new StringBuilder(text.Length + 2);
            builder.Append('"');
            foreach (char c in text)
            {
                switch (c)
                {
                    case '"':
                        builder.Append("\\\"");
                        break;
                    case '\\':
                        builder.Append("\\\\");
                        break;
                    case '\n':
                        builder.Append("\\n");
                        break;
                    case '\r':
                        builder.Append("\\r");
                        break;
                    case '\t':
                        builder.Append("\\t");
                        break;
                    case '\b':
                        builder.Append("\\b");
                        break;
                    case '\f':
                        builder.Append("\\f");
                        break;
                    default:
                        if (c < 0x20)
                        {
                            builder.Append("\\u").Append(((int)c).ToString("x4"));
                        }
                        else
                        {
                            builder.Append(c);
                        }
                        break;
                }
            }
            builder.Append('"');
            return builder.ToString();
        }
    }
}
