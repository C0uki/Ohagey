// Checks the *installed* Ohagey from inside an application (decision 0033).
//
//     dotnet run --project tsf\Ohagey\tools\tip-mode              the input mode
//     dotnet run --project tsf\Ohagey\tools\tip-mode -- --type    and typing, CI only
//
// Loads the registered DLL into this process, the way any application does. The
// mode is asked for through TSF and nothing is typed.
//
// --type really types, with SendInput, into a window of its own: readings,
// conversions, commits, and every bug of that kind found so far. That goes to
// whatever is in front, so it refuses to run on a machine that is not a CI
// runner.
//
// C# although the rest of tools/ is C++: the mode check runs on a machine
// without Visual Studio, which is where the bug it is for was found.

using System.Runtime.InteropServices;
using System.Windows.Forms;

static class Program
{
    static readonly Guid OpenClose = new("58273aad-01bb-4164-95c6-755ba0b5162d");
    static readonly Guid Conversion = new("ccf05dd8-4a87-11d7-a6e2-00065b84435c");
    const int Native = 1, FullWidth = 8;

    // The same as SampleIMECLSID and SampleIMEGuidProfile in Globals.cpp.
    static Guid clsid = new("D2291A80-84D8-4641-9AB2-BDD1472C846B");
    static Guid profile = new("83955C0E-2C09-47A5-BCF3-F2B98E11EE8B");

    static int failures;

    static void Check(bool ok, string what)
    {
        Console.WriteLine($"  [{(ok ? "PASS" : "FAIL")}] {what}");
        if (!ok) failures++;
    }

    static void Pump(int milliseconds)
    {
        long until = Environment.TickCount64 + milliseconds;
        while (Environment.TickCount64 < until) { Application.DoEvents(); Thread.Sleep(10); }
    }

    /// One thread with a document in focus and Ohagey active on it.
    sealed class Session : IDisposable
    {
        readonly ITfThreadMgr threads;
        readonly uint client;

        public Session(int? staleConversion, bool ownDocument = true)
        {
            threads = Create<ITfThreadMgr>("529a9e6b-6587-4f23-ab9e-9c7d683e3c50");
            // Before Activate: that is when the default input method, which may
            // be Ohagey, starts and reads it.
            if (staleConversion is int value) Set(Conversion, value, 0);
            threads.Activate(out client);
            // Once more as a client, unless Ohagey is the default and already
            // running: to a running IME that write is somebody choosing A.
            if (staleConversion is int again && !IsOhageyActive()) Set(Conversion, again, client);

            // A text box brings a document of its own.
            if (ownDocument)
            {
                threads.CreateDocumentMgr(out ITfDocumentMgr document);
                document.CreateContext(client, 0, IntPtr.Zero, out IntPtr context, out _);
                document.Push(context);
                threads.SetFocus(document);
            }

            var profiles = Create<ITfInputProcessorProfileMgr>("33c53a50-f456-4884-b049-85fd643ecfed");
            int hr = profiles.ActivateProfile(1, 0x0411, ref clsid, ref profile, IntPtr.Zero, 0x10000000 /* for this process */);
            Pump(400);

            if (!IsOhageyActive() || hr != 0) throw new Exception($"could not activate Ohagey (0x{hr:X8})");
        }

        static bool IsOhageyActive()
        {
            Guid keyboards = new("34745c63-b2f0-4784-8b67-5e12c8701a31");
            Create<ITfInputProcessorProfileMgr>("33c53a50-f456-4884-b049-85fd643ecfed").GetActiveProfile(ref keyboards, out Profile active);
            return active.Clsid == clsid;
        }

