using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Input;
using Ohagey.Settings.Core;
using Windows.Storage.Pickers;
using Windows.System;
using WinRT.Interop;

namespace Ohagey.Settings.Pages;

/// <summary>One entry as the list shows it.</summary>
public sealed class DictionaryRow
{
    public DictionaryRow(UserDictionaryEntry entry) => Entry = entry;

    internal UserDictionaryEntry Entry { get; }
    public string Reading => Entry.Reading;
    public string Word => Entry.Word;
    public string PartOfSpeech => Entry.PartOfSpeech.DisplayName();

    /// <summary>What a screen reader says for the row.</summary>
    public override string ToString() => $"{Reading}、{Word}、{PartOfSpeech}";
}

public sealed partial class DictionaryPage : Page
{
    private readonly IUserDictionaryStore _store = new FileUserDictionaryStore();
    private IReadOnlyList<UserDictionaryEntry> _entries = Array.Empty<UserDictionaryEntry>();

    /// <summary>
    /// Opening a second ContentDialog or picker over the first throws, and
    /// a key held down is enough to ask for one.
    /// </summary>
    private bool _busy;

    public DictionaryPage()
    {
        InitializeComponent();

        var skipped = Reload();
        if (skipped.Count > 0)
        {
            // Said out loud rather than swallowed. A word someone typed in has
            // stopped working, and they would otherwise have no way to know.
            ShowMessage(
                InfoBarSeverity.Warning,
                "読み取れない行がありました",
                $"{skipped.Count} 行を読み飛ばしました (行 {string.Join(", ", skipped.Take(10))})。"
                + "ほかの単語は読み込まれています。読めない行も、ファイルには残してあります。");
        }
    }

    // ── Showing ─────────────────────────────────────────────────────────────

    private IReadOnlyList<int> Reload()
    {
        IReadOnlyList<int> skipped = Array.Empty<int>();
        var error = Attempt(() =>
        {
            var document = _store.Read();
            _entries = document.Entries;
            skipped = document.SkippedLines;
        });
        if (error is not null) ShowMessage(InfoBarSeverity.Error, "ユーザー辞書を開けません", error);

        ShowEntries();
        return skipped;
    }

    private void ShowEntries()
    {
        var shown = UserDictionary.Filter(_entries, SearchBox.Text);
        // Assigned whole rather than added one by one, so the list only builds
        // the rows that are on screen.
        EntryList.ItemsSource = shown.Select(entry => new DictionaryRow(entry)).ToList();

        EmptyText.Text = shown.Count > 0
            ? string.Empty
            : _entries.Count == 0 ? "まだ単語がありません。「追加」か「取り込む」で登録できます。" : "一致する単語はありません。";
        ExportButton.IsEnabled = _entries.Count > 0;
        ShowSelection();
    }

    private void ShowSelection()
    {
        var selected = EntryList.SelectedItems.Count;
        EditButton.IsEnabled = selected == 1;
        DeleteButton.IsEnabled = selected > 0;

        var shown = EntryList.Items.Count;
        CountText.Text = (shown == _entries.Count ? $"{shown:N0} 語" : $"{_entries.Count:N0} 語のうち {shown:N0} 語を表示")
            + (selected > 0 ? $"、{selected:N0} 語を選択中" : string.Empty);
    }

    private void ShowMessage(InfoBarSeverity severity, string title, string message)
    {
        MessageBar.Severity = severity;
        MessageBar.Title = title;
        MessageBar.Message = message;
        MessageBar.IsOpen = true;
    }

    private void Select(UserDictionaryEntry entry)
    {
        var row = EntryList.Items.OfType<DictionaryRow>().FirstOrDefault(row => row.Entry == entry);
        if (row is null) return;
        EntryList.SelectedItem = row;
        EntryList.ScrollIntoView(row);
    }

    private List<UserDictionaryEntry> SelectedEntries() =>
        EntryList.SelectedItems.OfType<DictionaryRow>().Select(row => row.Entry).ToList();

    private void OnSelectionChanged(object sender, SelectionChangedEventArgs e) => ShowSelection();

    private void OnSearchChanged(AutoSuggestBox sender, AutoSuggestBoxTextChangedEventArgs args) => ShowEntries();

    private void OnFindInvoked(KeyboardAccelerator sender, KeyboardAcceleratorInvokedEventArgs args)
    {
        SearchBox.Focus(FocusState.Keyboard);
        args.Handled = true;
    }

    private void OnListKeyDown(object sender, KeyRoutedEventArgs e)
    {
        switch (e.Key)
        {
            case VirtualKey.Delete:
                OnDeleteClicked(sender, e);
                break;
            case VirtualKey.F2:
                OnEditClicked(sender, e);
                break;
            default:
                return;
        }
        e.Handled = true;
    }

