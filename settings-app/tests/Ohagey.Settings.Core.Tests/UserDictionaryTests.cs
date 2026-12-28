// The user dictionary as the settings app handles it (decision 0036).
//
// The same behaviour the engine's tests pin, checked from the writing side.
// The rule under all of it: a line that does not parse costs one word, never
// the file — this holds words someone may have typed in over years.

using System.Text;
using Ohagey.Settings.Core;
using Xunit;

namespace Ohagey.Settings.Core.Tests;

public class UserDictionaryTests
{
    // ── Validation ──────────────────────────────────────────────────────────

    [Fact]
    public void AcceptsAnOrdinaryEntry()
    {
        var entry = new UserDictionaryEntry("おはぎー", "Ohagey", PartOfSpeech.ProperNoun);
        Assert.Equal(UserDictionaryProblem.None, UserDictionary.Validate(entry));
    }

    [Theory]
    [InlineData("御萩")]
    [InlineData("ohagey")]
    [InlineData("お萩ー")]
    [InlineData("123")]
    public void RefusesAReadingThatIsNotKana(string reading)
    {
        // The common mistake: typing the word into the reading field. Lookup is
        // by kana, so such an entry would be stored happily and never match.
        Assert.Equal(
            UserDictionaryProblem.ReadingIsNotKana,
            UserDictionary.Validate(new UserDictionaryEntry(reading, "語")));
    }

    [Theory]
    [InlineData("ひらがな")]
    [InlineData("カタカナ")]
    [InlineData("らーめん")]
    [InlineData("ラーメン")]
    [InlineData("ぁぃぅぇぉ")]
    [InlineData("ヴ")]
    [InlineData("ア・イ")]
    public void AcceptsEveryFormOfKanaAReadingCanContain(string reading)
    {
        Assert.Equal(
            UserDictionaryProblem.None,
            UserDictionary.Validate(new UserDictionaryEntry(reading, "語")));
    }

    [Fact]
    public void RefusesEmptyFields()
    {
        Assert.Equal(
            UserDictionaryProblem.EmptyReading,
            UserDictionary.Validate(new UserDictionaryEntry("  ", "語")));
        Assert.Equal(
            UserDictionaryProblem.EmptyWord,
            UserDictionary.Validate(new UserDictionaryEntry("よみ", "  ")));
    }

    [Fact]
    public void EveryProblemHasSomethingToTellTheUser()
    {
        foreach (UserDictionaryProblem problem in Enum.GetValues<UserDictionaryProblem>())
        {
            if (problem == UserDictionaryProblem.None) continue;
            Assert.NotEmpty(UserDictionary.Describe(problem));
        }
        Assert.NotEmpty(UserDictionary.Describe(UserDictionaryEdit.Full));
        Assert.NotEmpty(UserDictionary.Describe(UserDictionaryEdit.NotFound));
        // What the page tests for to know that the edit went through.
        Assert.Empty(UserDictionary.Describe(UserDictionaryEdit.Done));
        Assert.Null(UserDictionary.Explain(new InvalidOperationException()));
    }

    // ── Parsing ─────────────────────────────────────────────────────────────

    [Fact]
    public void ParsesEntries()
    {
        var (entries, skipped) = UserDictionary.Parse(
            $"{UserDictionary.Header}\nおはぎー\tOhagey\tpropernoun\nたなか\t田中\tsurname\n");

        Assert.Empty(skipped);
        Assert.Equal(
            new[]
            {
                new UserDictionaryEntry("おはぎー", "Ohagey", PartOfSpeech.ProperNoun),
                new UserDictionaryEntry("たなか", "田中", PartOfSpeech.Surname),
            },
            entries);
    }

    [Fact]
    public void ABadLineCostsOneWordAndNoMore()
    {
        var (entries, skipped) = UserDictionary.Parse(
            $"{UserDictionary.Header}\nよみいち\t語一\nthis line has no tab\n御萩\t語二\nよみさん\t語三\n");

        Assert.Equal(new[] { "語一", "語三" }, entries.Select(e => e.Word));
        Assert.Equal(new[] { 3, 4 }, skipped);
    }

    [Fact]
    public void AnUnknownPartOfSpeechFallsBackAndKeepsTheWord()
    {
        var (entries, skipped) = UserDictionary.Parse("よみ\t語\tinterjection\n");

        Assert.Empty(skipped);
        Assert.Equal(PartsOfSpeech.Fallback, entries.Single().PartOfSpeech);
    }

