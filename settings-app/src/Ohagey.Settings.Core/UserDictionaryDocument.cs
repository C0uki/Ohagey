// The dictionary file as something to edit rather than something to regenerate
// (decision 0036, addendum of 2026-12-28).
//
// The file is edited line by line and every line that is not being edited goes
// back exactly as it was: comments, blank lines, line endings, columns a later
// version may have added, and lines this build cannot read. The last of those
// matters most. A line that does not parse is usually a word someone mistyped,
// and rewriting the file from the entries that did parse would delete it the
// next time they registered anything else.

using System.Text;

namespace Ohagey.Settings.Core;

public enum UserDictionaryEdit
{
    Done,
    /// <summary>Already at <see cref="UserDictionary.MaximumEntries"/>.</summary>
    Full,
    /// <summary>The entry to change is no longer in the file.</summary>
    NotFound,
}

public sealed class UserDictionaryDocument
{
    private sealed record Line(string Text, string Ending, UserDictionaryEntry? Entry);

    private const string HeaderPrefix = "#!ohagey-userdict";

    private readonly List<Line> _lines;
    private readonly List<int> _skippedLines = new();
    private readonly List<UserDictionaryEntry> _entries = new();
    private readonly HashSet<string> _keys = new(StringComparer.Ordinal);
    private readonly HashSet<string> _normalizedKeys = new(StringComparer.Ordinal);

    private UserDictionaryDocument(List<Line> lines)
    {
        _lines = lines;
        Index();
    }

    /// <summary>The words the engine will use, in file order.</summary>
    /// <remarks>
    /// Stops at <see cref="UserDictionary.MaximumEntries"/> because the engine
    /// does. Lines past that are still kept in the file.
    /// </remarks>
    public IReadOnlyList<UserDictionaryEntry> Entries => _entries;

    /// <summary>One-based numbers of the lines that could not be read.</summary>
    public IReadOnlyList<int> SkippedLines => _skippedLines;

    public bool IsChanged { get; private set; }

    public bool IsFull => _keys.Count >= UserDictionary.MaximumEntries;

    // ── Reading ─────────────────────────────────────────────────────────────

    /// <remarks>
    /// Never throws and never gives up on the file. Losing one hand-edited line
    /// should not cost someone every word they ever registered.
    /// </remarks>
    public static UserDictionaryDocument Parse(string contents) => new(
        UserDictionary.SplitLines(contents)
            .Select(line => new Line(line.Text, line.Ending, ParseLine(line.Text)))
            .ToList());

    private static UserDictionaryEntry? ParseLine(string text)
    {
        var line = text.Trim();
        if (IsBlankOrComment(line)) return null;

        var fields = line.Split('\t');
        if (fields.Length < 2) return null;

        var entry = new UserDictionaryEntry(
            fields[0].Trim(),
            fields[1].Trim(),
            // Extra fields are a later format this build does not
            // understand; reading the ones it knows beats refusing the line.
            fields.Length > 2 ? PartsOfSpeech.FromKey(fields[2]) : PartsOfSpeech.Fallback);

        return UserDictionary.Validate(entry) == UserDictionaryProblem.None ? entry : null;
    }

    // The version header is one of these.
    private static bool IsBlankOrComment(string line) => line.Length == 0 || line.StartsWith('#');

    private void Index()
    {
        _skippedLines.Clear();
        _entries.Clear();
        _keys.Clear();
        _normalizedKeys.Clear();

        for (var i = 0; i < _lines.Count; i++)
        {
            if (_lines[i].Entry is { } entry) Register(entry);
            else if (!IsBlankOrComment(_lines[i].Text.Trim())) _skippedLines.Add(i + 1);
        }
    }

    private void Register(UserDictionaryEntry entry)
    {
        _normalizedKeys.Add(NormalizedKey(entry));

        // Keyed by reading *and* word: one reading with several words is
        // exactly what a user dictionary is for, so only an exact repeat
        // is a duplicate.
        if (!_keys.Add(Key(entry))) return;
        if (_entries.Count < UserDictionary.MaximumEntries) _entries.Add(entry);
    }

    private static string Key(UserDictionaryEntry entry) => $"{entry.Reading}\t{entry.Word}";

    /// <summary>The same word however its reading happens to be written.</summary>
    /// <remarks>
    /// The engine matches in katakana, so ラーメン and らーめん are one reading to
    /// it and both in the file would be the same candidate twice.
    /// </remarks>
    private static string NormalizedKey(UserDictionaryEntry entry) =>
        $"{UserDictionary.NormalizeReading(entry.Reading)}\t{entry.Word}";

    // ── Editing ─────────────────────────────────────────────────────────────