        static T Create<T>(string id) => (T)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid(id))!)!;

        ITfCompartment Compartment(Guid id)
        {
            ((ITfCompartmentMgr)threads).GetCompartment(ref id, out ITfCompartment compartment);
            return compartment;
        }

        void Set(Guid id, int value, uint by)
        {
            object boxed = value;
            Compartment(id).SetValue(by, ref boxed);
        }

        int Get(Guid id)
        {
            Compartment(id).GetValue(out object? value);
            return value is int number ? number : 0;
        }

        public bool Kana
        {
            get => Get(OpenClose) != 0;
            set { Set(OpenClose, value ? 1 : 0, client); Pump(200); }
        }

        public bool IsNative => (Get(Conversion) & Native) != 0;

        public bool IsFullWidth => (Get(Conversion) & FullWidth) != 0;

        public override string ToString() => $"open {Get(OpenClose)}, conversion {Get(Conversion)}";

        public bool HasFocus { get { threads.IsThreadFocus(out int focus); return focus != 0; } }

        public void Dispose() { threads.Deactivate(); Pump(100); }
    }

    static void Mode(string name, int? staleConversion)
    {
        using var session = new Session(staleConversion);
        Check(session.Kana, $"starts in kana mode, {name} ({session})");

        session.Kana = false;
        Check(!session.Kana && !session.IsNative, $"  switches to A and stays there ({session})");
        session.Kana = true;
        Check(session.Kana && session.IsNative, $"  switches back to kana ({session})");
    }

    // ── Typing ──────────────────────────────────────────────────────────────

    static readonly List<string> messages = [];

    /// Notes what a character sent without a key looks like when it arrives.
    /// TSF and the DLL see this message; ToUnicode answers from the last one
    /// received, so it cannot be tried out without really sending it.
    sealed class Recorder : IMessageFilter
    {
        public bool PreFilterMessage(ref Message m)
        {
            if (m.Msg == 0x0100 && messages.Count < 40)
            {
                long key = (long)m.WParam;
                uint scan = Native32.MapVirtualKeyW((uint)key, 0);
                var text = new char[4];
                int count = (key & 0xFFFF) == 0xE7 ? Native32.ToUnicode((uint)key, scan, new byte[256], text, 4, 0) : -1;
                messages.Add($"WM_KEYDOWN wParam 0x{key:X} lParam 0x{(long)m.LParam:X} scan 0x{scan:X} ToUnicode {count} 0x{(int)text[0]:X}");
            }
            return false;
        }
    }

    static void Send(ushort key, ushort scan, uint flags)
    {
        INPUT[] input =
        [
            new() { Type = 1, Key = key, Scan = scan, Flags = flags },
            new() { Type = 1, Key = key, Scan = scan, Flags = flags | 2 /* up */ },
        ];
        if (Native32.SendInput(2, input, Marshal.SizeOf<INPUT>()) != 2) throw new Exception("SendInput was refused");
        Pump(80);
    }

    static void Press(Keys key) => Send((ushort)key, (ushort)Native32.MapVirtualKeyW((uint)key, 0), 0);

    /// What Chrome Remote Desktop sends for text from a phone: no key, only a
    /// character (KEYEVENTF_UNICODE).
    static void SendCharacter(char character) => Send(0, character, 4);

    static bool HasKanji(string text) => text.Any(c => c is >= '\u4E00' and <= '\u9FFF');

    /// A window with one text box, Ohagey active on it, and a keyboard.
    sealed class Typist : IDisposable
    {
        readonly Form window;
        readonly TextBoxBase box;

        public void MoveTo(int x, int y) { window.Location = new(x, y); Pump(300); }

        /// The first character, on the screen.
        public System.Drawing.Rectangle FirstCharacter =>
            new(box.PointToScreen(box.GetPositionFromCharIndex(0)), new(1, box.Font.Height));

        /// The list of candidates, if one is showing. By what it looks like to
        /// Windows and not by name: how it is made is up to the DLL.
        public System.Drawing.Rectangle? Candidates
        {
            get
            {
                System.Drawing.Rectangle? found = null;
                Native32.EnumThreadWindows(Native32.GetCurrentThreadId(), (handle, _) =>
                {
                    bool onTop = (Native32.GetWindowLongW(handle, -20 /* GWL_EXSTYLE */) & 8 /* WS_EX_TOPMOST */) != 0;
                    if (handle == window.Handle || !onTop || !Native32.IsWindowVisible(handle)) return true;
                    Native32.GetWindowRect(handle, out RECT r);
                    if (r.Right - r.Left > 40 && r.Bottom - r.Top > 40)
                        found = System.Drawing.Rectangle.FromLTRB(r.Left, r.Top, r.Right, r.Bottom);
                    return found is null;
                }, 0);
                return found;
            }
        }
        public Session Session { get; }

        /// `rich` gives a RichEdit, which speaks TSF itself. A plain text box
        /// goes through the system's bridge for applications that do not.
        public Typist(bool rich = false)
        {
            if (Environment.GetEnvironmentVariable("GITHUB_ACTIONS") != "true")
                throw new Exception("this types into whatever is in front; it only runs on a CI runner");

            window = new Form { Text = "Ohagey tip-mode", TopMost = true, Width = 600, Height = 300 };
            box = rich ? new RichTextBox() : new TextBox { Multiline = true };
            box.Dock = DockStyle.Fill;
            box.ImeMode = ImeMode.NoControl;
            window.Controls.Add(box);
            window.Show();
            if (rich) Native32.SendMessageW(box.Handle, 0x04CC /* EM_SETEDITSTYLE */, 0x10000 /* SES_USECTF */, 0x10000);
            window.Activate();
            box.Focus();
            Pump(500);
            Application.AddMessageFilter(new Recorder());

            Session = new Session(null, ownDocument: false);
            box.Focus();
            Pump(300);
            Check(Session.HasFocus && Session.Kana, $"the window is in front and in kana mode ({Session})");
            Pump(4000);  // the engine, started by the DLL just now, loads its model
        }

        public void Dispose() { Session.Dispose(); window.Dispose(); }

        public string Text => box.Text.Trim();

        public void Clear()
        {
            box.Clear();
            messages.Clear();
            Pump(100);
        }

        /// What is in the box once `type` is done and Enter has settled it.
        public string Try(string what, Action type)
        {
            Clear();
            type();
            Pump(300);
            Press(System.Windows.Forms.Keys.Enter);
            Pump(400);
            Console.WriteLine($"  {what}: \"{Text}\"");
            foreach (string message in messages.Take(3)) Console.WriteLine($"      {message}");
            return Text;
        }

        public void Expect(string what, string expected, Action type)
        {
            string text = Try(what, type);
            Check(text == expected, $"{what} gives {expected}");
        }
    }

    static void Convert() { Press(System.Windows.Forms.Keys.Space); Pump(2500); }
    static void Keys(string letters) { foreach (char c in letters) Press((Keys)char.ToUpperInvariant(c)); }
    static void Characters(string letters) { foreach (char c in letters) SendCharacter(c); }

    static void Repeat(Keys key, int times) { for (int i = 0; i < times; i++) { Press(key); Pump(150); } }

    static void Shifted(Keys key)
    {
        Native32.keybd_event(0x10, 0x2A, 0, 0);
        try { Press(key); } finally { Native32.keybd_event(0x10, 0x2A, 2, 0); }
        Pump(80);
    }

    /// Presses whatever types this character on the layout in use.
    static void Symbols(string characters)
    {
        foreach (char c in characters)
        {
            short key = Native32.VkKeyScanW(c);
            if (key == -1) throw new Exception($"no key types {c}");
            if ((key & 0x100) != 0) Shifted((Keys)(key & 0xFF)); else Press((Keys)(key & 0xFF));
        }
    }

    static void Typing()
    {
        using var typist = new Typist();
        string Try(string what, Action type) => typist.Try(what, type);

        Check(Try("kyou from a keyboard", () => Keys("kyou")) == "きょう", "a keyboard gives kana");
        Check(HasKanji(Try("  and converted", () => { Keys("kyou"); Convert(); })), "a keyboard gives kanji");
        Check(HasKanji(Try("  and once more", () => { Keys("tenki"); Convert(); })), "it converts a second time");

        Check(Try("kyou as characters", () => Characters("kyou")) == "きょう", "characters from a remote client give kana");
        Check(HasKanji(Try("  and converted", () => { Characters("kyou"); Convert(); })), "characters from a remote client give kanji");
        Check(HasKanji(Try("  with the space sent as a character too", () => { Characters("tenki "); Pump(2500); })), "so does a space sent that way");
        Check(Try("text the client has converted", () => Characters("漢字")) == "漢字", "text converted on the client arrives as it is");

        typist.Session.Kana = false;
        Check(Try("kyou in A, from a keyboard", () => Keys("kyou")) == "kyou", "A leaves a keyboard alone");
        Check(Try("kyou in A, as characters", () => Characters("kyou")) == "kyou", "A leaves characters alone");
    }

    // ── What has gone wrong before (decision 0033) ──────────────────────────
    //
    // The two below hold the DLL to what a person typing sees, one line per bug
    // that was reported or found. They say nothing about how it is written, so
    // that a rewrite can be held to the same.

    /// The Rust version does two things as other Japanese input methods do, and
    /// the C++ one does not. It keeps symbols and digits in the text being typed,
    /// where C++ settles the kana at every one; and Escape goes back from the
    /// candidates to the kana, where C++ erases it all.
    static readonly bool isCpp = Environment.GetEnvironmentVariable("OHAGEY_CPP") == "1";

    /// Kana, backspace, symbols and the keys that switch the mode.
    static void Editing()
    {
        using var typist = new Typist();
        var session = typist.Session;

        typist.Expect("ko-hi-", "こーひー", () => Symbols("ko-hi-"));
        typist.Expect("hon", "ほん", () => Keys("hon"));
        typist.Expect("hona", "ほな", () => Keys("hona"));
        typist.Expect("gakkou", "がっこう", () => Keys("gakkou"));

        typist.Expect("kyouha, backspace", "きょう", () => { Keys("kyouha"); Press(System.Windows.Forms.Keys.Back); });
        typist.Expect("kyo, backspace", "き", () => { Keys("kyo"); Press(System.Windows.Forms.Keys.Back); });
        typist.Expect("ohag, backspace", "おは", () => { Keys("ohag"); Press(System.Windows.Forms.Keys.Back); });
        typist.Expect("ka, backspace, ki", "き", () => { Keys("ka"); Press(System.Windows.Forms.Keys.Back); Keys("ki"); });

        typist.Expect("symbols", "！＠＾", () => Symbols("!@^"));
        typist.Expect("punctuation", "、。・「」", () => Symbols(",./[]"));
        // The symbol went in and then everything was taken for cancelled.
        typist.Expect("kyou and a full stop", "きょう。", () => Symbols("kyou."));
        int heard = isCpp ? 3 : 4;
        Check(LastRequest("commit").Contains($"(reading {heard}, text {heard}, "), $"the engine hears of it: {LastRequest("commit")}");
        typist.Expect("hon, a full stop and kyou", "ほん。きょう", () => Symbols("hon.kyou"));
        if (!isCpp)
        {
            string sentence = typist.Try("kyou, a full stop, and converted", () => { Symbols("kyou."); Convert(); });
            Check(HasKanji(sentence) && sentence.EndsWith('。'), "a full stop is converted along with the word");
            typist.Expect("kyou, a full stop, backspace, ha", "きょうは", () => { Symbols("kyou."); Press(System.Windows.Forms.Keys.Back); Keys("ha"); });
            typist.Expect("kyou, a full stop, escape", "", () => { Symbols("kyou."); Press(System.Windows.Forms.Keys.Escape); });
        }

        // Width is a mode of its own. Which one a process starts in is up to
        // Windows, so only that digits follow it and that it can be switched.
        for (int i = 0; i < 2; i++)
        {
            bool wide = session.IsFullWidth;
            typist.Expect($"digits ({session})", wide ? "１２３" : "123", () => Symbols("123"));
            if (wide || !isCpp) typist.Expect("dai, a digit and kai", wide ? "だい１かい" : "だい1かい", () => Symbols("dai1kai"));
            Shifted(System.Windows.Forms.Keys.Space);
            Check(session.IsFullWidth != wide, $"Shift+Space switches the width ({session})");
        }
        // And one that must not reach A.
        if (!session.IsFullWidth) Shifted(System.Windows.Forms.Keys.Space);
        session.Kana = false;
        typist.Expect($"A with full width left on ({session})", "a1!", () => Symbols("a1!"));
        session.Kana = true;
        Shifted(System.Windows.Forms.Keys.Space);

        session.Kana = false;
        typist.Expect("symbols in A", "a!@^,.-", () => Symbols("a!@^,.-"));
        session.Kana = true;

        foreach (var (name, key) in new[] { ("半角/全角", 0x19), ("半角/全角 as VK_OEM_AUTO", 0xF3), ("英数", 0xF0) })
        {
            Press((Keys)key);
            Pump(200);
            Check(!session.Kana, $"{name} switches to A ({session})");
            Press((Keys)key);
            Pump(200);
            Check(session.Kana, $"  and back ({session})");
        }
        typist.Expect("kyou after switching", "きょう", () => Keys("kyou"));
    }

    static readonly string engineLog = Path.Combine(
        Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Ohagey", "engine.log");

    /// The last line the engine wrote about this kind of request. Counts only:
    /// it never records what was typed.
    static string LastRequest(string kind)
    {
        using var file = new FileStream(engineLog, FileMode.Open, FileAccess.Read, FileShare.ReadWrite | FileShare.Delete);
        string line = new StreamReader(file).ReadToEnd().Split('\n').LastOrDefault(l => l.Contains($" {kind} (")) ?? "(none)";
        return line.Trim();
    }

    /// Choosing a candidate, not choosing one, and what the engine is told.
    static void Choosing()
    {
        using (var typist = new Typist())
        {
            string Pick(string what, Action after) =>
                typist.Try(what, () => { Keys("kouen"); Convert(); after(); });

            string first = Pick("kouen, the first candidate", () => { });
            string second = Pick("  space again", () => Repeat(System.Windows.Forms.Keys.Space, 1));
            string third = Pick("  and again", () => Repeat(System.Windows.Forms.Keys.Space, 2));
            Check(new[] { first, second, third }.Distinct().Count() == 3 && first != "", "space moves to the next candidate each time");
            Check(Pick("  down, down, up", () => { Repeat(System.Windows.Forms.Keys.Down, 2); Repeat(System.Windows.Forms.Keys.Up, 1); }) == second, "the arrows move by one");
            Check(Pick("  the digit 3", () => Symbols("3")) == third, "a digit takes that candidate");
            string next = Pick("  the next page", () => Repeat(System.Windows.Forms.Keys.PageDown, 1));
            Check(next != "" && next != first && next != second && next != third, "page down leaves the first page");
            Check(LastRequest("commit").Contains("(reading 4, "), $"the engine hears of the choice: {LastRequest("commit")}");

            if (isCpp)
            {
                typist.Expect("kouen, then escape", "", () => { Keys("kouen"); Convert(); Press(System.Windows.Forms.Keys.Escape); });
            }
            else
            {
                Check(Pick("kouen, then escape", () => Press(System.Windows.Forms.Keys.Escape)) == "こうえん", "escape goes back to the kana");
                Check(LastRequest("commit").Contains("(reading 4, text 4, "), $"which is what the engine hears of: {LastRequest("commit")}");
                Check(Pick("  backspace", () => Press(System.Windows.Forms.Keys.Back)) == "こうえん", "so does backspace");
                Check(Pick("  escape twice", () => Repeat(System.Windows.Forms.Keys.Escape, 2)) == "", "a second escape erases it");
                Check(Pick("  escape, backspace, ki", () => { Press(System.Windows.Forms.Keys.Escape); Press(System.Windows.Forms.Keys.Back); Keys("ki"); }) == "こうえき", "the kana can be edited again");
                Check(Pick("  down, escape, and converted again", () => { Repeat(System.Windows.Forms.Keys.Down, 1); Press(System.Windows.Forms.Keys.Escape); Convert(); }) == first, "and converted again, from the first candidate");
            }
            typist.Expect("kouen, then a full stop", first + "。", () => { Keys("kouen"); Convert(); Symbols("."); });
            typist.Expect("kouen, then an exclamation mark", first + "！", () => { Keys("kouen"); Convert(); Symbols("!"); });
            typist.Expect("kouen, down, a comma and kyou", second + "、きょう", () => { Keys("kouen"); Convert(); Repeat(System.Windows.Forms.Keys.Down, 1); Symbols(",kyou"); });
            string running = Pick("kouen, then ha without Enter", () => Keys("ha"));
            Check(running == first + "は", "typing on settles the candidate and starts the next word");

            typist.Expect("kyou, never converted", "きょう", () => Keys("kyou"));
            Check(LastRequest("commit").Contains("(reading 3, text 3, "), $"the engine hears of that too: {LastRequest("commit")}");
        }

        using (var typist = new Typist(rich: true))
        {
            typist.Expect("kyou in a RichEdit", "きょう", () => Keys("kyou"));
            typist.Clear();
            Keys("kawa");
            Press(System.Windows.Forms.Keys.Enter);
            Pump(300);
            Keys("hashi");
            Convert();
            Check(LastRequest("convert").Contains("(reading 2, preceding 2, "), $"the text before it goes along: {LastRequest("convert")}");
            Press(System.Windows.Forms.Keys.Enter);
            Pump(300);
            Press(System.Windows.Forms.Keys.Enter);
            Keys("hashi");
            Convert();
            Check(LastRequest("convert").Contains("(reading 2, preceding 0, "), $"but not across a line break: {LastRequest("convert")}");
            Press(System.Windows.Forms.Keys.Enter);
            Pump(300);
        }
    }

    /// What is on the screen, for a person to look at.
    static void Photograph(string name)
    {
        if (Environment.GetEnvironmentVariable("OHAGEY_SCREENSHOTS") is not string folder) return;
        Directory.CreateDirectory(folder);
        var screen = Screen.PrimaryScreen!.Bounds;
        using var picture = new System.Drawing.Bitmap(screen.Width, screen.Height);
        using (var graphics = System.Drawing.Graphics.FromImage(picture))
            graphics.CopyFromScreen(screen.Location, System.Drawing.Point.Empty, screen.Size);
        picture.Save(Path.Combine(folder, name + ".png"));
    }

    static void Click(int x, int y)
    {
        Native32.SetCursorPos(x, y);
        Pump(100);
        Native32.mouse_event(2 /* left down */, 0, 0, 0, 0);
        Native32.mouse_event(4 /* left up */, 0, 0, 0, 0);
        Pump(300);
    }

    /// Where the list of candidates is, and that it can be clicked.
    static void Listing(bool rich)
    {
        using var typist = new Typist(rich);
        string name = rich ? "rich" : "plain";
        var screen = Screen.PrimaryScreen!.WorkingArea;
        typist.MoveTo(screen.Left + 100, screen.Top + 40);

        string third = typist.Try("kouen, the digit 3", () => { Keys("kouen"); Convert(); Symbols("3"); });
        Check(typist.Candidates is null, "no list when there is nothing to choose from");

        string clicked = typist.Try("kouen, a click on the third", () =>
        {
            Keys("kouen");
            Convert();
            Photograph(name + "-below");
            var text = typist.FirstCharacter;
            Check(typist.Candidates is not null, "converting shows the list");
            if (typist.Candidates is not { } list) return;
            Check(list.Top >= text.Top && list.Top <= text.Bottom + 12 && Math.Abs(list.Left - text.Left) <= 12,
                  $"it is right below the text (list {list}, text {text})");
            Click(list.Left + list.Width / 2, list.Top + list.Height / 4);  // of ten rows
            Check(typist.Session.HasFocus, "a click leaves the application in front");
            Check(typist.Candidates is null, "and is the end of the list");
        });
        Check(clicked == third && third != "", "a click takes that candidate");

        typist.Try("kouen, the last page", () =>
        {
            Keys("kouen");
            Convert();
            var before = typist.Candidates;
            Repeat(System.Windows.Forms.Keys.PageDown, 6);
            Photograph(name + "-last-page");
            Check(typist.Candidates == before, $"another page changes neither its size nor its place ({typist.Candidates})");
            Press(System.Windows.Forms.Keys.Escape);
            Pump(200);
            Check(typist.Candidates is null, "escape closes it");
        });

        typist.MoveTo(screen.Left + 100, screen.Bottom - 90);
        typist.Try("kouen, at the bottom of the screen", () =>
        {
            Keys("kouen");
            Convert();
            Photograph(name + "-above");
            var text = typist.FirstCharacter;
            Check(typist.Candidates is { } list && list.Bottom <= text.Top + 4 && list.Top >= screen.Top,
                  $"it is above the text (list {typist.Candidates}, text {text})");
        });
    }

    [STAThread]
    static int Main(string[] arguments)
    {
        Console.OutputEncoding = System.Text.Encoding.UTF8;

        switch (arguments.FirstOrDefault())
        {
            case "unset": return Run(() => Mode("with no conversion mode set", null));
            case "stale": return Run(() => Mode("after an input method that left it alphanumeric", 0));
            case "type": return Run(Typing);
            case "edit": return Run(Editing);
            case "choose": return Run(Choosing);
            case "list": return Run(() => Listing(rich: false));
            case "list-rich": return Run(() => Listing(rich: true));
        }

        // A process each, like an application. A second thread in the same
        // process does open, but its conversion mode does not follow
        // (2026-12-28, not explained), and that is not what this is about.
        List<string> cases = ["unset", "stale"];
        if (arguments.Contains("--type")) cases.AddRange(["type", "edit", "choose", "list", "list-rich"]);
        int failed = cases.Count(name =>
        {
            Console.WriteLine($"── {name}");
            using var child = System.Diagnostics.Process.Start(
                new System.Diagnostics.ProcessStartInfo(Environment.ProcessPath!, name) { UseShellExecute = false })!;
            if (!child.WaitForExit(150_000)) { child.Kill(); Console.WriteLine($"  [FAIL] {name}: no answer in 150 seconds"); }
            child.WaitForExit();
            return child.ExitCode != 0;
        });
        Console.WriteLine(failed == 0 ? "ALL PASSED" : $"FAILED ({failed} of {cases.Count} cases)");
        return failed == 0 ? 0 : 1;
    }

    static int Run(Action body)
    {
        try { body(); } catch (Exception e) { Check(false, e.Message); }
        return failures == 0 ? 0 : 1;
    }
}

