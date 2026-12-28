// Importing from and exporting to other IMEs (decision 0036, addendum of
// 2026-12-28).
//
// Files go through the disk rather than through strings, because half of what
// can go wrong is the encoding.

using System.Text;
using Ohagey.Settings.Core;
using Xunit;

namespace Ohagey.Settings.Core.Tests;

public class DictionaryImportTests
{
    private const string MicrosoftImeHeader =
        "!Microsoft IME Dictionary Tool\r\n!Version:\r\n!Format:WORDLIST\r\n!DateTime:2026/12/28 10:00:00\r\n\r\n";

    private static readonly Encoding ShiftJis = CodePagesEncodingProvider.Instance.GetEncoding(932)!;

    private static DictionaryImportSource Load(byte[] bytes)
    {
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "export.txt");
        File.WriteAllBytes(path, bytes);
        return DictionaryImport.Load(path);
    }

    private static byte[] Encode(string text, Encoding encoding) =>
        encoding.GetPreamble().Concat(encoding.GetBytes(text)).ToArray();

    private static DictionaryImportReport Import(string text, UserDictionaryDocument? into = null)
    {
        var source = DictionaryImport.Parse(text);
        Assert.Equal(DictionaryFileProblem.None, source.Problem);
        return DictionaryImport.Merge(into ?? UserDictionaryDocument.Parse(string.Empty), source);
    }

    // ── Encodings ───────────────────────────────────────────────────────────

    public static TheoryData<string> Encodings => new() { "utf-16", "utf-16BE", "utf-8", "utf-8-bom", "932" };

    [Theory]
    [MemberData(nameof(Encodings))]
    public void ReadsEveryEncodingTheseFilesComeIn(string name)
    {
        var encoding = name switch
        {
            "932" => ShiftJis,
            "utf-8" => new UTF8Encoding(false),
            "utf-8-bom" => new UTF8Encoding(true),
            _ => Encoding.GetEncoding(name),
        };

        var source = Load(Encode(MicrosoftImeHeader + "ﾀﾅｶ\t田中\t姓\t\r\nそふと\tソフト\t名詞\tメモ\r\n", encoding));

        Assert.Equal(
            new[]
            {
                new UserDictionaryEntry("たなか", "田中", PartOfSpeech.Surname),
                new UserDictionaryEntry("そふと", "ソフト"),
            },
            source.Entries.Select(item => item.Entry));
        Assert.Empty(source.Skipped);
    }

    [Fact]
    public void OneDamagedLineDoesNotTurnAUtf8FileIntoShiftJis()
    {
        var bytes = Encoding.UTF8.GetBytes("あ\t亜\t名詞\t\nい\t").Concat(new byte[] { 0xE5, 0x09 })
            .Concat(Encoding.UTF8.GetBytes("名詞\t\nう\t宇\t名詞\t\n")).ToArray();

        var source = Load(bytes);

        Assert.Equal(new[] { "亜", "宇" }, source.Entries.Select(item => item.Entry.Word));
        var skipped = Assert.Single(source.Skipped);
        Assert.Equal((2, ImportSkipReason.Garbled), (skipped.Line, skipped.Reason));
    }

    // ── What is refused outright ────────────────────────────────────────────

    [Fact]
    public void RefusesWhatIsNotADictionary()
    {
        Assert.Equal(DictionaryFileProblem.NotText, Load(new byte[] { 1, 0, 0, 9, 0, 0 }).Problem);
        Assert.Equal(DictionaryFileProblem.NoWords, Load(Encoding.UTF8.GetBytes("ただの文章です。\n")).Problem);
        Assert.Equal(DictionaryFileProblem.NoWords, Load(Array.Empty<byte>()).Problem);
        Assert.Equal(
            DictionaryFileProblem.TooLarge, Load(new byte[DictionaryImport.MaximumFileSize + 1]).Problem);
        using var directory = new TemporaryDirectory();
        Assert.Equal(
            DictionaryFileProblem.Unreadable,
            DictionaryImport.Load(Path.Combine(directory.Path, "nothing-here.txt")).Problem);
    }

    [Fact]
    public void EveryProblemAndReasonHasSomethingToTellTheUser()
    {
        foreach (var problem in Enum.GetValues<DictionaryFileProblem>())
        {
            if (problem != DictionaryFileProblem.None) Assert.NotEmpty(DictionaryImport.Explain(problem));
        }
        foreach (var reason in Enum.GetValues<ImportSkipReason>())
        {
            Assert.NotEmpty(DictionaryImportReport.Describe(reason));
        }
    }

    // ── Comments ────────────────────────────────────────────────────────────

    [Fact]
    public void OnlyTheFormatsOwnMarkIsAComment()
    {
        // A reading may start with the other one, and that has to be reported
        // rather than passed over.
        var microsoft = Import(MicrosoftImeHeader + "#たぐ\t#タグ\t名詞\r\n");
        Assert.Equal(ImportSkipReason.ReadingIsNotKana, Assert.Single(microsoft.Skipped).Reason);

        // Google's export has no header, so this can be its first line.
        var google = Import("!\t！\t記号\t\nあ\t亜\t名詞\t\n# 注釈\n");
        Assert.Equal(ImportSkipReason.ReadingIsNotKana, Assert.Single(google.Skipped).Reason);
        Assert.Single(google.Added);
    }

    // ── Parts of speech ─────────────────────────────────────────────────────

    [Theory]
    [InlineData("名詞", PartOfSpeech.Noun)]
    [InlineData("品詞なし", PartOfSpeech.Noun)]
    [InlineData("", PartOfSpeech.Noun)]
    [InlineData("固有名詞", PartOfSpeech.ProperNoun)]
    [InlineData("人名", PartOfSpeech.PersonName)]
    [InlineData("姓", PartOfSpeech.Surname)]
    [InlineData("名", PartOfSpeech.GivenName)]
    [InlineData("組織", PartOfSpeech.Organization)]
    [InlineData("地名", PartOfSpeech.PlaceName)]
    [InlineData("地名その他", PartOfSpeech.PlaceName)]
    [InlineData("記号", PartOfSpeech.Symbol)]
    [InlineData("固有名詞:en", PartOfSpeech.ProperNoun)]
    public void EquivalentPartsOfSpeechCarryOver(string name, PartOfSpeech expected)
    {
        Assert.Equal(new PartOfSpeechMapping(expected, true, default), ForeignPartOfSpeech.Map(name));
    }

    [Theory]
    [InlineData("名詞サ変", PartOfSpeech.Noun)]
    [InlineData("さ変名詞", PartOfSpeech.Noun)]
    [InlineData("形容動詞", PartOfSpeech.Noun)]
    [InlineData("副詞ﾀﾞ", PartOfSpeech.Noun)]
    [InlineData("短縮よみ", PartOfSpeech.Noun)]
    [InlineData("顔文字", PartOfSpeech.Symbol)]
    [InlineData("独立語", PartOfSpeech.Symbol)]
    public void WordsUsableAsWrittenAreAddedAndSaidToBeChanged(string name, PartOfSpeech expected)
    {
        var report = Import($"よみ\t語\t{name}\n");

        Assert.Equal(expected, Assert.Single(report.Added).Entry.PartOfSpeech);
        Assert.Contains($"{name} → {expected.DisplayName()} 1 語", report.Summary);
    }

    [Theory]
    [InlineData("動詞カ行五段", ImportSkipReason.Conjugates)]
    [InlineData("か行五段", ImportSkipReason.Conjugates)]
    [InlineData("一段動詞", ImportSkipReason.Conjugates)]
    [InlineData("動詞サ変", ImportSkipReason.Conjugates)]
    [InlineData("ら行変格", ImportSkipReason.Conjugates)]
    [InlineData("あわ行", ImportSkipReason.Conjugates)]
    [InlineData("形容詞", ImportSkipReason.Conjugates)]
    [InlineData("形容詞ｶﾞﾙ", ImportSkipReason.Conjugates)]
    [InlineData("接頭語", ImportSkipReason.Affix)]
    [InlineData("接尾地名", ImportSkipReason.Affix)]
    [InlineData("助数詞", ImportSkipReason.Affix)]
    [InlineData("終助詞", ImportSkipReason.Affix)]
    [InlineData("抑制単語", ImportSkipReason.Suppression)]
    [InlineData("サジェストのみ", ImportSkipReason.SuggestionOnly)]
    [InlineData("ｻｼﾞｪｽﾄのみ", ImportSkipReason.SuggestionOnly)]
    [InlineData("なにか", ImportSkipReason.UnknownPartOfSpeech)]
    public void WordsThatWouldBeWrongAreNotAdded(string name, ImportSkipReason reason)
    {
        var report = Import($"よみ\t語\t{name}\n");

        Assert.Empty(report.Added);
        Assert.Equal(reason, Assert.Single(report.Skipped).Reason);
        Assert.Contains(DictionaryImportReport.Describe(reason), report.Summary);
        Assert.Contains($"1 行目: よみ → 語({name})", report.Details);
    }

    // Every name in Mozc's user_pos.def at 83e3c2bc.
    [Fact]
    public void EveryNameGoogleWritesIsRecognised()
    {
        var names = ("品詞なし 名詞 短縮よみ サジェストのみ 固有名詞 人名 姓 名 組織 地名 名詞サ変 名詞形動 数 "
            + "アルファベット 記号 顔文字 副詞 連体詞 接続詞 感動詞 接頭語 助数詞 接尾一般 接尾人名 接尾地名 "
            + "動詞ワ行五段 動詞カ行五段 動詞サ行五段 動詞タ行五段 動詞ナ行五段 動詞マ行五段 動詞ラ行五段 "
            + "動詞ガ行五段 動詞バ行五段 動詞ハ行四段 動詞一段 動詞カ変 動詞サ変 動詞ザ変 動詞ラ変 形容詞 "
            + "終助詞 句読点 独立語 抑制単語").Split(' ');

        Assert.All(names, name =>
        {
            var mapping = ForeignPartOfSpeech.Map(name);
            Assert.True(mapping.PartOfSpeech is not null || mapping.Problem != UnsupportedPartOfSpeech.Unknown, name);
        });
    }

    // ── Merging ─────────────────────────────────────────────────────────────

    [Fact]
    public void ImportingTwiceAddsNothingTheSecondTime()
    {
        const string file = "ﾗｰﾒﾝ\t拉麺\t名詞サ変\t\nらーめん\t拉麺\t名詞\t\nかく\t書く\t動詞カ行五段\t\nあ\t亜\t名詞\t\n";
        var document = UserDictionaryDocument.Parse(string.Empty);

        var first = Import(file, document);
        Assert.Equal((2, 1, 1), (first.Added.Count, first.AlreadyPresent, first.Skipped.Count));

        var reread = UserDictionaryDocument.Parse(document.ToString());
        var second = Import(file, reread);
        Assert.Equal((0, 3, 1), (second.Added.Count, second.AlreadyPresent, second.Skipped.Count));
        Assert.False(reread.IsChanged);
    }

    [Fact]
    public void AWordTheUserHasKeepsItsPartOfSpeechAndReading()
    {
        var document = UserDictionaryDocument.Parse("タナカ\t田中\tsurname\n");

        var report = Import("たなか\t田中\t名詞\n", document);

        Assert.Equal(1, report.AlreadyPresent);
        Assert.Equal("タナカ\t田中\tsurname\n", document.ToString());
    }

    [Fact]
    public void BadLinesCostOnlyThemselvesAndAreNumbered()
    {
        var report = Import(
            $"あ\t亜\t名詞\nタブの無い行\n漢字\t語\t名詞\n\tだけ\t名詞\nよみ\t\t名詞\nなが\t{new string('長', 101)}\t名詞\nい\t井\t名詞\n");

        Assert.Equal(new[] { "亜", "井" }, report.Added.Select(item => item.Entry.Word));
        Assert.Equal(
            new[]
            {
                (2, ImportSkipReason.NotAnEntry),
                (3, ImportSkipReason.ReadingIsNotKana),
                (4, ImportSkipReason.EmptyReading),
                (5, ImportSkipReason.EmptyWord),
                (6, ImportSkipReason.TooLong),
            },
            report.Skipped.Select(line => (line.Line, line.Reason)));
        Assert.StartsWith("追加 2 語 / 登録済み 0 語 / 取り込まなかった行 5 行", report.Summary);
    }

    [Fact]
    public void StopsAtTheLimitAndSaysWhichDidNotFit()
    {
        var document = UserDictionaryDocument.Parse(
            string.Concat(Enumerable.Range(1, UserDictionary.MaximumEntries - 1).Select(i => $"よみ\t語{i}\n")));

        var report = Import("あ\t亜\t名詞\nい\t井\t名詞\nよみ\t語1\t名詞\n", document);

        Assert.Equal((1, 1), (report.Added.Count, report.AlreadyPresent));
        Assert.Equal(ImportSkipReason.DictionaryFull, Assert.Single(report.Skipped).Reason);
        Assert.Equal(UserDictionary.MaximumEntries, document.Entries.Count);
    }

    [Fact]
    public void AVeryLongListOfSkippedLinesIsCutShortAndSaysSo()
    {
        var report = Import(string.Concat(
            Enumerable.Repeat("かく\t書く\t動詞カ行五段\n", DictionaryImportReport.MaximumDetails + 2)));

        Assert.Equal(DictionaryImportReport.MaximumDetails + 2, report.Skipped.Count);
        Assert.EndsWith("\nほか 2 行", report.Details);
    }

    // ── Ohagey's own format, and exporting ──────────────────────────────────

    private const string Dictionary =
        "#!ohagey-userdict 1\n# 控え\nラーメン\t拉麺\tnoun\nおはぎー\tOhagey\tpropernoun\nたなか\t田中\tsurname\n"
        + "たろう\t太郎\tgivenname\nたなかたろう\t田中太郎\tpersonname\nかいしゃ\tおはぎ社\torganization\n"
        + "きょうと\t京都\tplacename\nほし\t☆\tsymbol\nこわれた行\n";

    private static byte[] Save(DictionaryExportFormat format)
    {
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "out.txt");
        // The picker creates the file before the app writes to it.
        File.WriteAllText(path, string.Empty);
        DictionaryExport.Save(
            path, UserDictionaryDocument.Parse(Dictionary), format, Path.Combine(directory.Path, "userdict.tsv"));
        Assert.Single(Directory.GetFiles(directory.Path));
        return File.ReadAllBytes(path);
    }

    [Fact]
    public void OhageysOwnExportIsACompleteCopy()
    {
        Assert.Equal(Encoding.UTF8.GetBytes(Dictionary), Save(DictionaryExportFormat.Ohagey));
    }

    [Fact]
    public void OhageysOwnExportComesBackWithEveryPartOfSpeech()
    {
        var source = Load(Save(DictionaryExportFormat.Ohagey));

        Assert.All(source.Entries, item => Assert.Null(item.ChangedFrom));
        Assert.Equal(
            UserDictionaryDocument.Parse(Dictionary).Entries.Select(entry => entry.PartOfSpeech),
            source.Entries.Select(item => item.Entry.PartOfSpeech));
    }

    [Fact]
    public void AnUnknownNameInOhageysOwnFormatIsANewerOhagey()
    {
        // The word is kept, as it is when the dictionary itself is read.
        var report = Import("#!ohagey-userdict 1\nよみ\t語\tinterjection\n");

        Assert.Equal(PartOfSpeech.Noun, Assert.Single(report.Added).Entry.PartOfSpeech);
        Assert.Contains("interjection → 名詞", report.Summary);
    }

    [Fact]
    public void TheOtherFormatIsWhatMicrosoftImeAndMozcExpect()
    {
        var bytes = Save(DictionaryExportFormat.MicrosoftIme);

        Assert.Equal(new byte[] { 0xFF, 0xFE }, bytes.Take(2));
        Assert.Equal(
            "!Microsoft IME Dictionary Tool\r\nらーめん\t拉麺\t名詞\r\nおはぎー\tOhagey\t固有名詞\r\nたなか\t田中\t姓\r\n"
            + "たろう\t太郎\t名\r\nたなかたろう\t田中太郎\t人名\r\nかいしゃ\tおはぎ社\t固有名詞\r\n"
            + "きょうと\t京都\t地名その他\r\nほし\t☆\t独立語\r\n",
            Encoding.Unicode.GetString(bytes, 2, bytes.Length - 2));
    }

    [Fact]
    public void TheOtherFormatImportsBackIntoTheSameDictionaryAsNothingNew()
    {
        var document = UserDictionaryDocument.Parse(Dictionary);

        var report = DictionaryImport.Merge(document, Load(Save(DictionaryExportFormat.MicrosoftIme)));

        Assert.Equal((0, 8, 0), (report.Added.Count, report.AlreadyPresent, report.Skipped.Count));
        Assert.False(document.IsChanged);
    }

    [Fact]
    public void RefusesToExportOverTheDictionaryItself()
    {
        using var directory = new TemporaryDirectory();
        var path = Path.Combine(directory.Path, "userdict.tsv");
        File.WriteAllText(path, Dictionary);

        Assert.Throws<DictionaryExportException>(() => DictionaryExport.Save(
            path.ToUpperInvariant(),
            UserDictionaryDocument.Parse(Dictionary),
            DictionaryExportFormat.MicrosoftIme,
            path));
        Assert.Equal(Dictionary, File.ReadAllText(path));
    }
}
