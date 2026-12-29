//! The text service: what TSF creates, activates and calls.

use std::cell::Cell;
use std::rc::{Rc, Weak};

use ohagey_core::keys::{self, Action, Key, Phase};
use windows::Win32::Foundation::{E_NOINTERFACE, LPARAM, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardState, MAPVK_VK_TO_VSC, MapVirtualKeyW, ToUnicode, VK_CAPITAL, VK_CONTROL, VK_KANJI, VK_MENU,
    VK_OEM_ATTN, VK_OEM_AUTO, VK_OEM_ENLW, VK_PACKET, VK_SHIFT, VK_SPACE,
};
use windows::Win32::UI::TextServices::*;
use windows::core::{BOOL, BSTR, GUID, IUnknown, IUnknownImpl, Interface, Ref, Result, implement};

use crate::apartment::{Apartment, Slot};
use crate::attributes;
use crate::bar::LanguageBar;
use crate::document::{Edit, edit, read};
use crate::guard::guarded;
use crate::ids::{ATTRIBUTE_INPUT, FULL_WIDTH, KEY_MODE, KEY_WIDTH, NAME, SERVICE};
use crate::list::Ask;
use crate::log::{self, log};
use crate::mode::{Mode, OPEN, WATCHED};
use crate::register::categories;
use crate::typing::Typist;

/// 半角/全角 and 英数, under every name that keyboard drivers give them. The
/// modifiers are ones that make no difference to what the key means.
const MODE_KEYS: [(u16, u32); 7] = [
    (VK_KANJI.0, 0),
    (VK_OEM_AUTO.0, 0),
    (VK_OEM_ENLW.0, 0),
    (VK_OEM_ATTN.0, 0),
    (VK_OEM_ATTN.0, TF_MOD_SHIFT),
    (VK_CAPITAL.0, 0),
    (VK_CAPITAL.0, TF_MOD_SHIFT),
];
const WIDTH_KEYS: [(u16, u32); 1] = [(VK_SPACE.0, TF_MOD_SHIFT)];

/// Takes back something that Windows was told, when dropped.
struct Undo(Option<Box<dyn FnOnce()>>);

impl Undo {
    fn new(undo: impl FnOnce() + 'static) -> Self {
        Self(Some(Box::new(undo)))
    }
}

impl Drop for Undo {
    fn drop(&mut self) {
        if let Some(undo) = self.0.take() {
            undo();
        }
    }
}

/// Everything there is between `Activate` and `Deactivate`.
struct Session {
    threads: ITfThreadMgr,
    client: u32,
    mode: Rc<Mode>,
    bar: LanguageBar,
    typist: Typist,
    /// What to take back at the end.
    told: Cell<Vec<Undo>>,
    /// Listens to the document that has the focus.
    listening: Cell<Vec<Undo>>,
}

#[implement(
    ITfTextInputProcessorEx,
    ITfThreadMgrEventSink,
    ITfThreadFocusSink,
    ITfTextEditSink,
    ITfTextLayoutSink,
    ITfKeyEventSink,
    ITfCompositionSink,
    ITfCompartmentEventSink,
    ITfActiveLanguageProfileNotifySink,
    ITfDisplayAttributeProvider,
    ITfFunctionProvider,
    ITfFnGetPreferredTouchKeyboardLayout,
    Agile = false
)]
pub struct TextService {
    session: Apartment<Slot<Rc<Session>>>,
}

impl TextService {
    pub fn create() -> IUnknown {
        Self { session: Apartment::new(Slot::default()) }.into()
    }

    /// Nothing unless activated.
    fn session(&self) -> Result<Option<Rc<Session>>> {
        Ok(self.session.get()?.get())
    }
}

// SAFETY, for every `unsafe` below: TSF passes live objects and valid pointers,
// and what we pass outlives the call.

fn advise<S: Interface>(source: &impl Interface, sink: &S) -> Result<Undo> {
    let sink: IUnknown = sink.cast()?;
    let source: ITfSource = source.cast()?;
    let cookie = unsafe { source.AdviseSink(&S::IID, &sink)? };
    Ok(Undo::new(move || {
        let _ = unsafe { source.UnadviseSink(cookie) };
    }))
}

