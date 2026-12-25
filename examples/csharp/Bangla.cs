// Bangla for .NET, through the C library. Put bangla.dll, libbangla.so or
// libbangla.dylib next to your program.
//
// Try it with .NET 10, the library being in this folder: dotnet run Bangla.cs
// (on Linux and macOS set LD_LIBRARY_PATH or DYLD_LIBRARY_PATH to the folder)

using System;
using System.Linq;
using System.Runtime.InteropServices;

/// <summary>Safe to use from several threads.</summary>
public sealed class Bangla : IDisposable
{
    IntPtr engine = bangla_new();

    public Bangla()
    {
        if (engine == IntPtr.Zero) throw new InvalidOperationException("the Bangla engine did not start");
    }

    /// <summary>Whole text at once, taking the best word every time.</summary>
    public string Convert(string text) => Take(bangla_convert(engine, text));

    /// <summary>Candidates for one roman word, best first. Kind is 'm' for a match,
    /// 'c' for a longer word, 'l' for the exact spelling of the fixed scheme.</summary>
    public (char Kind, string Word)[] Suggest(string before, string typed, int most = 7) =>
        Lines(bangla_suggest(engine, before, typed, (UIntPtr)most)).Select(line => (line[0], line.Substring(1))).ToArray();

    /// <summary>Likely next words.</summary>
    public string[] Predict(string before, int most = 5) => Lines(bangla_predict(engine, before, (UIntPtr)most));

    /// <summary>Remember that <paramref name="word"/> was chosen for <paramref name="typed"/>.</summary>
    public void Learn(string before, string typed, string word) => bangla_learn(engine, before, typed, word);

    public void Forget(string word) => bangla_forget(engine, word);

    /// <summary>What has been learned, as text to store and to set again.</summary>
    public string Learned
    {
        get => Take(bangla_export_learned(engine));
        set => bangla_import_learned(engine, value);
    }

    public void Dispose()
    {
        bangla_free(engine);
        engine = IntPtr.Zero;
    }

    static string[] Lines(IntPtr text) => Take(text).Split(new[] { '\n' }, StringSplitOptions.RemoveEmptyEntries);

    static string Take(IntPtr text)
    {
        try { return Marshal.PtrToStringUTF8(text) ?? ""; }
        finally { bangla_string_free(text); }
    }

    const string Library = "bangla";
    const UnmanagedType Utf8 = UnmanagedType.LPUTF8Str;

    [DllImport(Library)] static extern IntPtr bangla_new();
    [DllImport(Library)] static extern void bangla_free(IntPtr engine);
    [DllImport(Library)] static extern void bangla_string_free(IntPtr text);
    [DllImport(Library)] static extern IntPtr bangla_convert(IntPtr engine, [MarshalAs(Utf8)] string text);
    [DllImport(Library)] static extern IntPtr bangla_suggest(IntPtr engine, [MarshalAs(Utf8)] string before, [MarshalAs(Utf8)] string typed, UIntPtr max);
    [DllImport(Library)] static extern IntPtr bangla_predict(IntPtr engine, [MarshalAs(Utf8)] string before, UIntPtr max);
    [DllImport(Library)] static extern void bangla_learn(IntPtr engine, [MarshalAs(Utf8)] string before, [MarshalAs(Utf8)] string typed, [MarshalAs(Utf8)] string word);
    [DllImport(Library)] static extern void bangla_forget(IntPtr engine, [MarshalAs(Utf8)] string word);
    [DllImport(Library)] static extern IntPtr bangla_export_learned(IntPtr engine);
    [DllImport(Library)] static extern void bangla_import_learned(IntPtr engine, [MarshalAs(Utf8)] string data);
}

public static class Example
{
    public static void Main()
    {
        Console.OutputEncoding = new System.Text.UTF8Encoding(false);
        using var bangla = new Bangla();

        Console.WriteLine(bangla.Convert("ajke khub gorom poreche."));
        Console.WriteLine(string.Join(", ", bangla.Suggest("আমি তোমাকে ", "bhalobashi", 3).Select(s => s.Word)));
        Console.WriteLine(string.Join(", ", bangla.Predict("আমি তোমাকে ", 3)));

        // The user prefers another spelling. Keep `Learned` for the next time.
        bangla.Learn("", "bhalobashi", "ভালবাসি");
        bangla.Learned = bangla.Learned;
        Console.WriteLine(bangla.Suggest("", "bhalobashi", 1)[0].Word);
    }
}
