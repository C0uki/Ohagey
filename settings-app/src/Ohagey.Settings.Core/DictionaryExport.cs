// Writing the dictionary out for keeping, or for another IME (decision 0036,
// addendum of 2026-12-28).

using System.Text;

namespace Ohagey.Settings.Core;

public enum DictionaryExportFormat
{
    /// <summary>The dictionary file itself, comments and all.</summary>
    Ohagey,

    /// <summary>
    /// Microsoft IME's text list, which Google Japanese Input recognises by its
    /// first line and reads as well.
    /// </summary>
    MicrosoftIme,
}

/// <summary>Carries a message meant for the user.</summary>
public sealed class DictionaryExportException(string message) : Exception(message);

public static class DictionaryExport
{
    public static byte[] Render(UserDictionaryDocument document, DictionaryExportFormat format) =>
        format == DictionaryExportFormat.Ohagey
            ? new UTF8Encoding(false).GetBytes(document.ToString())
            : RenderForMicrosoftIme(document.Entries);

    private static byte[] RenderForMicrosoftIme(IEnumerable<UserDictionaryEntry> entries)
    {
        var builder = new StringBuilder("!Microsoft IME Dictionary Tool\r\n");
        foreach (var entry in entries)
        {
            builder
                .Append(UserDictionary.NormalizeReading(entry.Reading)).Append('\t')
                .Append(entry.Word).Append('\t')
                .Append(MicrosoftImeName(entry.PartOfSpeech)).Append("\r\n");
        }
        return Encoding.Unicode.GetPreamble().Concat(Encoding.Unicode.GetBytes(builder.ToString())).ToArray();
    }

    /// <summary>Names that both Microsoft IME and Google Japanese Input know.</summary>
    /// <remarks>
    /// Mozc lists 組織 and 記号 as internal to Microsoft IME, not as something its
    /// users choose, so a file naming them might lose those words there. 独立語
    /// is on the public list, and comes back as 記号 on import.
    /// </remarks>
    private static string MicrosoftImeName(PartOfSpeech value) => value switch
    {
        PartOfSpeech.ProperNoun or PartOfSpeech.Organization => "固有名詞",
        PartOfSpeech.PersonName => "人名",
        PartOfSpeech.Surname => "姓",
        PartOfSpeech.GivenName => "名",
        PartOfSpeech.PlaceName => "地名その他",
        PartOfSpeech.Symbol => "独立語",
        _ => "名詞",
    };

    /// <param name="dictionaryPath">
    /// The live dictionary, which must not be the destination: in the other
    /// format it would be replaced by something the engine cannot read.
    /// </param>
    public static void Save(
        string path,
        UserDictionaryDocument document,
        DictionaryExportFormat format,
        string? dictionaryPath = null)
    {
        if (string.Equals(
                Path.GetFullPath(path),
                Path.GetFullPath(dictionaryPath ?? UserDictionary.FilePath),
                StringComparison.OrdinalIgnoreCase))
        {
            throw new DictionaryExportException("使用中のユーザー辞書そのものには書き出せません。別の場所を選んでください。");
        }

        AtomicFile.Write(path, Render(document, format));
    }
}