impl Session {
    fn start(
        service: &TextService_Impl,
        threads: &ITfThreadMgr,
        client: u32,
        secure: bool,
    ) -> Result<Rc<Self>> {
        log::identify();

        let attribute = unsafe { categories()?.RegisterGUID(&ATTRIBUTE_INPUT)? };
        let mode = Rc::new(Mode::new(threads, client)?);
        mode.start();
        let bar = LanguageBar::new(threads, &mode, secure)?;
        let session = Rc::new_cyclic(|session: &Weak<Self>| Self {
            threads: threads.clone(),
            client,
            bar,
            mode,
            typist: {
                let session = session.clone();
                let ask = move |ask| {
                    if let Some(session) = session.upgrade() {
                        session.answer(ask);
                    }
                };
                Typist::new(threads, attribute, !secure, Rc::new(ask))
            },
            told: Cell::default(),
            listening: Cell::default(),
        });
        // From here on dropping `told` takes back as much as was done.
        let mut told = vec![];
        let result = session.tell(service, &mut told);
        session.told.set(told);
        if let Err(error) = result {
            log!("activate: {}", error.code());
            session.stop();
            return Err(error);
        }

        // By the time there is something to convert it is listening.
        session.typist.warm_up();
        Ok(session)
    }

    fn tell(self: &Rc<Self>, service: &TextService_Impl, told: &mut Vec<Undo>) -> Result<()> {
        let client = self.client;
        told.push(advise::<ITfThreadMgrEventSink>(&self.threads, &service.to_interface())?);
        told.push(advise::<ITfThreadFocusSink>(&self.threads, &service.to_interface())?);
        told.push(advise::<ITfActiveLanguageProfileNotifySink>(&self.threads, &service.to_interface())?);
        for id in WATCHED {
            let compartment = unsafe { self.mode.compartments().GetCompartment(&id)? };
            told.push(advise::<ITfCompartmentEventSink>(&compartment, &service.to_interface())?);
        }

        let keys: ITfKeystrokeMgr = self.threads.cast()?;
        unsafe { keys.AdviseKeyEventSink(client, &service.to_interface::<ITfKeyEventSink>(), true)? };
        let undo = keys.clone();
        told.push(Undo::new(move || {
            let _ = unsafe { undo.UnadviseKeyEventSink(client) };
        }));

        let names = [
            (KEY_MODE, "かな/英数の切り替え (半角/全角、英数)", &MODE_KEYS[..]),
            (KEY_WIDTH, "全角/半角 (Shift+Space)", &WIDTH_KEYS[..]),
        ];
        for (id, name, preserved) in names {
            let name: Vec<u16> = name.encode_utf16().collect();
            for &(key, modifiers) in preserved {
                let key = TF_PRESERVEDKEY { uVKey: key.into(), uModifiers: modifiers };
                // One that somebody else holds is no reason to go without the
                // others.
                match unsafe { keys.PreserveKey(client, &id, &key, &name) } {
                    Ok(()) => {
                        let undo = keys.clone();
                        told.push(Undo::new(move || {
                            let _ = unsafe { undo.UnpreserveKey(&id, &key) };
                        }));
                    }
                    Err(error) => log!("key 0x{:X}: {}", key.uVKey, error.code()),
                }
            }
        }

        let single: ITfSourceSingle = self.threads.cast()?;
        let provider = service.to_interface::<ITfFunctionProvider>();
        unsafe { single.AdviseSingleSink(client, &ITfFunctionProvider::IID, &provider)? };
        told.push(Undo::new(move || {
            let _ = unsafe { single.UnadviseSingleSink(client, &ITfFunctionProvider::IID) };
        }));

        self.follow(unsafe { self.threads.GetFocus().ok() }.as_ref(), service);
        Ok(())
    }

    fn stop(self: &Rc<Self>) {
        if let Some(context) = self.typist.context() {
            self.leave(&context);
        }
        drop(self.listening.take());
        // The last first.
        let mut told = self.told.take();
        while let Some(undo) = told.pop() {
            drop(undo);
        }
        self.bar.remove();
        self.mode.stop();
    }

    /// Another document has the focus, or none.
    fn follow(self: &Rc<Self>, document: Option<&ITfDocumentMgr>, service: &TextService_Impl) {
        let context = document.and_then(|document| unsafe { document.GetTop().ok() });
        self.bar.disable(context.is_none());
        // Keys would go on into the one that was left.
        if let (Some(before), Some(now)) = (self.typist.context(), &context)
            && before != *now
        {
            self.leave(&before);
        }
        drop(self.listening.take());
        let Some(context) = context else { return };
        let listening = [
            advise::<ITfTextEditSink>(&context, &service.to_interface()),
            advise::<ITfTextLayoutSink>(&context, &service.to_interface()),
        ];
        self.listening.set(listening.into_iter().flatten().collect());
    }

    /// See `Typist::answer`.
    fn answer(self: &Rc<Self>, ask: Ask) {
        if let Some(context) = self.typist.context() {
            let session = self.clone();
            edit(&context, self.client, move |edit| session.typist.answer(edit, ask));
        }
    }

    fn leave(self: &Rc<Self>, context: &ITfContext) {
        let session = self.clone();
        edit(context, self.client, move |edit| session.typist.leave(edit));
    }