    private void OnListDoubleTapped(object sender, DoubleTappedRoutedEventArgs e)
    {
        // Not on the empty space below the last row, where it would open
        // whatever happened to be selected.
        if (e.OriginalSource is FrameworkElement { DataContext: DictionaryRow }) OnEditClicked(sender, e);
    }

    // ── Adding and editing ──────────────────────────────────────────────────

    private async void OnAddClicked(object sender, RoutedEventArgs e) =>
        await ExclusivelyAsync(() => ShowEntryDialogAsync(null));

    private async void OnEditClicked(object sender, RoutedEventArgs e)
    {
        if (SelectedEntries() is not [var entry]) return;
        await ExclusivelyAsync(() => ShowEntryDialogAsync(entry));
    }

    private async Task ShowEntryDialogAsync(UserDictionaryEntry? original)
    {
        var reading = new TextBox { Header = "読み", PlaceholderText = "おはぎー", Text = original?.Reading ?? string.Empty };
        var word = new TextBox { Header = "単語", PlaceholderText = "Ohagey", Text = original?.Word ?? string.Empty };
        var partOfSpeech = new ComboBox { Header = "品詞", HorizontalAlignment = HorizontalAlignment.Stretch };
        foreach (PartOfSpeech value in Enum.GetValues<PartOfSpeech>())
        {
            // The display name, not the file key: a dropdown reading
            // "propernoun" would be a bug even though nothing would break.
            var item = new ComboBoxItem { Content = value.DisplayName(), Tag = value };
            partOfSpeech.Items.Add(item);
            if (value == (original?.PartOfSpeech ?? PartsOfSpeech.Fallback)) partOfSpeech.SelectedItem = item;
        }
        var error = new InfoBar { Severity = InfoBarSeverity.Error, IsClosable = false };

        var dialog = new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = original is null ? "単語の追加" : "単語の編集",
            Content = new ScrollViewer
            {
                Content = new StackPanel { Spacing = 12, Children = { reading, word, partOfSpeech, error } },
            },
            PrimaryButtonText = original is null ? "追加" : "保存",
            SecondaryButtonText = original is null ? "続けて追加" : string.Empty,
            CloseButtonText = "やめる",
            DefaultButton = ContentDialogButton.Primary,
        };

        // Saved from inside the dialog, so that a refusal leaves what was typed
        // where it can be corrected.
        bool Save()
        {
            var entry = new UserDictionaryEntry(
                UserDictionary.NormalizeReading(reading.Text),
                word.Text.Trim(),
                (PartOfSpeech)((ComboBoxItem)partOfSpeech.SelectedItem).Tag);

            var outcome = UserDictionaryEdit.Done;
            var problem = UserDictionary.Validate(entry);
            var message = problem != UserDictionaryProblem.None
                ? UserDictionary.Describe(problem)
                : Attempt(() => outcome = _store.Edit(document =>
                    original is null ? document.Set(entry) : document.Replace(original, entry)))
                ?? UserDictionary.Describe(outcome);

            error.Message = message;
            error.IsOpen = message.Length > 0;
            if (error.IsOpen) return false;

            MessageBar.IsOpen = false;
            Reload();
            Select(entry);
            return true;
        }

        dialog.PrimaryButtonClick += (_, args) => args.Cancel = !Save();
        dialog.SecondaryButtonClick += (_, args) =>
        {
            args.Cancel = true;
            if (!Save()) return;
            reading.Text = string.Empty;
            word.Text = string.Empty;
            reading.Focus(FocusState.Programmatic);
        };