// Only the methods up to the last one used; the order is the vtable's.

[ComImport, Guid("aa80e801-2021-11d2-93e0-0060b067b86e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfThreadMgr
{
    void Activate(out uint client);
    void Deactivate();
    void CreateDocumentMgr(out ITfDocumentMgr document);
    void EnumDocumentMgrs(out IntPtr documents);
    void GetFocus(out IntPtr document);
    void SetFocus(ITfDocumentMgr document);
    void AssociateFocus(IntPtr window, ITfDocumentMgr document, out IntPtr previous);
    void IsThreadFocus(out int focus);
}

[ComImport, Guid("aa80e7f4-2021-11d2-93e0-0060b067b86e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfDocumentMgr
{
    void CreateContext(uint client, uint flags, IntPtr store, out IntPtr context, out uint cookie);
    void Push(IntPtr context);
}

[ComImport, Guid("7dcf57ac-18ad-438b-824d-979bffb74b7c"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfCompartmentMgr
{
    void GetCompartment(ref Guid id, out ITfCompartment compartment);
}

[ComImport, Guid("bb08f7a9-607a-4384-8623-056892b64371"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfCompartment
{
    [PreserveSig] int SetValue(uint client, [In] ref object value);
    [PreserveSig] int GetValue(out object? value);
}

/// INPUT for a keyboard event, with the union's padding.
[StructLayout(LayoutKind.Explicit, Size = 40)]
struct INPUT
{
    [FieldOffset(0)] public uint Type;
    [FieldOffset(8)] public ushort Key;
    [FieldOffset(10)] public ushort Scan;
    [FieldOffset(12)] public uint Flags;
}

[StructLayout(LayoutKind.Sequential)]
struct RECT { public int Left, Top, Right, Bottom; }

static class Native32
{
    public delegate bool WindowCallback(nint window, nint parameter);
    [DllImport("user32.dll")] public static extern bool EnumThreadWindows(uint thread, WindowCallback callback, nint parameter);
    [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] public static extern int GetWindowLongW(nint window, int index);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(nint window);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(nint window, out RECT rectangle);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, uint x, uint y, uint data, nuint extra);
    [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint type);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int ToUnicode(uint key, uint scan, byte[] state, [Out] char[] text, int size, uint flags);
    [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, nuint extra);
    [DllImport("user32.dll")] public static extern short VkKeyScanW(char character);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern nint SendMessageW(nint window, uint message, nint wParam, nint lParam);
}

[StructLayout(LayoutKind.Sequential)]
struct Profile
{
    public uint Type;
    public ushort Language;
    public Guid Clsid, Id, Category;
    public IntPtr Substitute;
    public uint Capabilities;
    public IntPtr Layout;
    public uint Flags;
}

[ComImport, Guid("71c6e74c-0f28-11d8-a82a-00065b84435c"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfInputProcessorProfileMgr
{
    [PreserveSig] int ActivateProfile(uint type, ushort language, ref Guid service, ref Guid profile, IntPtr layout, uint flags);
    void DeactivateProfile();
    void GetProfile();
    void EnumProfiles();
    void ReleaseInputProcessor();
    void RegisterProfile();
    void UnregisterProfile();
    [PreserveSig] int GetActiveProfile(ref Guid category, out Profile profile);
}