    [Fact]
    public void ExtraFieldsAreIgnoredRatherThanFatal()
    {
        var (entries, skipped) = UserDictionary.Parse("よみ\t語\tnoun\tsomething\telse\n");

        Assert.Empty(skipped);
        Assert.Equal("語", entries.Single().Word);
    }

    [Fact]
    public void HandlesWindowsLineEndings()
    {
        var (entries, skipped) = UserDictionary.Parse(
            $"{UserDictionary.Header}\r\nよみ\t語\r\nよみに\t語二\r\n");

        Assert.Empty(skipped);
        Assert.Equal(2, entries.Count);
    }

    [Fact]
    public void DuplicatesAreCollapsedButOneReadingMayHaveSeveralWords()
    {
        Assert.Single(UserDictionary.Parse("よみ\t語\nよみ\t語\n").Entries);
        Assert.Equal(2, UserDictionary.Parse("よみ\t語一\nよみ\t語二\n").Entries.Count);
    }

    // ── Writing ─────────────────────────────────────────────────────────────

    [Fact]
    public void WhatIsAddedParsesBack()
    {
        var entries = new[]
        {
            new UserDictionaryEntry("おはぎー", "Ohagey", PartOfSpeech.ProperNoun),
            new UserDictionaryEntry("たなか", "田中", PartOfSpeech.Surname),
        };
        var document = UserDictionaryDocument.Parse(string.Empty);
        foreach (var entry in entries) document.Set(entry);

        Assert.Equal(
            $"{UserDictionary.Header}\nおはぎー\tOhagey\tpropernoun\nたなか\t田中\tsurname\n",
            document.ToString());
        Assert.Equal(entries, UserDictionary.Parse(document.ToString()).Entries);
    }

    [Theory]
    [InlineData("語\t二\n三")]
    // The engine splits on these too, so they would end the line for it.
    [InlineData("語\u2028二\u0085三")]
    [InlineData("語\v二\f三")]
    public void SeparatorsInAFieldCannotCorruptTheFile(string word)
    {
        var document = UserDictionaryDocument.Parse(string.Empty);
        document.Set(new UserDictionaryEntry("よみ", word));

        var (parsed, skipped) = UserDictionary.Parse(document.ToString());

        Assert.Empty(skipped);
        Assert.Equal("語 二 三", parsed.Single().Word);
    }

    // ── Editing without disturbing the rest ─────────────────────────────────

    private const string HandEdited =
        "#!ohagey-userdict 1\r\n# 仕事\r\n\r\nたなか\t田中\tsurname\tメモ\r\nこわれた行\r\n"
        + "よみ\t語\tinterjection\r\nさいご\t最後";

    [Fact]
    public void UntouchedTextComesBackByteForByte()
    {
        Assert.Equal(HandEdited, UserDictionaryDocument.Parse(HandEdited).ToString());
    }

    [Fact]
    public void AddingKeepsCommentsBrokenLinesAndLineEndings()
    {
        var document = UserDictionaryDocument.Parse(HandEdited);

        Assert.Equal(UserDictionaryEdit.Done, document.Set(new UserDictionaryEntry("いち", "一")));

        Assert.Equal(HandEdited + "\r\nいち\t一\tnoun\r\n", document.ToString());
    }

    [Fact]
    public void EditingChangesOnlyThatLineAndOnlyWhatWasEdited()
    {
        var document = UserDictionaryDocument.Parse(HandEdited);

        document.Replace(
            new UserDictionaryEntry("たなか", "田中", PartOfSpeech.Surname),
            new UserDictionaryEntry("たなか", "田仲", PartOfSpeech.Surname));
        // "interjection" is shown as a noun. Fixing the word must not make it one.
        document.Replace(new UserDictionaryEntry("よみ", "語"), new UserDictionaryEntry("よみ", "言葉"));

        Assert.Equal(
            HandEdited
                .Replace("たなか\t田中\tsurname\tメモ", "たなか\t田仲\tsurname\tメモ")
                .Replace("よみ\t語\tinterjection", "よみ\t言葉\tinterjection")
                + "\r\n",
            document.ToString());
    }

    [Fact]
    public void ChangingThePartOfSpeechIsWritten()
    {
        var document = UserDictionaryDocument.Parse("よみ\t語\n");
        document.Replace(
            new UserDictionaryEntry("よみ", "語"),
            new UserDictionaryEntry("よみ", "語", PartOfSpeech.Symbol));

        Assert.Equal($"{UserDictionary.Header}\nよみ\t語\tsymbol\n", document.ToString());
    }

