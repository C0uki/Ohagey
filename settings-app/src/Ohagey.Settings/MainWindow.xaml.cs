using System.Runtime.InteropServices;
using Microsoft.UI.Composition.SystemBackdrops;
using Microsoft.UI.Windowing;
using Microsoft.UI.Xaml;
using Microsoft.UI.Xaml.Controls;
using Microsoft.UI.Xaml.Media;
using Ohagey.Settings.Pages;
using Windows.Graphics;
using WinRT.Interop;

namespace Ohagey.Settings;

public sealed partial class MainWindow : Window
{
    // In XAML's units, which are pixels only at 100% scaling. AppWindow counts
    // in real pixels, so every use of these goes through a scale factor.
    private const int InitialWidth = 1000;
    private const int InitialHeight = 720;
    // Wide enough for the icon rail and a card whose title still has room
    // beside its control.
    private const int MinimumWidth = 560;
    private const int MinimumHeight = 400;

    private double _scale;

    public MainWindow()
    {
        InitializeComponent();
        Title = "おはぎー 設定";
        SetUpTitleBar();
        SetUpBackdrop();
        SetUpSize();
        Navigation.SelectedItem = Navigation.MenuItems[0];
    }

    /// <summary>Draws the title bar as part of the window, where that is possible.</summary>
    /// <remarks>
    /// Where it is not, the system's own bar stays and ours is removed, because
    /// two title bars would be worse than the plain one.
    /// </remarks>
    private void SetUpTitleBar()
    {
        if (!AppWindowTitleBar.IsCustomizationSupported())
        {
            AppTitleBar.Visibility = Visibility.Collapsed;
            return;
        }

        // Extended first: the height option is refused on a title bar that has
        // not been.
        ExtendsContentIntoTitleBar = true;
        SetTitleBar(AppTitleBar);
        AppWindow.TitleBar.PreferredHeightOption = TitleBarHeightOption.Tall;
    }

    /// <summary>Lets Mica through, on systems that have it.</summary>
    private void SetUpBackdrop()
    {
        if (!MicaController.IsSupported()) return;

        SystemBackdrop = new MicaBackdrop();
        // The grid's own background would paint over it.
        Root.Background = null;
    }

    private void SetUpSize()
    {
        ApplyMinimumSize(GetDpiForWindow(WindowNative.GetWindowHandle(this)) / 96.0);

        // Centred, not merely resized: the position Windows picked was for the
        // default size, and a larger window there can hang off the screen.
        var area = WorkArea();
        var width = Math.Min((int)(InitialWidth * _scale), area.Width);
        var height = Math.Min((int)(InitialHeight * _scale), area.Height);
        AppWindow.MoveAndResize(new RectInt32(
            area.X + (area.Width - width) / 2,
            area.Y + (area.Height - height) / 2,
            width,
            height));

        // The minimum is held in real pixels, so it has to follow the window
        // onto a display with a different scale.
        Root.Loaded += (_, _) => Root.XamlRoot.Changed += (root, _) =>
        {
            if (root.RasterizationScale != _scale) ApplyMinimumSize(root.RasterizationScale);
        };
    }

    private void ApplyMinimumSize(double scale)
    {
        _scale = scale;
        if (AppWindow.Presenter is not OverlappedPresenter presenter) return;

        // Never more than the screen has. At 300% a small laptop panel is
        // shorter than the minimum, and the bottom would be out of reach.
        var area = WorkArea();
        presenter.PreferredMinimumWidth = Math.Min((int)(MinimumWidth * scale), area.Width);
        presenter.PreferredMinimumHeight = Math.Min((int)(MinimumHeight * scale), area.Height);
    }

    private RectInt32 WorkArea() =>
        DisplayArea.GetFromWindowId(AppWindow.Id, DisplayAreaFallback.Nearest).WorkArea;

    [DllImport("user32.dll")]
    private static extern uint GetDpiForWindow(IntPtr window);

    private void OnSectionChanged(NavigationView sender, NavigationViewSelectionChangedEventArgs args)
    {
        if (args.SelectedItem is not NavigationViewItem item) return;

        ContentFrame.Navigate(item.Tag switch
        {
            "learning" => typeof(LearningPage),
            "dictionary" => typeof(DictionaryPage),
            "about" => typeof(AboutPage),
            _ => typeof(BackendPage),
        });
    }
}