        await dialog.ShowAsync();
    }

    // ── Deleting ────────────────────────────────────────────────────────────

    private async void OnDeleteClicked(object sender, RoutedEventArgs e)
    {
        var selected = SelectedEntries();
        if (selected.Count == 0) return;

        await ExclusivelyAsync(async () =>
        {
            var confirm = new ContentDialog
            {
                XamlRoot = XamlRoot,
                Title = selected.Count == 1
                    ? $"「{selected[0].Word}」を削除しますか?"
                    : $"選んだ {selected.Count:N0} 語を削除しますか?",
                Content = "元に戻せません。",
                PrimaryButtonText = "削除する",
                CloseButtonText = "やめる",
                DefaultButton = ContentDialogButton.Close,
            };
            if (await confirm.ShowAsync() != ContentDialogResult.Primary) return;

            var error = Attempt(() => _store.Edit(document => document.Remove(selected)));
            if (error is null) MessageBar.IsOpen = false;
            else ShowMessage(InfoBarSeverity.Error, "削除できませんでした", error);
            Reload();
            EntryList.Focus(FocusState.Programmatic);
        });
    }

    // ── Importing and exporting ─────────────────────────────────────────────

    private async void OnImportClicked(object sender, RoutedEventArgs e) => await ExclusivelyAsync(async () =>
    {
        if (App.MainWindow is not { } window) return;

        // See LearningPage: an unpackaged app has to parent its pickers itself.
        var picker = new FileOpenPicker();
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(window));
        picker.FileTypeFilter.Add(".txt");
        picker.FileTypeFilter.Add(".tsv");

        var file = await picker.PickSingleFileAsync();
        if (file is null) return;

        var source = await Task.Run(() => DictionaryImport.Load(file.Path));
        if (source.Problem != DictionaryFileProblem.None)
        {
            ShowMessage(InfoBarSeverity.Warning, "取り込めませんでした", DictionaryImport.Explain(source.Problem));
            return;
        }

        DictionaryImportReport? report = null;
        var error = await Task.Run(() => Attempt(
            () => report = _store.Edit(document => DictionaryImport.Merge(document, source))));
        Reload();
        if (report is null)
        {
            ShowMessage(InfoBarSeverity.Error, "取り込めませんでした", error ?? string.Empty);
            return;
        }

        MessageBar.IsOpen = false;
        await ShowReportAsync(report);
    });

    private async Task ShowReportAsync(DictionaryImportReport report)
    {
        var content = new StackPanel { Spacing = 12 };
        content.Children.Add(new TextBlock
        {
            Text = report.Summary,
            TextWrapping = TextWrapping.Wrap,
            IsTextSelectionEnabled = true,
        });
        if (report.Skipped.Count > 0)
        {
            // A TextBox so that it can be scrolled from the keyboard and copied.
            content.Children.Add(new TextBox
            {
                Header = "取り込まなかった行",
                Text = report.Details,
                IsReadOnly = true,
                AcceptsReturn = true,
                TextWrapping = TextWrapping.Wrap,
                MaxHeight = 200,
            });
        }

        await new ContentDialog
        {
            XamlRoot = XamlRoot,
            Title = report.Title,
            Content = new ScrollViewer { Content = content },
            CloseButtonText = "閉じる",
            DefaultButton = ContentDialogButton.Close,
        }.ShowAsync();
    }

    private async void OnExportOhageyClicked(object sender, RoutedEventArgs e) =>
        await ExclusivelyAsync(() => ExportAsync(DictionaryExportFormat.Ohagey));

    private async void OnExportMicrosoftImeClicked(object sender, RoutedEventArgs e) =>
        await ExclusivelyAsync(() => ExportAsync(DictionaryExportFormat.MicrosoftIme));

    private async Task ExportAsync(DictionaryExportFormat format)
    {
        if (App.MainWindow is not { } window) return;

        var picker = new FileSavePicker();
        InitializeWithWindow.Initialize(picker, WindowNative.GetWindowHandle(window));
        var extension = format == DictionaryExportFormat.Ohagey ? ".tsv" : ".txt";
        picker.FileTypeChoices.Add("テキストファイル", new List<string> { extension });
        picker.SuggestedFileName = $"おはぎー ユーザー辞書 {DateTime.Now:yyyy-MM-dd}";

        var file = await picker.PickSaveFileAsync();
        if (file is null) return;

        var count = 0;
        var error = await Task.Run(() => Attempt(() =>
        {
            var document = _store.Read();
            DictionaryExport.Save(file.Path, document, format);
            count = document.Entries.Count;
        }));

        if (error is not null)
        {
            ShowMessage(InfoBarSeverity.Error, "書き出せませんでした", error);
            return;
        }
        ShowMessage(
            InfoBarSeverity.Success,
            $"{count:N0} 語を書き出しました",
            format == DictionaryExportFormat.MicrosoftIme
                ? file.Path + "\n同じ品詞が無いため、組織名は固有名詞、記号は独立語として書き出しています。"
                : file.Path);
    }

    // ── Shared ──────────────────────────────────────────────────────────────

    private async Task ExclusivelyAsync(Func<Task> action)
    {
        if (_busy) return;
        _busy = true;
        try
        {
            await action();
        }
        finally
        {
            _busy = false;
        }
    }

    /// <summary>What went wrong with the file, or null.</summary>
    private static string? Attempt(Action action)
    {
        try
        {
            action();
            return null;
        }
        catch (Exception e) when (UserDictionary.Explain(e) is not null)
        {
            return UserDictionary.Explain(e);
        }
    }
}
