// Checks the *installed* Ohagey's input mode, and which keys it takes (decision 0033).
//
//     dotnet run --project tsf\Ohagey\tools\tip-mode              the mode
//     dotnet run --project tsf\Ohagey\tools\tip-mode -- --keys    and the keys
//
// Loads the registered DLL into this process only, the way any application does.
// Nothing is typed: keys are offered to the text service through
// ITfKeystrokeMgr::TestKeyDown, which asks "would you take this?" and stops there.
//
// --keys opens a window and needs it to be in front, because TSF offers keys to
// nobody in a thread without the focus -- not to other IMEs either. That makes
// it a test for CI rather than for a machine somebody is using.
//
// C# although the rest of tools/ is C++: it runs on a machine without Visual
// Studio, which is where the bug it is for was found.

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

        public Session(int? staleConversion)
        {
            threads = Create<ITfThreadMgr>("529a9e6b-6587-4f23-ab9e-9c7d683e3c50");
            // Before Activate: that is when the default input method, which may
            // be Ohagey, starts and reads it.
            if (staleConversion is int value) Set(Conversion, value, 0);
            threads.Activate(out client);
            if (staleConversion is int again) Set(Conversion, again, client);

            threads.CreateDocumentMgr(out ITfDocumentMgr document);
            document.CreateContext(client, 0, IntPtr.Zero, out IntPtr context, out _);
            document.Push(context);
            threads.SetFocus(document);

            var profiles = Create<ITfInputProcessorProfileMgr>("33c53a50-f456-4884-b049-85fd643ecfed");
            int hr = profiles.ActivateProfile(1, 0x0411, ref clsid, ref profile, IntPtr.Zero, 0x10000000 /* for this process */);
            Pump(400);

            Guid keyboards = new("34745c63-b2f0-4784-8b67-5e12c8701a31");
            profiles.GetActiveProfile(ref keyboards, out Profile active);
            if (hr != 0 || active.Clsid != clsid) throw new Exception($"could not activate Ohagey (0x{hr:X8})");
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

        public bool Takes(int virtualKey, char packet = '\0')
        {
            ((ITfKeystrokeMgr)threads).TestKeyDown((IntPtr)(virtualKey | (packet << 16)), (IntPtr)1, out int eaten);
            return eaten != 0;
        }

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

    static void Keys()
    {
        using var window = new Form { Text = "Ohagey tip-mode", TopMost = true };
        window.Show();
        window.Activate();
        Pump(500);

        using var session = new Session(null);
        session.Kana = true;
        Check(session.HasFocus, "the window is in front (without that, the rest means nothing)");

        Check(session.Takes('K'), "takes K from a keyboard");

        // What Chrome Remote Desktop sends for text from a phone, and what
        // SendInput sends with KEYEVENTF_UNICODE: no key, only a character.
        const int packet = 0xE7;
        foreach (char letter in "kaz") Check(session.Takes(packet, letter), $"takes '{letter}' sent as a character");
        Check(!session.Takes(packet, '漢'), "leaves a character that is already converted alone");

        session.Kana = false;
        Check(!session.Takes('K') && !session.Takes(packet, 'k'), "takes nothing in A");
    }

    [STAThread]
    static int Main(string[] arguments)
    {
        Console.OutputEncoding = System.Text.Encoding.UTF8;

        switch (arguments.FirstOrDefault())
        {
            case "unset": return Run(() => Mode("with no conversion mode set", null));
            case "stale": return Run(() => Mode("after an input method that left it alphanumeric", 0));
            case "keys": return Run(Keys);
        }

        // A process each, like an application. A second thread in the same
        // process does open, but its conversion mode does not follow
        // (2026-12-28, not explained), and that is not what this is about.
        List<string> cases = ["unset", "stale"];
        if (arguments.Contains("--keys")) cases.Add("keys");
        int failed = cases.Count(name =>
        {
            using var child = System.Diagnostics.Process.Start(
                new System.Diagnostics.ProcessStartInfo(Environment.ProcessPath!, name) { UseShellExecute = false })!;
            if (!child.WaitForExit(30_000)) { child.Kill(); Console.WriteLine($"  [FAIL] {name}: no answer in 30 seconds"); }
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

[ComImport, Guid("aa80e7f0-2021-11d2-93e0-0060b067b86e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface ITfKeystrokeMgr
{
    void AdviseKeyEventSink(uint client, IntPtr sink, int foreground);
    void UnadviseKeyEventSink(uint client);
    void GetForeground(out Guid service);
    void TestKeyDown(IntPtr key, IntPtr flags, out int eaten);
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