    [Fact]
    public void EditingIntoAWordThatExistsLeavesOne()
    {
        var document = UserDictionaryDocument.Parse("あ\t一\nい\t二\nう\t三\n");

        document.Replace(new UserDictionaryEntry("う", "三"), new UserDictionaryEntry("あ", "一", PartOfSpeech.Symbol));

        Assert.Equal(
            new[] { new UserDictionaryEntry("い", "二"), new UserDictionaryEntry("あ", "一", PartOfSpeech.Symbol) },
            document.Entries);
    }

    [Fact]
    public void EditingAWordThatHasGoneSaysSo()
    {
        var document = UserDictionaryDocument.Parse("あ\t一\n");

        Assert.Equal(
            UserDictionaryEdit.NotFound,
            document.Replace(new UserDictionaryEntry("い", "二"), new UserDictionaryEntry("い", "弐")));
        Assert.False(document.IsChanged);
    }

    [Fact]
    public void SettingAnExistingWordCorrectsItWhicheverKanaItWasIn()
    {
        var document = UserDictionaryDocument.Parse("ラーメン\t拉麺\tnoun\nよみ\t語\n");

        document.Set(new UserDictionaryEntry("らーめん", "拉麺", PartOfSpeech.ProperNoun));

        Assert.Equal(2, document.Entries.Count);
        Assert.Equal(new UserDictionaryEntry("らーめん", "拉麺", PartOfSpeech.ProperNoun), document.Entries[0]);
    }

    [Fact]
    public void RemovesSeveralAndEveryRepeatOfEach()
    {
        var document = UserDictionaryDocument.Parse("# 控え\nあ\t一\nい\t二\nこわれた行\nあ\t一\nう\t三\n");

        var removed = document.Remove(new[]
        {
            new UserDictionaryEntry("あ", "一"),
            new UserDictionaryEntry("う", "三"),
            new UserDictionaryEntry("ない", "無"),
        });

        Assert.Equal(2, removed);
        Assert.Equal("# 控え\nい\t二\nこわれた行\n", document.ToString());
    }

    [Fact]
    public void AFullDictionaryRefusesNewWordsButKeepsWhatIsPastTheLimit()
    {
        var text = string.Concat(Enumerable.Range(0, UserDictionary.MaximumEntries + 5).Select(i => $"よみ\t語{i}\n"));
        var document = UserDictionaryDocument.Parse(text);

        Assert.Equal(UserDictionary.MaximumEntries, document.Entries.Count);
        Assert.Equal(UserDictionaryEdit.Full, document.Set(new UserDictionaryEntry("い", "二")));
        document.Remove(new[] { new UserDictionaryEntry("よみ", "語0") });
        Assert.EndsWith($"語{UserDictionary.MaximumEntries + 4}\n", document.ToString());
    }

    // ── Readings and searching ──────────────────────────────────────────────

    [Theory]
    [InlineData("ラーメン", "らーめん")]
    [InlineData("ｶﾞｷﾞｸﾞﾊﾟｰ", "がぎぐぱー")]
    [InlineData("か゛", "が")]
    [InlineData("ヴァヵヶ", "ゔぁゕゖ")]
    [InlineData(" ア･イ ", "あ・い")]
    [InlineData("ヷ", "ヷ")]
    [InlineData("漢字", "漢字")]
    public void ReadingsBecomeHiragana(string reading, string expected)
    {
        Assert.Equal(expected, UserDictionary.NormalizeReading(reading));
    }

    [Theory]
    [InlineData("", 3)]
    [InlineData("  ", 3)]
    [InlineData("ｵﾊｷﾞ", 1)]
    [InlineData("ＯＨＡ", 1)]
    [InlineData("田", 2)]
    [InlineData("なか", 1)]
    [InlineData("無い", 0)]
    public void FiltersByReadingOrWord(string query, int expected)
    {
        var entries = new[]
        {
            new UserDictionaryEntry("おはぎー", "Ohagey"),
            new UserDictionaryEntry("タナカ", "田中"),
            new UserDictionaryEntry("やまだ", "山田"),
        };

        Assert.Equal(expected, UserDictionary.Filter(entries, query).Count);
    }

    // ── The file ────────────────────────────────────────────────────────────