    public bool Contains(UserDictionaryEntry entry) => _normalizedKeys.Contains(NormalizedKey(entry));

    /// <summary>Adds a word, or corrects the part of speech of one that is there.</summary>
    /// <remarks>
    /// Replacing rather than appending: registering the same word again is how
    /// someone corrects its part of speech, and two entries differing only there
    /// would put two identical candidates in the list.
    /// </remarks>
    public UserDictionaryEdit Set(UserDictionaryEntry entry)
    {
        if (Contains(entry)) return ReplaceMatching(NormalizedKey(entry), entry);
        if (IsFull) return UserDictionaryEdit.Full;

        EnsureHeader();
        var newline = _lines[0].Ending;
        var text = string.Join('\t',
            UserDictionary.Sanitize(entry.Reading),
            UserDictionary.Sanitize(entry.Word),
            entry.PartOfSpeech.ToKey());
        _lines.Add(new Line(text, newline, entry));
        Register(entry);
        IsChanged = true;
        return UserDictionaryEdit.Done;
    }

    /// <summary>Rewrites an existing entry where it stands.</summary>
    /// <remarks>
    /// If the result is a word that is registered elsewhere in the file, the two
    /// become one.
    /// </remarks>
    public UserDictionaryEdit Replace(UserDictionaryEntry original, UserDictionaryEntry replacement)
    {
        if (!_keys.Contains(Key(original))) return UserDictionaryEdit.NotFound;
        if (original == replacement) return UserDictionaryEdit.Done;
        return ReplaceMatching(NormalizedKey(original), replacement);
    }

    private UserDictionaryEdit ReplaceMatching(string normalizedKey, UserDictionaryEntry replacement)
    {
        EnsureHeader();
        var replacementKey = NormalizedKey(replacement);
        var rewritten = false;

        for (var i = 0; i < _lines.Count; i++)
        {
            if (_lines[i].Entry is not { } entry) continue;
            var key = NormalizedKey(entry);
            if (key == normalizedKey && !rewritten)
            {
                _lines[i] = Rewrite(_lines[i], replacement);
                rewritten = true;
            }
            else if (key == normalizedKey || key == replacementKey)
            {
                _lines.RemoveAt(i--);
            }
        }

        Index();
        IsChanged = true;
        return UserDictionaryEdit.Done;
    }

    private static Line Rewrite(Line line, UserDictionaryEntry replacement)
    {
        var fields = line.Text.Trim().Split('\t').ToList();
        fields[0] = UserDictionary.Sanitize(replacement.Reading);
        fields[1] = UserDictionary.Sanitize(replacement.Word);
        if (fields.Count < 3)
        {
            fields.Add(replacement.PartOfSpeech.ToKey());
        }
        else if (line.Entry?.PartOfSpeech != replacement.PartOfSpeech)
        {
            // Only when it was actually changed: a name this build does not know
            // is shown as a noun, and correcting a typo in the reading should
            // not turn it into one.
            fields[2] = replacement.PartOfSpeech.ToKey();
        }
        return new Line(string.Join('\t', fields), line.Ending, replacement);
    }

    /// <summary>Removes entries, and says how many were there to remove.</summary>
    public int Remove(IEnumerable<UserDictionaryEntry> entries)
    {
        var keys = entries.Select(Key).ToHashSet(StringComparer.Ordinal);
        var removed = keys.Count(_keys.Contains);
        if (removed == 0) return 0;

        // Every line with the key, not the first: a repeat further down would
        // otherwise surface as the word coming back.
        _lines.RemoveAll(line => line.Entry is { } entry && keys.Contains(Key(entry)));
        Index();
        IsChanged = true;
        return removed;
    }

    private void EnsureHeader()
    {
        var newline = _lines.Count > 0 && _lines[0].Ending.Length > 0 ? _lines[0].Ending : "\n";

        // The last line of a hand-edited file often has no newline, and anything
        // appended would run into it.
        if (_lines.Count > 0 && _lines[^1].Ending.Length == 0)
        {
            _lines[^1] = _lines[^1] with { Ending = newline };
        }

        // A later version's header is left alone; this only fills in a missing one.
        if (_lines.Count > 0 && _lines[0].Text.StartsWith(HeaderPrefix, StringComparison.Ordinal)) return;

        _lines.Insert(0, new Line(UserDictionary.Header, newline, null));
        for (var i = 0; i < _skippedLines.Count; i++) _skippedLines[i]++;
    }

    /// <summary>The file's contents.</summary>
    public override string ToString()
    {
        var builder = new StringBuilder();
        foreach (var line in _lines) builder.Append(line.Text).Append(line.Ending);
        return builder.ToString();
    }
}
