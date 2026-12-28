// Bringing in words another IME exported (decision 0036, addendum of
// 2026-12-28).
//
// Every one of these files is tab-separated: reading, word, part of speech,
// comment. What differs is the encoding, which lines are comments, and the
// names for the parts of speech.
//
// The same rule as the dictionary itself: a bad line costs that line. What is
// added here is that the user is told which, and why.

using System.Text;
using System.Text.Unicode;

namespace Ohagey.Settings.Core;

public enum DictionaryFileProblem
{
    None,
    Unreadable,
    TooLarge,
    /// <summary>Microsoft IME's .dic, most likely, rather than its text export.</summary>
    NotText,
    /// <summary>Text, but nothing in it looks like a dictionary.</summary>
    NoWords,
}

public enum ImportSkipReason
{
    NotAnEntry,
    Garbled,
    EmptyReading,
    EmptyWord,
    ReadingIsNotKana,
    TooLong,
    Conjugates,
    Affix,
    Suppression,
    SuggestionOnly,
    UnknownPartOfSpeech,
    DictionaryFull,
}

/// <summary>A line that was not registered.</summary>
/// <param name="Text">The line as the user would recognise it.</param>
/// <param name="PartOfSpeech">As the file named it.</param>
public sealed record SkippedImportLine(int Line, ImportSkipReason Reason, string Text, string PartOfSpeech);

/// <param name="ChangedFrom">The file's part of speech, when it had no equivalent.</param>
public sealed record ImportedEntry(int Line, UserDictionaryEntry Entry, string? ChangedFrom, string Text);

/// <summary>A file that has been read but not yet merged.</summary>
public sealed record DictionaryImportSource(
    DictionaryFileProblem Problem,
    IReadOnlyList<ImportedEntry> Entries,
    IReadOnlyList<SkippedImportLine> Skipped)
{
    public static DictionaryImportSource Rejected(DictionaryFileProblem problem) =>
        new(problem, Array.Empty<ImportedEntry>(), Array.Empty<SkippedImportLine>());
}

public static class DictionaryImport
{
    /// <summary>Largest file read.</summary>
    /// <remarks>
    /// A full dictionary with every field at its limit is about 6 MB, so nothing
    /// Ohagey could hold is refused by this.
    /// </remarks>
    public const int MaximumFileSize = 10 * 1024 * 1024;

    public static DictionaryImportSource Load(string path)
    {
        try
        {
            using var stream = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
            if (stream.Length > MaximumFileSize)
            {
                return DictionaryImportSource.Rejected(DictionaryFileProblem.TooLarge);
            }

            var bytes = new byte[stream.Length];
            var read = stream.ReadAtLeast(bytes, bytes.Length, throwOnEndOfStream: false);
            return Parse(Decode(bytes.AsSpan(0, read)));
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException)
        {
            return DictionaryImportSource.Rejected(DictionaryFileProblem.Unreadable);
        }
    }

    // ── Encoding ────────────────────────────────────────────────────────────

    /// <summary>Text from bytes that do not say what they are.</summary>
    private static string Decode(ReadOnlySpan<byte> bytes)
    {
        if (bytes.StartsWith(Encoding.Unicode.Preamble)) return Encoding.Unicode.GetString(bytes[2..]);
        if (bytes.StartsWith(Encoding.BigEndianUnicode.Preamble))
        {
            return Encoding.BigEndianUnicode.GetString(bytes[2..]);
        }
        if (bytes.StartsWith(Encoding.UTF8.Preamble)) return Encoding.UTF8.GetString(bytes[3..]);

        return LooksLikeUtf8(bytes) ? Encoding.UTF8.GetString(bytes) : ShiftJis.GetString(bytes);
    }

    /// <summary>Decided by the majority of lines, not by the first bad byte.</summary>
    /// <remarks>
    /// Most UTF-8 Japanese is also valid as Shift_JIS, so falling back on any
    /// invalid sequence would let one damaged line turn a whole UTF-8 file into
    /// nonsense that decodes without complaint. A newline byte is never part of
    /// a longer character in either encoding.
    /// </remarks>
    private static bool LooksLikeUtf8(ReadOnlySpan<byte> bytes)
    {
        var valid = 0;
        var invalid = 0;
        while (!bytes.IsEmpty)
        {
            var end = bytes.IndexOf((byte)'\n');
            var line = end < 0 ? bytes : bytes[..end];
            bytes = end < 0 ? default : bytes[(end + 1)..];

            if (Ascii.IsValid(line)) continue;
            if (Utf8.IsValid(line)) valid++;
            else invalid++;
        }
        return valid >= invalid;
    }

    /// <summary>
    /// Code page 932. .NET leaves it out of the default set but ships it, so no
    /// package is needed.
    /// </summary>
    private static readonly Encoding ShiftJis = CodePagesEncodingProvider.Instance.GetEncoding(
        932, EncoderFallback.ReplacementFallback, new DecoderReplacementFallback("\uFFFD"))!;

    // ── Lines ───────────────────────────────────────────────────────────────

