using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Automation;
using Microsoft.UI.Xaml.Controls;
using Ohagey.Settings.Core;
using Windows.Storage.Pickers;
using WinRT.Interop;

namespace Ohagey.Settings.Pages;

public sealed partial class LearningPage : Page
{
    private readonly ISettingsStore _store = new RegistrySettingsStore();
    private bool _loading;

    public LearningPage()
    {
        InitializeComponent();
        Load();
    }

    private void Load()
    {
        _loading = true;
        var settings = _store.Read();
        LearningSwitch.IsOn = settings.LearningEnabled;
        PersonalizationSwitch.IsOn = settings.PersonalizationEnabled;
        FillAlpha(settings.PersonalizationAlphaPercent);
        _loading = false;

        ApplyDependency(settings);
        RefreshEraseSummary();
        RefreshImportSummary();
    }

    /// <summary>
    /// Personalisation keeps a plain-text record of committed phrases, so it
    /// cannot outlive the consent that learning stands for (decision 0025).
    /// The engine enforces this too; showing it here keeps the UI from
    /// offering a combination that will not happen.
    /// </summary>
    private void ApplyDependency(EngineSettings settings)
    {
        PersonalizationSwitch.IsEnabled = settings.LearningEnabled;
        AlphaChoice.IsEnabled = settings.PersonalizationActive;
        PersonalizationNote.Visibility = settings.LearningEnabled
            ? Visibility.Collapsed
            : Visibility.Visible;
        // Only while personalisation is actually on. With the switch off the
        // choice is disabled and its value means nothing, so the notice would
        // be answering a question nobody asked.
        AlphaZeroNotice.IsOpen =
            settings.PersonalizationActive && settings.PersonalizationAlphaPercent == 0;
        ShowBaseModelStatus(settings);
    }

    /// <summary>
    /// Says whether the base language model personalisation needs is actually
    /// installed (decision 0034).
    /// </summary>
    /// <remarks>
    /// Re-read on every change rather than once, because the message depends on
    /// the switch: with personalisation off this is a note, and with it on and
    /// the model missing it is the reason nothing is happening.
    ///
    /// This is the failure this project has walked into twice — the absence is
    /// invisible at the point where the effect is expected, so it reads as the
    /// feature not working rather than as a missing file.
    /// </remarks>
    private void ShowBaseModelStatus(EngineSettings settings)
    {
        var wanted = settings.PersonalizationActive;
        var warn = wanted && !ModelState.IsBaseLanguageModelInstalled;
        var message = ModelState.DescribeBaseLanguageModel(wanted);

        BaseModelStatus.Text = message;
        BaseModelCard.Visibility = warn ? Visibility.Collapsed : Visibility.Visible;
        BaseModelNotice.Message = message;
        BaseModelNotice.IsOpen = warn;
    }

    /// <summary>The three settings anyone has measured (decision 0034).</summary>
    /// <remarks>
    /// The same three azooKey-Desktop offers. 100 is the default and the one
    /// shown to promote a committed phrase without costing the evaluation set;
    /// 50 was measured as breaking little and promoting nothing; 150 is the
    /// upper end the schema allows.
    /// </remarks>
    private static readonly int[] AlphaChoices = { 50, 100, 150 };

    /// <summary>Offers the three, plus whatever is actually stored.</summary>
    /// <remarks>
    /// A value outside the three — 0, or anything hand-edited — gets a row of
    /// its own rather than being rounded to the nearest choice. Rounding would
    /// write a different setting than the user chose, on a page they only
    /// opened to look at, and it would do it silently at the next update. That
    /// is the failure decision 0035 exists to prevent, and it is why the
    /// schema still accepts the whole 0-150 range: the range is the contract,
    /// and these three are only what the UI recommends.
    ///
    /// Zero in particular has to survive: it stops the ranking being touched
    /// while personalisation stays on, which is a state someone can have
    /// deliberately reached — and AlphaZeroNotice exists to say that it does
    /// not stop the plain-text record.
    /// </remarks>
    private void FillAlpha(int percent)
    {
        AlphaChoice.Items.Clear();

        var index = 0;
        foreach (var choice in AlphaChoices)
        {
            var (name, effect) = AlphaLabel(choice);
            AlphaChoice.Items.Add(AlphaItem(choice, name, effect));
            if (choice == percent) AlphaChoice.SelectedIndex = index;
            index++;
        }

        if (!AlphaChoices.Contains(percent))
        {
            AlphaChoice.Items.Add(
                AlphaItem(percent, $"そのほか ({percent}%)", "手動で設定された値です。"));
            AlphaChoice.SelectedIndex = index;
        }
    }