    fn action(&self, key: WPARAM) -> Action {
        if self.mode.is_disabled() || !self.mode.is_on(&OPEN) {
            return Action::Pass;
        }
        keys::decide(read_key(key.0 as u32), self.typist.phase(), self.mode.is_on(&FULL_WIDTH))
    }
}

fn read_key(code: u32) -> Key {
    let mut held = [0; 256];
    let mut typed = [0; 1];
    let typed = unsafe {
        let _ = GetKeyboardState(&mut held);
        let count = ToUnicode(code, MapVirtualKeyW(code, MAPVK_VK_TO_VSC), Some(&held), &mut typed, 0);
        (count == 1).then_some(typed[0])
    };
    let character = typed.and_then(|unit| char::from_u32(unit.into())).filter(|&c| c != '\0');
    // The high half of a packet is the character it carries.
    let code = code as u16;
    let code = if code == VK_PACKET.0 { character.and_then(keys::key_for).unwrap_or(code) } else { code };
    let modified = [VK_SHIFT, VK_CONTROL, VK_MENU].iter().any(|key| held[usize::from(key.0)] & 0x80 != 0);
    Key { code, character, modified }
}

impl TextService_Impl {
    /// A key that fails here goes to the application as if we were not there.
    fn key(
        &self,
        context: Ref<ITfContext>,
        key: WPARAM,
        perform: impl FnOnce(Action) -> bool,
    ) -> Result<BOOL> {
        let eaten = || {
            let Some(session) = self.session()? else { return Ok(false) };
            let action = session.action(key);
            if perform(action) {
                let sink = self.to_interface::<ITfCompositionSink>();
                let client = session.client;
                edit(context.ok()?, client, move |edit| session.typist.perform(edit, action, &sink));
            }
            Ok(action.takes_key())
        };
        Ok(guarded(eaten).unwrap_or(false).into())
    }
}

impl ITfKeyEventSink_Impl for TextService_Impl {
    fn OnSetFocus(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
    /// The application asks first, and does not ask again about a key it is
    /// told to keep. So that is the time to settle what is being typed.
    fn OnTestKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, _: LPARAM) -> Result<BOOL> {
        self.key(context, key, |action| action == Action::CommitAndPass)
    }
    fn OnTestKeyUp(&self, context: Ref<ITfContext>, key: WPARAM, _: LPARAM) -> Result<BOOL> {
        self.key(context, key, |_| false)
    }
    fn OnKeyDown(&self, context: Ref<ITfContext>, key: WPARAM, _: LPARAM) -> Result<BOOL> {
        self.key(context, key, |action| !matches!(action, Action::Pass | Action::Swallow))
    }
    fn OnKeyUp(&self, context: Ref<ITfContext>, key: WPARAM, _: LPARAM) -> Result<BOOL> {
        self.key(context, key, |_| false)
    }
    fn OnPreservedKey(&self, _: Ref<ITfContext>, id: *const GUID) -> Result<BOOL> {
        guarded(|| {
            let switch = match unsafe { *id } {
                KEY_MODE => OPEN,
                KEY_WIDTH => FULL_WIDTH,
                _ => return Ok(false.into()),
            };
            if let Some(session) = self.session()? {
                session.mode.toggle(&switch);
            }
            Ok(true.into())
        })
    }
}

impl ITfTextInputProcessor_Impl for TextService_Impl {
    fn Activate(&self, threads: Ref<ITfThreadMgr>, client: u32) -> Result<()> {
        self.ActivateEx(threads, client, 0)
    }
    fn Deactivate(&self) -> Result<()> {
        guarded(|| {
            if let Some(session) = self.session.get()?.take() {
                session.stop();
            }
            Ok(())
        })
    }
}

impl ITfTextInputProcessorEx_Impl for TextService_Impl {
    fn ActivateEx(&self, threads: Ref<ITfThreadMgr>, client: u32, flags: u32) -> Result<()> {
        guarded(|| {
            let slot = self.session.get()?;
            slot.set(Some(Session::start(self, threads.ok()?, client, flags & TF_TMAE_SECUREMODE != 0)?));
            Ok(())
        })
    }
}

impl ITfThreadMgrEventSink_Impl for TextService_Impl {
    fn OnInitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnUninitDocumentMgr(&self, _: Ref<ITfDocumentMgr>) -> Result<()> {
        Ok(())
    }
    fn OnSetFocus(&self, focused: Ref<ITfDocumentMgr>, _: Ref<ITfDocumentMgr>) -> Result<()> {
        guarded(|| {
            if let Some(session) = self.session()? {
                session.follow(focused.as_ref(), self);
            }
            Ok(())
        })
    }
    fn OnPushContext(&self, _: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }
    fn OnPopContext(&self, _: Ref<ITfContext>) -> Result<()> {
        Ok(())
    }
}

