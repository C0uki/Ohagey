//! Reading and writing the application's text, which TSF allows only while an
//! edit session is running.

use std::cell::Cell;
use std::mem::ManuallyDrop;

use windows::Win32::Foundation::{E_FAIL, HWND, RECT};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::TextServices::{
    GUID_PROP_ATTRIBUTE, GUID_PROP_LANGID, INSERT_TEXT_AT_SELECTION_FLAGS, ITfComposition,
    ITfCompositionSink, ITfContext, ITfContextComposition, ITfEditSession, ITfEditSession_Impl,
    ITfInsertAtSelection, ITfRange, TF_AE_NONE, TF_ANCHOR_END, TF_ANCHOR_START,
    TF_CONTEXT_EDIT_CONTEXT_FLAGS, TF_DEFAULT_SELECTION, TF_ES_READ, TF_ES_READWRITE, TF_ES_SYNC,
    TF_IAS_QUERYONLY, TF_SELECTION, TF_SELECTIONSTYLE,
};
use windows::core::{Interface, Result, implement};

use crate::apartment::Apartment;
use crate::guard::guarded;
use crate::ids::JAPANESE;
use crate::log::log;

/// How far back to look for what the sentence began with.
const PRECEDING_MAXIMUM: usize = 30;

/// A document, and the permission to touch it.
pub struct Edit<'a> {
    pub context: &'a ITfContext,
    pub cookie: u32,
}

type Body = Box<dyn FnOnce(u32)>;

#[implement(ITfEditSession, Agile = false)]
struct Session {
    body: Apartment<Cell<Option<Body>>>,
}

impl ITfEditSession_Impl for Session_Impl {
    fn DoEditSession(&self, cookie: u32) -> Result<()> {
        guarded(|| {
            if let Some(body) = self.body.get()?.take() {
                body(cookie);
            }
            Ok(())
        })
    }
}

/// Runs `body` with permission to write. At once if the application allows it,
/// otherwise when it does: insisting does not work in Word.
pub fn edit(context: &ITfContext, client: u32, body: impl FnOnce(&Edit) + 'static) {
    request(context, client, TF_ES_READWRITE, body);
}

/// Runs `body` now, with permission to read, or not at all.
pub fn read(context: &ITfContext, client: u32, body: impl FnOnce(&Edit) + 'static) {
    request(context, client, TF_ES_SYNC | TF_ES_READ, body);
}

fn request(
    context: &ITfContext,
    client: u32,
    permission: TF_CONTEXT_EDIT_CONTEXT_FLAGS,
    body: impl FnOnce(&Edit) + 'static,
) {
    let owned = context.clone();
    let body: Body = Box::new(move |cookie| body(&Edit { context: &owned, cookie }));
    let session: ITfEditSession = Session { body: Apartment::new(Cell::new(Some(body))) }.into();
    // SAFETY: live objects.
    let asked = unsafe { context.RequestEditSession(client, &session, permission) };
    if let Err(error) = asked.and_then(|granted| granted.ok()) {
        log!("edit session: {}", error.code());
    }
}

// SAFETY, for every `unsafe` below: live objects, buffers that carry their own
// length, and a cookie that is good for as long as the `Edit` exists.
impl Edit<'_> {
    /// Where the caret is, or what is selected.
    fn selection(&self) -> Result<ITfRange> {
        let mut selection = [TF_SELECTION::default()];
        let mut count = 0;
        unsafe { self.context.GetSelection(self.cookie, TF_DEFAULT_SELECTION, &mut selection, &mut count)? };
        let [selection] = selection;
        ManuallyDrop::into_inner(selection.range).ok_or_else(|| E_FAIL.into())
    }

    fn put_caret_after(&self, range: &ITfRange) -> Result<()> {
        let end = unsafe { range.Clone()? };
        unsafe { end.Collapse(self.cookie, TF_ANCHOR_END)? };
        let style = TF_SELECTIONSTYLE { ase: TF_AE_NONE, fInterimChar: false.into() };
        let mut selection = [TF_SELECTION { range: ManuallyDrop::new(Some(end)), style }];
        let result = unsafe { self.context.SetSelection(self.cookie, &selection) };
        unsafe { ManuallyDrop::drop(&mut selection[0].range) };
        result
    }

    /// Replaces the selection, and puts the caret after it.
    pub fn insert(&self, text: &str) -> Result<()> {
        let range = self.selection()?;
        self.write(&range, text)?;
        self.put_caret_after(&range)
    }

    fn write(&self, range: &ITfRange, text: &str) -> Result<()> {
        let text: Vec<u16> = text.encode_utf16().collect();
        unsafe { range.SetText(self.cookie, 0, &text) }
    }
}

/// The text that is still being typed.
pub struct Composition(ITfComposition);