    public static DictionaryImportSource Parse(string contents)
    {
        if (contents.Contains('\0')) return DictionaryImportSource.Rejected(DictionaryFileProblem.NotText);

        var lines = UserDictionary.SplitLines(contents).Select(line => line.Text.TrimStart(' ')).ToList();
        var first = lines.Find(line => !string.IsNullOrWhiteSpace(line)) ?? string.Empty;
        var isOhagey = first.StartsWith("#!ohagey-userdict", StringComparison.Ordinal);
        // Microsoft IME comments with "!" and the others with "#". Each allows
        // the other's as the start of a reading, so only one is a comment in any
        // given file. A tab means it is a word: Google's export has no header.
        var comment = first.StartsWith('!') && !first.Contains('\t') ? '!' : '#';

        var entries = new List<ImportedEntry>();
        var skipped = new List<SkippedImportLine>();
        var sawFields = false;

        for (var i = 0; i < lines.Count; i++)
        {
            var line = lines[i];
            if (string.IsNullOrWhiteSpace(line) || line.StartsWith(comment)) continue;

            // Not trimmed of tabs first: with the reading missing, the word would
            // move into its place and the part of speech become the word.
            var fields = line.Split('\t');
            sawFields |= fields.Length > 1;
            var partOfSpeech = fields.Length > 2 ? fields[2].Trim() : string.Empty;
            var (entry, changed, reason) = Read(fields, partOfSpeech, isOhagey);
            var text = Abbreviate(fields.Length > 1 ? $"{fields[0].Trim()} → {fields[1].Trim()}" : line.Trim());

            if (entry is null) skipped.Add(new SkippedImportLine(i + 1, reason, text, partOfSpeech));
            else entries.Add(new ImportedEntry(i + 1, entry, changed ? partOfSpeech : null, text));
        }

        return sawFields
            ? new DictionaryImportSource(DictionaryFileProblem.None, entries, skipped)
            : DictionaryImportSource.Rejected(DictionaryFileProblem.NoWords);
    }

    private static (UserDictionaryEntry? Entry, bool Changed, ImportSkipReason Reason) Read(
        string[] fields, string partOfSpeech, bool isOhagey)
    {
        if (fields.Length < 2) return (null, false, ImportSkipReason.NotAnEntry);
        if (fields[0].Contains('\uFFFD') || fields[1].Contains('\uFFFD'))
        {
            return (null, false, ImportSkipReason.Garbled);
        }

        var known = PartsOfSpeech.TryFromKey(partOfSpeech);
        var mapping = known is not null
            ? new PartOfSpeechMapping(known, true, default)
            : isOhagey
                ? new PartOfSpeechMapping(PartsOfSpeech.Fallback, partOfSpeech.Length == 0, default)
                : ForeignPartOfSpeech.Map(partOfSpeech);

        // Before the fields are checked: "this was a suppressed word" explains a
        // line better than whatever else is wrong with it.
        if (mapping.PartOfSpeech is not { } value)
        {
            return (null, false, mapping.Problem switch
            {
                UnsupportedPartOfSpeech.Conjugates => ImportSkipReason.Conjugates,
                UnsupportedPartOfSpeech.Affix => ImportSkipReason.Affix,
                UnsupportedPartOfSpeech.Suppression => ImportSkipReason.Suppression,
                UnsupportedPartOfSpeech.SuggestionOnly => ImportSkipReason.SuggestionOnly,
                _ => ImportSkipReason.UnknownPartOfSpeech,
            });
        }

        var entry = new UserDictionaryEntry(
            UserDictionary.NormalizeReading(fields[0]), fields[1].Trim(), value);
        return UserDictionary.Validate(entry) switch
        {
            UserDictionaryProblem.None => (entry, !mapping.IsExact, default),
            UserDictionaryProblem.EmptyReading => (null, false, ImportSkipReason.EmptyReading),
            UserDictionaryProblem.EmptyWord => (null, false, ImportSkipReason.EmptyWord),
            UserDictionaryProblem.ReadingIsNotKana => (null, false, ImportSkipReason.ReadingIsNotKana),
            _ => (null, false, ImportSkipReason.TooLong),
        };
    }

    private static string Abbreviate(string text) => text.Length <= 60 ? text : text[..60] + "…";

    // ── Merging ─────────────────────────────────────────────────────────────

    /// <summary>Adds what is not already there.</summary>
    /// <remarks>
    /// A word the user already has keeps the part of speech they gave it. That
    /// is what makes importing the same file twice do nothing the second time.
    /// </remarks>
    public static DictionaryImportReport Merge(UserDictionaryDocument document, DictionaryImportSource source)
    {
        var added = new List<ImportedEntry>();
        var skipped = source.Skipped.ToList();
        var alreadyPresent = 0;

        foreach (var item in source.Entries)
        {
            if (document.Contains(item.Entry))
            {
                alreadyPresent++;
            }
            else if (document.Set(item.Entry) == UserDictionaryEdit.Full)
            {
                skipped.Add(new SkippedImportLine(
                    item.Line, ImportSkipReason.DictionaryFull, item.Text, string.Empty));
            }
            else
            {
                added.Add(item);
            }
        }

        return new DictionaryImportReport(added, alreadyPresent, skipped.OrderBy(line => line.Line).ToList());
    }