    [Fact]
    public void WritesAndReadsBackThroughTheFile()
    {
        using var directory = new TemporaryDirectory();
        var store = new FileUserDictionaryStore(Path.Combine(directory.Path, "new", "userdict.tsv"));
        var entry = new UserDictionaryEntry("おはぎー", "Ohagey", PartOfSpeech.ProperNoun);

        store.Edit(document => document.Set(entry));

        Assert.Equal(new[] { entry }, store.Read().Entries);
    }

    [Fact]
    public void AMissingFileReadsAsEmptyRatherThanThrowing()
    {
        using var directory = new TemporaryDirectory();
        var store = new FileUserDictionaryStore(Path.Combine(directory.Path, "nothing-here.tsv"));

        Assert.Empty(store.Read().Entries);
    }

    [Fact]
    public void AnEditStartsFromWhatIsInTheFileNow()
    {
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "userdict.tsv");
        var store = new FileUserDictionaryStore(path);
        store.Edit(document => document.Set(new UserDictionaryEntry("いち", "一")));
        store.Read();

        // The engine, registering a word typed in another application.
        File.AppendAllText(path, "に\t二\tnoun\n");
        store.Edit(document => document.Set(new UserDictionaryEntry("さん", "三")));

        Assert.Equal(new[] { "一", "二", "三" }, store.Read().Entries.Select(e => e.Word));
        Assert.Equal(new[] { path }, Directory.GetFiles(directory.Path));
    }

    [Fact]
    public void AWriteLandingDuringAnEditIsNotLost()
    {
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "userdict.tsv");
        var store = new FileUserDictionaryStore(path);
        var calls = 0;

        store.Edit(document =>
        {
            if (calls++ == 0) File.AppendAllText(path, "に\t二\tnoun\n");
            return document.Set(new UserDictionaryEntry("いち", "一"));
        });

        Assert.Equal(2, calls);
        Assert.Equal(new[] { "二", "一" }, store.Read().Entries.Select(e => e.Word));
        Assert.Equal(new[] { path }, Directory.GetFiles(directory.Path));
    }

    [Fact]
    public void AnEditThatChangesNothingDoesNotTouchTheFile()
    {
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "userdict.tsv");
        var store = new FileUserDictionaryStore(path);
        store.Edit(document => document.Set(new UserDictionaryEntry("いち", "一")));
        var stamp = new DateTime(2020, 1, 1, 0, 0, 0, DateTimeKind.Utc);
        File.SetLastWriteTimeUtc(path, stamp);

        store.Edit(document => document.Remove(new[] { new UserDictionaryEntry("ない", "無") }));

        Assert.Equal(stamp, File.GetLastWriteTimeUtc(path));
    }

    [Fact]
    public void AFileThatIsNotUtf8IsRefusedRatherThanDestroyed()
    {
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "userdict.tsv");
        // あ, tab, 亜 in Shift_JIS.
        var bytes = new byte[] { 0x82, 0xA0, 0x09, 0x88, 0x9F, 0x0A };
        File.WriteAllBytes(path, bytes);
        var store = new FileUserDictionaryStore(path);

        Assert.Throws<InvalidDataException>(() => store.Read());
        Assert.Throws<InvalidDataException>(
            () => store.Edit(document => document.Set(new UserDictionaryEntry("いち", "一"))));
        Assert.Equal(bytes, File.ReadAllBytes(path));
    }

    [Fact]
    public void TheFileHasNoByteOrderMark()
    {
        // A BOM would land at the start of the version header, and the engine
        // reads this as plain UTF-8.
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "userdict.tsv");
        File.WriteAllText(path, "あ\t一\n", new UTF8Encoding(true));
        new FileUserDictionaryStore(path).Edit(document => document.Set(new UserDictionaryEntry("よみ", "語")));

        Assert.Equal(Encoding.UTF8.GetBytes(UserDictionary.Header), File.ReadAllBytes(path).Take(UserDictionary.Header.Length));
    }
}

internal sealed class TemporaryDirectory : IDisposable
{
    public string Path { get; }

    public TemporaryDirectory()
    {
        Path = System.IO.Path.Combine(System.IO.Path.GetTempPath(), "ohagey-tests-" + Guid.NewGuid().ToString("N"));
        Directory.CreateDirectory(Path);
    }

    public void Dispose()
    {
        try { Directory.Delete(Path, recursive: true); } catch (Exception) { }
    }
}
