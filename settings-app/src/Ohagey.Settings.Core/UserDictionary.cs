// The user dictionary file, as the settings app edits it (decision 0036).
//
// The second implementation of this format; the engine's is in
// engine/Sources/OhageyEngineCore/UserDictionary.swift. See the note at the top
// of SettingsSchema.cs about why two implementations are tolerable here and
// what keeps them together.
//
// The rule that matters most: a line that does not parse costs one word, not
// the file. This holds words someone may have typed in over years, and it is
// plausibly hand-edited.

using System.Text;

namespace Ohagey.Settings.Core;

/// <summary>Part of speech, by the names the file uses.</summary>
/// <remarks>
/// Deliberately a small closed set with ASCII keys. The converter wants numeric
/// ids that mean nothing outside it and are free to change between upstream
/// versions; a user's dictionary file must not depend on those. The mapping
/// lives in the engine, beside the converter.
///
/// These are keys, not labels. Anything shown to a user is a separate,
/// translatable string — see <see cref="PartsOfSpeech.DisplayName"/>.
/// </remarks>
public enum PartOfSpeech
{
    Noun,
    ProperNoun,
    PersonName,
    Surname,
    GivenName,
    Organization,
    PlaceName,
    Symbol,
}

public static class PartsOfSpeech
{
    /// <summary>The fallback for a missing or unrecognised part of speech.</summary>
    /// <remarks>
    /// A file naming one this build has never heard of is a newer settings app,
    /// not a reason to drop the user's word.
    /// </remarks>
    public const PartOfSpeech Fallback = PartOfSpeech.Noun;

    /// <summary>The key as written in the file.</summary>
    public static string ToKey(this PartOfSpeech value) => value switch
    {
        PartOfSpeech.Noun => "noun",
        PartOfSpeech.ProperNoun => "propernoun",
        PartOfSpeech.PersonName => "personname",
        PartOfSpeech.Surname => "surname",
        PartOfSpeech.GivenName => "givenname",
        PartOfSpeech.Organization => "organization",
        PartOfSpeech.PlaceName => "placename",
        PartOfSpeech.Symbol => "symbol",
        _ => "noun",
    };

    public static PartOfSpeech FromKey(string? key) => TryFromKey(key) ?? Fallback;

    /// <summary>Null for a name this build does not know.</summary>
    public static PartOfSpeech? TryFromKey(string? key) => key?.Trim().ToLowerInvariant() switch
    {
        "noun" => PartOfSpeech.Noun,
        "propernoun" => PartOfSpeech.ProperNoun,
        "personname" => PartOfSpeech.PersonName,
        "surname" => PartOfSpeech.Surname,
        "givenname" => PartOfSpeech.GivenName,
        "organization" => PartOfSpeech.Organization,
        "placename" => PartOfSpeech.PlaceName,
        "symbol" => PartOfSpeech.Symbol,
        _ => null,
    };

    /// <summary>What the UI shows. Japanese, because the users are.</summary>
    public static string DisplayName(this PartOfSpeech value) => value switch
    {
        PartOfSpeech.Noun => "名詞",
        PartOfSpeech.ProperNoun => "固有名詞",
        PartOfSpeech.PersonName => "人名",
        PartOfSpeech.Surname => "人名(姓)",
        PartOfSpeech.GivenName => "人名(名)",
        PartOfSpeech.Organization => "組織名",
        PartOfSpeech.PlaceName => "地名",
        PartOfSpeech.Symbol => "記号",
        _ => "名詞",
    };
}

/// <summary>One registered word.</summary>
public sealed record UserDictionaryEntry(
    string Reading,
    string Word,
    PartOfSpeech PartOfSpeech = PartsOfSpeech.Fallback);

/// <summary>Why an entry was refused.</summary>
public enum UserDictionaryProblem
{
    None,
    EmptyReading,
    EmptyWord,
    ReadingIsNotKana,
    ReadingTooLong,
    WordTooLong,
}

public static class UserDictionary
{
    /// <summary>First line, so a reader can tell what it is looking at.</summary>
    public const string Header = "#!ohagey-userdict 1";