impl ITfTextEditSink_Impl for TextService_Impl {
    fn OnEndEdit(&self, context: Ref<ITfContext>, cookie: u32, record: Ref<ITfEditRecord>) -> Result<()> {
        guarded(|| {
            let Some(session) = self.session()? else { return Ok(()) };
            let context = context.ok()?;
            if unsafe { record.ok()?.GetSelectionStatus()? }.as_bool()
                && session.typist.is_left(&Edit { context, cookie })
            {
                session.leave(context);
            }
            Ok(())
        })
    }
}

impl ITfTextLayoutSink_Impl for TextService_Impl {
    fn OnLayoutChange(
        &self,
        context: Ref<ITfContext>,
        what: TfLayoutCode,
        _: Ref<ITfContextView>,
    ) -> Result<()> {
        guarded(|| {
            // For every change in the document, so out again quickly.
            if let Some(session) = self.session()?
                && what == TF_LC_CHANGE
                && session.typist.phase() == Phase::Choosing
            {
                let client = session.client;
                read(context.ok()?, client, move |edit| session.typist.moved(edit));
            }
            Ok(())
        })
    }
}

impl ITfThreadFocusSink_Impl for TextService_Impl {
    fn OnSetThreadFocus(&self) -> Result<()> {
        guarded(|| {
            if let Some(session) = self.session()? {
                session.typist.follow_application(true);
            }
            Ok(())
        })
    }
    fn OnKillThreadFocus(&self) -> Result<()> {
        guarded(|| {
            if let Some(session) = self.session()? {
                session.typist.follow_application(false);
            }
            Ok(())
        })
    }
}

impl ITfCompositionSink_Impl for TextService_Impl {
    fn OnCompositionTerminated(&self, cookie: u32, _: Ref<ITfComposition>) -> Result<()> {
        guarded(|| {
            if let Some(session) = self.session()? {
                session.typist.terminated(cookie);
            }
            Ok(())
        })
    }
}

impl ITfCompartmentEventSink_Impl for TextService_Impl {
    fn OnChange(&self, id: *const GUID) -> Result<()> {
        guarded(|| {
            if let Some(session) = self.session()? {
                session.mode.changed(unsafe { &*id });
                session.bar.refresh();
            }
            Ok(())
        })
    }
}

impl ITfActiveLanguageProfileNotifySink_Impl for TextService_Impl {
    fn OnActivated(&self, service: *const GUID, _: *const GUID, activated: BOOL) -> Result<()> {
        guarded(|| {
            if unsafe { *service } == SERVICE
                && let Some(session) = self.session()?
            {
                session.bar.hide(!activated.as_bool());
                if activated.as_bool() {
                    session.mode.follow_conversion();
                }
            }
            Ok(())
        })
    }
}

/// TSF makes a second object to ask this of, one that is never activated.
impl ITfDisplayAttributeProvider_Impl for TextService_Impl {
    fn EnumDisplayAttributeInfo(&self) -> Result<IEnumTfDisplayAttributeInfo> {
        guarded(|| Ok(attributes::all()))
    }
    fn GetDisplayAttributeInfo(&self, id: *const GUID) -> Result<ITfDisplayAttributeInfo> {
        guarded(|| attributes::find(unsafe { &*id }))
    }
}

impl ITfFunctionProvider_Impl for TextService_Impl {
    fn GetType(&self) -> Result<GUID> {
        Ok(SERVICE)
    }
    fn GetDescription(&self) -> Result<BSTR> {
        guarded(|| Ok(NAME.into()))
    }
    fn GetFunction(&self, _: *const GUID, interface: *const GUID) -> Result<IUnknown> {
        guarded(|| {
            if unsafe { *interface } == ITfFnGetPreferredTouchKeyboardLayout::IID {
                self.to_interface::<ITfFnGetPreferredTouchKeyboardLayout>().cast()
            } else {
                Err(E_NOINTERFACE.into())
            }
        })
    }
}

impl ITfFunction_Impl for TextService_Impl {
    fn GetDisplayName(&self) -> Result<BSTR> {
        guarded(|| Ok(NAME.into()))
    }
}

impl ITfFnGetPreferredTouchKeyboardLayout_Impl for TextService_Impl {
    fn GetLayout(&self, kind: *mut TKBLayoutType, layout: *const u16) -> Result<()> {
        guarded(|| {
            // SAFETY: both are the caller's to be written to. The metadata has
            // the second one wrong.
            unsafe {
                kind.write(TKBLT_OPTIMIZED);
                layout.cast_mut().write(TKBL_OPT_JAPANESE_ABC as u16);
            }
            Ok(())
        })
    }
}