    /// <summary>One row: a name, and under it what choosing it does.</summary>
    /// <remarks>
    /// Text blocks rather than one string, because a RadioButton does not wrap a
    /// string and these sentences are wider than a narrow window. An element as
    /// content gives a screen reader nothing to read, hence the explicit name.
    /// </remarks>
    private static RadioButton AlphaItem(int percent, string name, string effect)
    {
        var text = new StackPanel();
        text.Children.Add(new TextBlock { Text = name, TextWrapping = TextWrapping.Wrap });
        // Caption, not the cards' description style: that one fixes its own
        // colour, and this has to dim with the row when the choice is disabled.
        text.Children.Add(new TextBlock
        {
            Text = effect,
            Style = (Style)Application.Current.Resources["CaptionTextBlockStyle"],
        });

        var item = new RadioButton { Content = text, Tag = percent };
        AutomationProperties.SetName(item, $"{name} {effect}");
        return item;
    }

    private static (string Name, string Effect) AlphaLabel(int percent) => percent switch
    {
        // Measured on 2026-08-28, after this label first said "does not promote
        // at all": that was true of the old measurement and is not true now.
        // Sweeping alpha against imported text showed promotion is alpha times
        // the strength of the signal -- 40 lines of a phrase are promoted at
        // 50%, 10 lines of the same phrase are not (decision 0034). So "weak"
        // means "needs more of the same writing", not "does nothing".
        50 => ("弱 (50%)", "よく書く言い回しなら上がります。材料が少ないと上がりません。"),
        100 => ("標準 (100%)", "学習した語が候補の上位に来ます。"),
        // Allowed by the schema and offered by azooKey-Desktop, but nobody has
        // measured it here. Saying so is cheaper than implying it was.
        _ => ("強 (150%)", "もっとも強く反映します(おはぎーでは未測定です)。"),
    };

    private void OnToggled(object sender, RoutedEventArgs e) => Save();

    private void OnAlphaChanged(object sender, SelectionChangedEventArgs e) => Save();

    private void Save()
    {
        if (_loading) return;

        var stored = _store.Read();
        var updated = stored with
        {
            LearningEnabled = LearningSwitch.IsOn,
            PersonalizationEnabled = PersonalizationSwitch.IsOn,
            // Falls back to what is stored rather than to a default: the
            // RadioButtons briefly report no selection while their items are
            // being replaced, and taking that as a value would overwrite a
            // deliberate setting with 100 for nobody's reason.
            PersonalizationAlphaPercent = SelectedAlpha() ?? stored.PersonalizationAlphaPercent,
        };

        // Controls can report a selection or a value while they are being laid
        // out, after _loading has been cleared. Nothing has changed then, and
        // opening a page must not write a key that was not there.
        if (updated != stored) _store.Write(updated);
        ApplyDependency(updated);
    }

    /// <summary>The percentage the selected row stands for, if any.</summary>
    private int? SelectedAlpha() =>
        (AlphaChoice.SelectedItem as RadioButton)?.Tag as int?;

    // ── Importing text for personalisation to train on (decision 0037) ──────

    private void RefreshImportSummary()
    {
        ImportSummary.Text = ImportedText.Describe();
        ClearImportButton.IsEnabled = ImportedText.Exists;
    }

    private async void OnImportClicked(object sender, RoutedEventArgs e)
    {
        // A page cannot be shown without a window, so this is belt and braces
        // — but GetWindowHandle(null) throws, and the alternative to checking
        // is a crash on a button press.
        if (App.MainWindow is not { } window) return;

        // FileOpenPicker in an unpackaged WinUI 3 app has no window of its own
        // to parent to, and throws at runtime without this. There is no
        // compile-time hint that it is needed.
        var picker = new FileOpenPicker();
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(window));
        picker.FileTypeFilter.Add(".txt");

        var file = await picker.PickSingleFileAsync();
        if (file is null) return;

        // Examined before anything is written, so a file that will be refused
        // does not first replace what the user already had.
        var result = ImportedText.Import(file.Path);
        ImportResultBar.IsOpen = true;