    public const int MaximumFieldLength = 100;
    public const int MaximumEntries = 10_000;

    /// <summary>The file, under the per-user data directory (decision 0024).</summary>
    public static string FilePath => Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),
        "Ohagey",
        "userdict.tsv");

    // ── Validation ──────────────────────────────────────────────────────────

    /// <summary>Checks an entry, returning <see cref="UserDictionaryProblem.None"/> when it is fine.</summary>
    public static UserDictionaryProblem Validate(UserDictionaryEntry entry)
    {
        var reading = entry.Reading.Trim();
        var word = entry.Word.Trim();

        if (reading.Length == 0) return UserDictionaryProblem.EmptyReading;
        if (word.Length == 0) return UserDictionaryProblem.EmptyWord;
        if (reading.Length > MaximumFieldLength) return UserDictionaryProblem.ReadingTooLong;
        if (word.Length > MaximumFieldLength) return UserDictionaryProblem.WordTooLong;
        if (!IsKana(reading)) return UserDictionaryProblem.ReadingIsNotKana;
        return UserDictionaryProblem.None;
    }

    /// <summary>What to tell the user about a refused entry.</summary>
    public static string Describe(UserDictionaryProblem problem) => problem switch
    {
        UserDictionaryProblem.EmptyReading => "読みを入力してください。",
        UserDictionaryProblem.EmptyWord => "単語を入力してください。",
        // Said this way on purpose: typing the word into the reading field is
        // the usual cause, and an entry with a kanji reading would be stored
        // successfully and then never convert.
        UserDictionaryProblem.ReadingIsNotKana =>
            "読みはひらがな・カタカナで入力してください(単語を読みの欄に入れていませんか?)。",
        UserDictionaryProblem.ReadingTooLong => $"読みが長すぎます({MaximumFieldLength}文字まで)。",
        UserDictionaryProblem.WordTooLong => $"単語が長すぎます({MaximumFieldLength}文字まで)。",
        _ => string.Empty,
    };

    /// <summary>What to tell the user when an edit did not happen.</summary>
    public static string Describe(UserDictionaryEdit outcome) => outcome switch
    {
        UserDictionaryEdit.Full => $"ユーザー辞書がいっぱいです({MaximumEntries:N0} 語まで)。",
        UserDictionaryEdit.NotFound =>
            "この単語は、開いているあいだに削除されたか変更されました。閉じて、もう一度選んでください。",
        _ => string.Empty,
    };

    /// <summary>
    /// What to tell the user about a failure to read or write, or null for an
    /// exception that is not one.
    /// </summary>
    public static string? Explain(Exception exception) => exception switch
    {
        // Thrown here, with a message written for the user.
        InvalidDataException or DictionaryExportException => exception.Message,
        UnauthorizedAccessException => "ファイルへのアクセスが許可されていません。",
        IOException => "ファイルを読み書きできませんでした。"
            + "ほかのアプリが使用中か、ディスクの空きが足りない可能性があります。",
        _ => null,
    };

    /// <summary>Hiragana, katakana, the長音 mark and the kana middle dot.</summary>
    /// <remarks>
    /// The converter looks entries up by their kana reading, so anything
    /// outside this cannot be reached by typing no matter what was meant.
    /// </remarks>
    public static bool IsKana(string text)
    {
        if (text.Length == 0) return false;
        foreach (var c in text)
        {
            var ok = c is >= 'ぁ' and <= 'ゖ'      // hiragana
                or >= 'ァ' and <= 'ヺ'             // katakana
                or 'ー'                                // ー
                or '・';                               // ・
            if (!ok) return false;
        }
        return true;
    }

    /// <summary>The reading in hiragana, whichever kana it was given in.</summary>
    /// <remarks>
    /// Half-width katakana first, because its voiced marks are separate
    /// characters (ｶﾞ) that only NFKC puts back together. ヷ and its three
    /// companions have no hiragana and stay as they are, which the format
    /// allows. Anything that is not kana is left for <see cref="Validate"/> to
    /// refuse.
    /// </remarks>
    public static string NormalizeReading(string reading)
    {
        // The spacing voiced marks decompose to a space and a mark under NFKC.
        var folded = FoldWidth(reading.Trim().Replace('゛', '\u3099').Replace('゜', '\u309A'));
        return ToHiragana(folded);
    }

    /// <summary>Entries whose reading or word contains the text.</summary>
    /// <remarks>
    /// Kana type, width and case are ignored: someone looking for a word does
    /// not remember which of those it was registered with.
    /// </remarks>
    public static IReadOnlyList<UserDictionaryEntry> Filter(
        IReadOnlyList<UserDictionaryEntry> entries, string query)
    {
        var wanted = FoldForSearch(query);
        if (wanted.Length == 0) return entries;
        return entries
            .Where(entry => FoldForSearch(entry.Reading).Contains(wanted, StringComparison.Ordinal)
                || FoldForSearch(entry.Word).Contains(wanted, StringComparison.Ordinal))
            .ToList();
    }

    private static string FoldForSearch(string text) =>
        ToHiragana(FoldWidth(text.Trim())).ToLowerInvariant();

    internal static string FoldWidth(string text)
    {
        try
        {
            return text.Normalize(NormalizationForm.FormKC);
        }
        catch (ArgumentException)
        {
            // Half a surrogate pair, which has no normal form.
            return text;
        }
    }

    private static string ToHiragana(string text) => string.Create(text.Length, text, (span, source) =>
    {
        for (var i = 0; i < span.Length; i++)
        {
            var c = source[i];
            span[i] = c is >= 'ァ' and <= 'ヶ' ? (char)(c - 0x60) : c;
        }
    });

    // ── Reading ─────────────────────────────────────────────────────────────

    /// <summary>Entries read from the file's contents, and the lines that could not be read.</summary>
    public static (IReadOnlyList<UserDictionaryEntry> Entries, IReadOnlyList<int> SkippedLines) Parse(string contents)
    {
        var document = UserDictionaryDocument.Parse(contents);
        return (document.Entries, document.SkippedLines);
    }

    /// <summary>Every character Swift's <c>Character.isNewline</c> accepts.</summary>
    /// <remarks>
    /// The engine splits on that property, so splitting on fewer here would make
    /// the two disagree about where a word ends.
    /// </remarks>
    private const string Newlines = "\n\v\f\r\u0085\u2028\u2029";

    /// <summary>Lines with the newline that ended each, so they can be put back.</summary>
    internal static IEnumerable<(string Text, string Ending)> SplitLines(string contents)
    {
        var start = 0;
        while (start < contents.Length)
        {
            var length = contents.AsSpan(start).IndexOfAny(Newlines);
            if (length < 0)
            {
                yield return (contents[start..], string.Empty);
                yield break;
            }

            var end = start + length;
            var next = contents.AsSpan(end).StartsWith("\r\n") ? end + 2 : end + 1;
            yield return (contents[start..end], contents[end..next]);
            start = next;
        }
    }

    /// <summary>
    /// Replaces the characters that would make the file read back as something
    /// else.
    /// </summary>
    /// <remarks>
    /// Replaced rather than escaped: an escaping scheme is one more thing a
    /// hand-editor has to know, and neither a tab nor a newline belongs in a
    /// reading or a word.
    /// </remarks>
    public static string Sanitize(string field)
    {
        var builder = new StringBuilder(field);
        builder.Replace('\t', ' ');
        foreach (var newline in Newlines) builder.Replace(newline, ' ');
        return builder.ToString().Trim();
    }
}

