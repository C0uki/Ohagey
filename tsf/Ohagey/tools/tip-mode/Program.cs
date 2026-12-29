// Checks the *installed* Ohagey from inside an application (decision 0033).
//
//     dotnet run --project tsf\Ohagey\tools\tip-mode              the input mode
//     dotnet run --project tsf\Ohagey\tools\tip-mode -- --type    and typing, CI only
//
// Loads the registered DLL into this process, the way any application does. The
// mode is asked for through TSF and nothing is typed.
//
// --type really types, with SendInput, into a window of its own: a reading, the
// conversion, the commit. That goes to whatever is in front, so it refuses to
// run on a machine that is not a CI runner.
//
// C# although the rest of tools/ is C++: the mode check runs on a machine
// without Visual Studio, which is where the bug it is for was found.

using System.Runtime.InteropServices;
using System.Windows.Forms;

static class Program
{
    static readonly Guid OpenClose = new("58273aad-01bb-4164-95c6-755ba0b5162d");
    static readonly Guid Conversion = new("ccf05dd8-4a87-11d7-a6e2-00065b84435c");
    const int Native = 1;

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

    static void Typing()
    {
        if (Environment.GetEnvironmentVariable("GITHUB_ACTIONS") != "true")
            throw new Exception("this types into whatever is in front; it only runs on a CI runner");

        using var window = new Form { Text = "Ohagey tip-mode", TopMost = true, Width = 600, Height = 300 };
        var box = new TextBox { Multiline = true, Dock = DockStyle.Fill, ImeMode = ImeMode.NoControl };
        window.Controls.Add(box);
        window.Show();
        window.Activate();
        box.Focus();
        Pump(500);
        Application.AddMessageFilter(new Recorder());

        using var session = new Session(null, ownDocument: false);
        box.Focus();
        Pump(300);
        Check(session.HasFocus && session.Kana, $"the window is in front and in kana mode ({session})");
        Pump(4000);  // the engine, started by the DLL just now, loads its model

        string Try(string what, Action type)
        {
            box.Clear();
            messages.Clear();
            Pump(100);
            type();
            Pump(300);
            Press(System.Windows.Forms.Keys.Enter);
            Pump(400);
            string text = box.Text.Trim();
            Console.WriteLine($"  {what}: \"{text}\"");
            foreach (string message in messages.Take(3)) Console.WriteLine($"      {message}");
            return text;
        }

        void Convert() { Press(System.Windows.Forms.Keys.Space); Pump(2500); }
        void Keys(string letters) { foreach (char c in letters) Press((Keys)char.ToUpperInvariant(c)); }
        void Characters(string letters) { foreach (char c in letters) SendCharacter(c); }

        Check(Try("kyou from a keyboard", () => Keys("kyou")) == "きょう", "a keyboard gives kana");
        Check(HasKanji(Try("  and converted", () => { Keys("kyou"); Convert(); })), "a keyboard gives kanji");
        Check(HasKanji(Try("  and once more", () => { Keys("tenki"); Convert(); })), "it converts a second time");

        Check(Try("kyou as characters", () => Characters("kyou")) == "きょう", "characters from a remote client give kana");
        Check(HasKanji(Try("  and converted", () => { Characters("kyou"); Convert(); })), "characters from a remote client give kanji");
        Check(HasKanji(Try("  with the space sent as a character too", () => { Characters("tenki "); Pump(2500); })), "so does a space sent that way");
        Check(Try("text the client has converted", () => Characters("漢字")) == "漢字", "text converted on the client arrives as it is");

        session.Kana = false;
        Check(Try("kyou in A, from a keyboard", () => Keys("kyou")) == "kyou", "A leaves a keyboard alone");
        Check(Try("kyou in A, as characters", () => Characters("kyou")) == "kyou", "A leaves characters alone");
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
        }

        // A process each, like an application. A second thread in the same
        // process does open, but its conversion mode does not follow
        // (2026-12-28, not explained), and that is not what this is about.
        List<string> cases = ["unset", "stale"];
        if (arguments.Contains("--type")) cases.Add("type");
        int failed = cases.Count(name =>
        {
            using var child = System.Diagnostics.Process.Start(
                new System.Diagnostics.ProcessStartInfo(Environment.ProcessPath!, name) { UseShellExecute = false })!;
            if (!child.WaitForExit(90_000)) { child.Kill(); Console.WriteLine($"  [FAIL] {name}: no answer in 90 seconds"); }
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

static class Native32
{
    [DllImport("user32.dll", SetLastError = true)] public static extern uint SendInput(uint count, INPUT[] inputs, int size);
    [DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint type);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int ToUnicode(uint key, uint scan, byte[] state, [Out] char[] text, int size, uint flags);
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