    /// <summary>Why nothing at all could be read from a file.</summary>
    public static string Explain(DictionaryFileProblem problem) => problem switch
    {
        DictionaryFileProblem.Unreadable =>
            "ファイルを開けませんでした。ほかのアプリで開いている場合は、閉じてからもう一度お試しください。",
        DictionaryFileProblem.TooLarge =>
            $"ファイルが大きすぎます(上限 {MaximumFileSize / 1024 / 1024} MB)。分割して取り込んでください。",
        DictionaryFileProblem.NotText =>
            "テキストファイルではありません。元の IME の辞書ツールで、テキスト形式に書き出したファイルを選んでください。",
        DictionaryFileProblem.NoWords =>
            "単語が見つかりませんでした。「読み・単語・品詞」がタブで区切られたテキストファイルを選んでください。",
        _ => string.Empty,
    };
}

/// <summary>What an import did, in the terms it is shown in.</summary>
public sealed record DictionaryImportReport(
    IReadOnlyList<ImportedEntry> Added,
    int AlreadyPresent,
    IReadOnlyList<SkippedImportLine> Skipped)
{
    public string Title => Added.Count > 0
        ? $"{Added.Count:N0} 語を取り込みました"
        : "新しく取り込んだ単語はありません";

    /// <summary>The counts, then anything that did not go in as it was written.</summary>
    public string Summary
    {
        get
        {
            var lines = new List<string>
            {
                $"追加 {Added.Count:N0} 語 / 登録済み {AlreadyPresent:N0} 語 / 取り込まなかった行 {Skipped.Count:N0} 行",
            };

            var changed = Added.Where(item => item.ChangedFrom is not null)
                .GroupBy(item => $"{item.ChangedFrom} → {item.Entry.PartOfSpeech.DisplayName()}")
                .ToList();
            if (changed.Count > 0)
            {
                lines.Add("おはぎーに無い品詞は置き換えました: " + Counts(changed, "語"));
            }

            lines.AddRange(Skipped.GroupBy(line => line.Reason)
                .OrderBy(group => group.Key)
                .Select(group => $"{Describe(group.Key)}: {group.Count():N0} 行" + PartsOfSpeechIn(group)));
            return string.Join('\n', lines);
        }
    }

    /// <summary>Most lines <see cref="Details"/> lists.</summary>
    public const int MaximumDetails = 1_000;

    /// <summary>The lines that were not registered, one per line.</summary>
    public string Details => string.Join('\n', Skipped.Take(MaximumDetails).Select(line =>
            $"{line.Line} 行目: {line.Text}"
            + (line.PartOfSpeech.Length > 0 ? $"({line.PartOfSpeech})" : string.Empty)
            + $" — {Describe(line.Reason)}"))
        + (Skipped.Count > MaximumDetails ? $"\nほか {Skipped.Count - MaximumDetails:N0} 行" : string.Empty);

    private static string PartsOfSpeechIn(IGrouping<ImportSkipReason, SkippedImportLine> group) =>
        group.Key is ImportSkipReason.Conjugates or ImportSkipReason.Affix or ImportSkipReason.UnknownPartOfSpeech
            ? $"({Counts(group.GroupBy(line => line.PartOfSpeech).ToList(), string.Empty)})"
            : string.Empty;

    private static string Counts<T>(IReadOnlyCollection<IGrouping<string, T>> groups, string unit)
    {
        const int shown = 5;
        return string.Join("、", groups.OrderByDescending(group => group.Count())
                .Take(shown)
                .Select(group => $"{group.Key} {group.Count():N0}{(unit.Length > 0 ? " " + unit : string.Empty)}"))
            + (groups.Count > shown ? " など" : string.Empty);
    }

    public static string Describe(ImportSkipReason reason) => reason switch
    {
        ImportSkipReason.NotAnEntry => "タブで区切られていない",
        ImportSkipReason.Garbled => "文字化けしている",
        ImportSkipReason.EmptyReading => "読みが無い",
        ImportSkipReason.EmptyWord => "単語が無い",
        ImportSkipReason.ReadingIsNotKana => "読みがかなではない",
        ImportSkipReason.TooLong => $"読みか単語が {UserDictionary.MaximumFieldLength} 文字を超えている",
        ImportSkipReason.Conjugates => "活用する品詞は登録できない",
        ImportSkipReason.Affix => "ほかの語に付く品詞は登録できない",
        ImportSkipReason.Suppression => "候補に出さないための単語(抑制単語)",
        ImportSkipReason.SuggestionOnly => "変換候補に出さない単語(サジェストのみ)",
        ImportSkipReason.UnknownPartOfSpeech => "知らない品詞",
        ImportSkipReason.DictionaryFull => $"ユーザー辞書の上限({UserDictionary.MaximumEntries:N0} 語)を超えた",
        _ => string.Empty,
    };
}
