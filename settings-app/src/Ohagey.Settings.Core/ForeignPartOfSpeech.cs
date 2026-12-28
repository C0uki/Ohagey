// Other IMEs' part-of-speech names, and what happens to each (decision 0036,
// addendum of 2026-12-28).
//
// The names come from Mozc's own sources, which Google Japanese Input is built
// from and which also list the ones Microsoft IME exports:
//   src/data/rules/user_pos.def, src/data/rules/third_party_pos_map.def
//
// Ohagey has eight parts of speech and none of them conjugates, so most of
// those names have no equivalent. The test for each was what the converter
// would do with the word, not which name looks closest:
//
//   - usable as written → registered as a noun or a symbol, and the user is told
//   - would be wrong    → not registered, and the user is told

namespace Ohagey.Settings.Core;

/// <summary>Why a part of speech cannot be carried over.</summary>
public enum UnsupportedPartOfSpeech
{
    /// <summary>
    /// Only the one form that was registered would convert: 「かく」→「書く」 but
    /// never 「かいた」, which looks like the import having half worked.
    /// </summary>
    Conjugates,

    /// <summary>
    /// Its part of speech is what stopped it appearing everywhere. 「さん」→「山」
    /// is a suffix for place names; as a noun it would turn up inside 「田中さん」.
    /// </summary>
    Affix,

    /// <summary>
    /// Registered so that it is never suggested. Adding it would do the exact
    /// opposite of what the user asked the other IME for.
    /// </summary>
    Suppression,

    /// <summary>Registered so that it is not a conversion candidate.</summary>
    SuggestionOnly,

    Unknown,
}

/// <param name="PartOfSpeech">What to register it as, or null when it must not be.</param>
/// <param name="IsExact">False when the user should be told it was changed.</param>
public readonly record struct PartOfSpeechMapping(
    PartOfSpeech? PartOfSpeech,
    bool IsExact,
    UnsupportedPartOfSpeech Problem);

public static class ForeignPartOfSpeech
{
    private static readonly Dictionary<string, PartOfSpeechMapping> Known = Build();

    public static PartOfSpeechMapping Map(string name)
    {
        var normalized = Normalize(name);

        // Not every export has the column, and Google's 品詞なし says the same.
        if (normalized.Length == 0) return Exact(PartOfSpeech.Noun);
        if (Known.TryGetValue(normalized, out var mapping)) return mapping;

        // Whole families, by the shape of the name: there are dozens of each and
        // the ones not listed here belong with their siblings, not with "unknown".
        if (ContainsAny(normalized, "接頭", "接尾", "助数詞", "助詞"))
        {
            return Refused(UnsupportedPartOfSpeech.Affix);
        }
        if (ContainsAny(normalized, "動詞", "形容詞", "五段", "四段", "一段", "二段", "変格", "音便")
            || normalized.EndsWith('行'))
        {
            return Refused(UnsupportedPartOfSpeech.Conjugates);
        }

        // Refused rather than made a noun: a name nobody recognises may well be
        // one that conjugates. This is the opposite of what an unknown name in
        // Ohagey's own file gets, where it means a newer Ohagey.
        return Refused(UnsupportedPartOfSpeech.Unknown);
    }

    /// <summary>
    /// Width is folded because Microsoft IME writes some names in half-width
    /// katakana, and Mozc appends a locale (「名詞:en」).
    /// </summary>
    private static string Normalize(string name) =>
        UserDictionary.FoldWidth(name).Split(':')[0].Trim();

    private static bool ContainsAny(string name, params string[] parts) =>
        parts.Any(part => name.Contains(part, StringComparison.Ordinal));

    private static PartOfSpeechMapping Exact(PartOfSpeech value) => new(value, true, default);

    private static PartOfSpeechMapping Refused(UnsupportedPartOfSpeech problem) => new(null, false, problem);

    private static Dictionary<string, PartOfSpeechMapping> Build()
    {
        var known = new Dictionary<string, PartOfSpeechMapping>(StringComparer.Ordinal);

        void Add(PartOfSpeechMapping mapping, params string[] names)
        {
            foreach (var name in names) known.Add(Normalize(name), mapping);
        }

        Add(Exact(PartOfSpeech.Noun), "名詞", "品詞なし");
        Add(Exact(PartOfSpeech.ProperNoun), "固有名詞");
        Add(Exact(PartOfSpeech.PersonName), "人名");
        Add(Exact(PartOfSpeech.Surname), "姓");
        Add(Exact(PartOfSpeech.GivenName), "名");
        Add(Exact(PartOfSpeech.Organization), "組織", "社名");
        Add(Exact(PartOfSpeech.PlaceName),
            "地名", "地名その他", "国", "県", "郡", "区", "市", "町", "村", "駅");
        Add(Exact(PartOfSpeech.Symbol), "記号");

        // Do not conjugate, or are stored as the stem that stands on its own
        // (形容動詞 is 「静か」, not 「静かだ」).
        Add(new(PartOfSpeech.Noun, false, default),
            "名詞サ変", "さ変名詞", "ざ変名詞",
            "名詞形動", "形動名詞", "さ変形動名詞", "さ変形動",
            "形容動詞", "形容動詞ﾉ", "形容動詞ﾀﾙ", "形容動詞ｶﾞﾙ",
            "副詞的名詞", "代名詞", "人称代名詞", "指示代名詞",
            "副詞", "副詞ﾆ", "副詞ﾅ", "副詞ﾀﾞ", "副詞ﾄ", "副詞ﾄさ変", "さ変副詞",
            "連体詞", "指示連体詞", "接続詞", "感動詞",
            "短縮よみ", "短縮語", "慣用句", "その他自立語",
            "数", "数詞", "数量", "アルファベット", "英字",
            "単漢字", "解析不能文字");
        Add(new(PartOfSpeech.ProperNoun, false, default), "物品");
        Add(new(PartOfSpeech.Organization, false, default), "建築物");
        // Mozc gives 独立語 and 顔文字 the same internal class as 記号.
        Add(new(PartOfSpeech.Symbol, false, default), "顔文字", "顔", "独立語", "句読点");

        Add(Refused(UnsupportedPartOfSpeech.Suppression), "抑制単語");
        Add(Refused(UnsupportedPartOfSpeech.SuggestionOnly), "サジェストのみ");
        return known;
    }
}