impl Composition {
    /// Where the caret is.
    pub fn start(edit: &Edit, sink: &ITfCompositionSink) -> Result<Self> {
        let insert: ITfInsertAtSelection = edit.context.cast()?;
        let compositions: ITfContextComposition = edit.context.cast()?;
        let only_ask: INSERT_TEXT_AT_SELECTION_FLAGS = TF_IAS_QUERYONLY;
        unsafe {
            let range = insert.InsertTextAtSelection(edit.cookie, only_ask, &[])?;
            compositions.StartComposition(edit.cookie, &range, sink).map(Self)
        }
    }

    pub fn context(&self) -> Result<ITfContext> {
        unsafe { self.0.GetRange()?.GetContext() }
    }

    /// Replaces all of it. `attribute` is how it looks.
    pub fn show(&self, edit: &Edit, text: &str, attribute: u32) -> Result<()> {
        let range = unsafe { self.0.GetRange()? };
        edit.write(&range, text)?;
        // Neither is worth losing the text over.
        for (property, value) in
            [(GUID_PROP_LANGID, i32::from(JAPANESE)), (GUID_PROP_ATTRIBUTE, attribute as i32)]
        {
            let set = unsafe {
                edit.context
                    .GetProperty(&property)
                    .and_then(|property| property.SetValue(edit.cookie, &range, &VARIANT::from(value)))
            };
            if let Err(error) = set {
                log!("composition: property {}", error.code());
            }
        }
        edit.put_caret_after(&range)
    }

    /// Leaves the text as it stands, as the application's own.
    pub fn end(&self, edit: &Edit) -> Result<()> {
        // Ending it matters more than how it looks.
        let _ = self.clear_look(edit.cookie);
        unsafe { self.0.EndComposition(edit.cookie) }
    }

    pub fn clear_look(&self, cookie: u32) -> Result<()> {
        unsafe {
            let range = self.0.GetRange()?;
            range.GetContext()?.GetProperty(&GUID_PROP_ATTRIBUTE)?.Clear(cookie, &range)
        }
    }

    pub fn erase(&self, edit: &Edit) -> Result<()> {
        unsafe { self.0.GetRange()?.SetText(edit.cookie, 0, &[]) }
    }

    /// The window that it is in, if the application says.
    pub fn window(&self, edit: &Edit) -> Option<HWND> {
        unsafe { edit.context.GetActiveView().and_then(|view| view.GetWnd()).ok() }
            .filter(|window| !window.is_invalid())
    }

    /// Where it is on the screen. An application that has not arranged it yet
    /// cannot say, and tells `ITfTextLayoutSink` when it can.
    pub fn area(&self, edit: &Edit) -> Result<RECT> {
        let mut area = RECT::default();
        let mut clipped = false.into();
        unsafe {
            let range = self.0.GetRange()?;
            edit.context.GetActiveView()?.GetTextExt(edit.cookie, &range, &mut area, &mut clipped)?;
        }
        Ok(area)
    }

    /// Whether the selection lies inside. True if it cannot be told.
    pub fn holds_caret(&self, edit: &Edit) -> bool {
        let check = || unsafe {
            let own = self.0.GetRange()?;
            let selection = edit.selection()?;
            Result::Ok(
                own.CompareStart(edit.cookie, &selection, TF_ANCHOR_START)? <= 0
                    && own.CompareEnd(edit.cookie, &selection, TF_ANCHOR_END)? >= 0,
            )
        };
        check().unwrap_or(true)
    }

    /// What is written before it on the same line (decision 0034). The line
    /// above is another sentence, and not one to go on from.
    pub fn preceding(&self, edit: &Edit) -> String {
        let mut text = [0; PRECEDING_MAXIMUM];
        let mut read = 0;
        let mut look = || unsafe {
            let before = self.0.GetRange()?.Clone()?;
            before.Collapse(edit.cookie, TF_ANCHOR_START)?;
            // It moves less at the top of the document. How far, or in which
            // sign it says so, does not matter: `GetText` knows.
            let mut moved = 0;
            before.ShiftStart(edit.cookie, -(PRECEDING_MAXIMUM as i32), &mut moved, std::ptr::null())?;
            before.GetText(edit.cookie, 0, &mut text, &mut read)?;
            log!("preceding: moved {moved}, fetched {read}");
            Result::Ok(())
        };
        if let Err(error) = look() {
            log!("preceding: {}", error.code());
            return String::new();
        }
        let text = String::from_utf16_lossy(&text[..text.len().min(read as usize)]);
        let line = text.rsplit(['\r', '\n']).next().unwrap_or_default();
        // Cut in the middle of a character outside the BMP.
        line.trim_start_matches(char::REPLACEMENT_CHARACTER).to_owned()
    }
}