/// <summary>Reads and edits the dictionary file.</summary>
public interface IUserDictionaryStore
{
    /// <exception cref="InvalidDataException">The file is not text this format allows.</exception>
    UserDictionaryDocument Read();

    /// <summary>Applies a change to the file as it is now, not as it was last read.</summary>
    /// <remarks>
    /// The engine also writes this file, when a word is registered while typing
    /// (decision 0036), so a page that has been open for a while holds an old
    /// copy. <paramref name="change"/> may be called more than once and must
    /// only touch the document it is given.
    /// </remarks>
    /// <exception cref="InvalidDataException">The file is not text this format allows.</exception>
    T Edit<T>(Func<UserDictionaryDocument, T> change);
}

public sealed class FileUserDictionaryStore : IUserDictionaryStore
{
    private const int MaximumAttempts = 5;

    private readonly string _path;

    public FileUserDictionaryStore(string? path = null) => _path = path ?? UserDictionary.FilePath;

    public UserDictionaryDocument Read() => UserDictionaryDocument.Parse(Decode(ReadBytes()));

    /// <remarks>
    /// Replaced atomically. The engine re-reads this whenever its timestamp
    /// changes (decision 0036), so it can read at any moment. A partial write
    /// would parse — as a dictionary with the user's later words missing, which
    /// looks exactly like having lost them.
    /// </remarks>
    public T Edit<T>(Func<UserDictionaryDocument, T> change)
    {
        for (var attempt = 1; ; attempt++)
        {
            try
            {
                var before = ReadBytes();
                var document = UserDictionaryDocument.Parse(Decode(before));
                var result = change(document);

                // Untouched when there is nothing to say: a new timestamp makes
                // the engine reload.
                if (!document.IsChanged) return result;

                // No BOM: the engine reads this as plain UTF-8 and a BOM would
                // land in the first line, which is the version header.
                var after = new UTF8Encoding(false).GetBytes(document.ToString());
                AtomicFile.Write(_path, after, () =>
                {
                    // Narrows the race with the engine to the moment of the
                    // rename. Closing it would need a lock both sides take.
                    if (!ReadBytes().AsSpan().SequenceEqual(before))
                    {
                        throw new IOException("The user dictionary changed while it was being edited.");
                    }
                });
                return result;
            }
            catch (IOException) when (attempt < MaximumAttempts)
            {
                // Changed underneath, or open in the engine for a moment. Both
                // are cured by starting again from what is there now.
                Thread.Sleep(20 * attempt);
            }
        }
    }