        if (!result.Accepted)
        {
            ImportResultBar.Severity = InfoBarSeverity.Warning;
            ImportResultBar.Title = "取り込めませんでした";
            ImportResultBar.Message = ImportedText.Explain(result);
            RefreshImportSummary();
            return;
        }

        ImportResultBar.Severity = InfoBarSeverity.Success;
        ImportResultBar.Title = "取り込みました";
        // The cost is stated at the moment of the decision, not buried in a
        // help page: every training run reads all of this, so an import is
        // paid repeatedly rather than once.
        ImportResultBar.Message =
            $"{result.Lines:N0} 行 / {result.Characters:N0} 文字を取り込みました。"
            + $"次の学習から反映されます(学習は毎回 約 {ImportedText.TrainingSecondsAdded(result.Characters):0.#} 秒ぶん長くなります)。";
        RefreshImportSummary();
    }

    private void OnClearImportClicked(object sender, RoutedEventArgs e)
    {
        ImportResultBar.IsOpen = true;
        if (ImportedText.Delete())
        {
            ImportResultBar.Severity = InfoBarSeverity.Success;
            ImportResultBar.Title = "削除しました";
            // Genuinely out of the model, not only out of the file: the engine
            // notices by modification date on the next conversion and retrains
            // without it.
            ImportResultBar.Message = "取り込んだ文章を削除しました。次の学習から反映されます。";
        }
        else
        {
            ImportResultBar.Severity = InfoBarSeverity.Warning;
            ImportResultBar.Title = "削除できませんでした";
            ImportResultBar.Message =
                "変換エンジンが使用中の可能性があります。しばらく待ってからもう一度お試しください。";
        }

        RefreshImportSummary();
    }

    private void RefreshEraseSummary()
    {
        var bytes = LearningData.EstimateBytes();
        // Shown before the button is pressed. Erase is not undoable, and a
        // number is the cheapest way to say whether this is a session's worth
        // of typing or a year's.
        // Megabytes once it is megabytes. Personalisation trains by resuming
        // from the base model, so each generation is base-sized — around ten
        // megabytes, against a corpus of a few tens of kilobytes. Reporting
        // "約 9600 KB" would be arithmetically right and useless.
        var size = bytes >= 1024 * 1024
            ? $"{bytes / 1024.0 / 1024.0:0.#} MB"
            : $"{bytes / 1024} KB";
        EraseSummary.Text = bytes == 0
            ? "消去できる学習データはありません。"
            : $"現在の学習データ: 約 {size}。"
              + "大半は個人化のモデルで、確定した文章そのものはごく一部です。"
              // Both of the deliberate things survive, and both have to be
              // named. A user who imported a document and then erased their
              // typing history should not have to discover which of the two
              // happened to it (decisions 0036 / 0037).
              + "登録したユーザー辞書と、取り込んだ文章は消えません。";
        EraseButton.IsEnabled = bytes > 0;
    }

    private async void OnEraseClicked(object sender, RoutedEventArgs e)
    {
        var confirm = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = "学習データを消去しますか?",
            Content = "これまでに覚えた変換の傾向がすべて消えます。元に戻せません。\n"
                      + "ユーザー辞書に登録した単語と、取り込んだ文章は消えません。",
            PrimaryButtonText = "消去する",
            CloseButtonText = "やめる",
            DefaultButton = ContentDialogButton.Close,
        };

        if (await confirm.ShowAsync() != ContentDialogResult.Primary) return;

        var result = LearningData.Erase();
        EraseResultBar.IsOpen = true;
        if (result.Complete)
        {
            EraseResultBar.Severity = InfoBarSeverity.Success;
            EraseResultBar.Title = "消去しました";
            EraseResultBar.Message = $"{result.Removed.Count} 件を削除しました。";
        }
        else
        {
            // Not reported as success. The usual cause is the engine holding
            // the files, and saying "done" over data that is still there would
            // be the worst possible answer on this particular button.
            EraseResultBar.Severity = InfoBarSeverity.Warning;
            EraseResultBar.Title = "一部を消去できませんでした";
            EraseResultBar.Message =
                $"{result.Removed.Count} 件を削除し、{result.Failed.Count} 件が残りました。"
                + "変換エンジンが使用中の可能性があります。しばらく待ってからもう一度お試しください。";
        }

        RefreshEraseSummary();
    }
}