    private byte[] ReadBytes()
    {
        try
        {
            return File.ReadAllBytes(_path);
        }
        catch (Exception e) when (e is FileNotFoundException or DirectoryNotFoundException)
        {
            return Array.Empty<byte>();
        }
    }

    /// <remarks>
    /// Strict, because this text is written back. Decoding a Shift_JIS file
    /// leniently would turn every word in it into U+FFFD and the next edit would
    /// save that. The engine cannot read such a file either.
    /// </remarks>
    private string Decode(byte[] bytes)
    {
        try
        {
            using var reader = new StreamReader(
                new MemoryStream(bytes),
                new UTF8Encoding(false, throwOnInvalidBytes: true),
                detectEncodingFromByteOrderMarks: true);
            return reader.ReadToEnd();
        }
        catch (DecoderFallbackException e)
        {
            throw new InvalidDataException(
                "ユーザー辞書のファイルが UTF-8 ではないため、単語を失わないように読み書きをやめました。"
                + "UTF-8 で保存し直すか、別の場所へ移してから「取り込む」で読み込んでください。\n"
                + _path,
                e);
        }
    }
}

/// <summary>Whole-file writes that either happen or do not.</summary>
internal static class AtomicFile
{
    /// <param name="beforeReplacing">Last chance to call it off, by throwing.</param>
    public static void Write(string path, byte[] contents, Action? beforeReplacing = null)
    {
        var directory = Path.GetDirectoryName(path);
        if (!string.IsNullOrEmpty(directory)) Directory.CreateDirectory(directory);

        // Unique, so that two copies of the settings app do not write through
        // each other's staging file.
        var temporary = $"{path}.{Guid.NewGuid():N}.tmp";
        try
        {
            using (var stream = new FileStream(temporary, FileMode.CreateNew, FileAccess.Write))
            {
                stream.Write(contents);
                // To the disk, not only to the cache: the rename can survive a
                // power cut that the data does not.
                stream.Flush(flushToDisk: true);
            }

            beforeReplacing?.Invoke();
            if (File.Exists(path)) File.Replace(temporary, path, destinationBackupFileName: null);
            else File.Move(temporary, path);
        }
        finally
        {
            try { File.Delete(temporary); }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
        }
    }
}
