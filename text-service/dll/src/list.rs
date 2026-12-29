//! The candidates as TSF knows them. Some applications, games mostly, draw the
//! list themselves; for the others it is the window in `popup.rs`.

use std::cell::Cell;
use std::rc::Rc;

use ohagey_core::candidates::{Candidates, PAGE};
use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::UI::TextServices::*;
use windows::core::{BOOL, BSTR, ComObject, GUID, Interface, Result, implement};

use crate::apartment::{Apartment, Slot};
use crate::guard::guarded;
use crate::ids::CANDIDATE_LIST;
use crate::log::log;
use crate::popup::Popup;

/// What can be asked of the list from outside of the keyboard.
#[derive(Debug, Clone, Copy)]
pub enum Ask {
    /// Go to this one, by its position in the whole list.
    Select(usize),
    /// Take the one that is chosen.
    Settle,
}

pub type OnAsk = Rc<dyn Fn(Ask)>;

struct State {
    owner: Option<HWND>,
    candidates: Slot<Rc<Candidates>>,
    popup: Slot<Rc<Popup>>,
    text: Cell<Option<RECT>>,
    /// What the application has not been told about yet.
    changed: Cell<u32>,
    ask: OnAsk,
}

#[implement(ITfCandidateListUIElementBehavior, ITfIntegratableCandidateListUIElement, Agile = false)]
struct Element {
    state: Apartment<State>,
}

/// The list, for as long as this exists.
pub struct CandidateList {
    element: ComObject<Element>,
    manager: ITfUIElementMgr,
    id: u32,
    /// We draw it, and not the application.
    is_ours: bool,
}

impl CandidateList {
    pub fn open(
        threads: &ITfThreadMgr,
        owner: Option<HWND>,
        text: Option<RECT>,
        candidates: Candidates,
        ask: OnAsk,
    ) -> Result<Self> {
        let state = State {
            owner,
            candidates: Slot::default(),
            popup: Slot::default(),
            text: Cell::new(text),
            changed: Cell::default(),
            ask,
        };
        state.candidates.set(Some(Rc::new(candidates)));
        let element = ComObject::new(Element { state: Apartment::new(state) });
        let manager: ITfUIElementMgr = threads.cast()?;
        let (mut shown, mut id) = (BOOL(1), 0);
        let behaviour = element.to_interface::<ITfCandidateListUIElementBehavior>();
        // SAFETY: live objects, and places to write to.
        unsafe { manager.BeginUIElement(&behaviour, &mut shown, &mut id)? };
        let list = Self { element, manager, id, is_ours: shown.as_bool() };
        if list.is_ours {
            list.element.state.get()?.show(true)?;
        } else {
            list.tell(
                TF_CLUIE_COUNT
                    | TF_CLUIE_SELECTION
                    | TF_CLUIE_STRING
                    | TF_CLUIE_PAGEINDEX
                    | TF_CLUIE_CURRENTPAGE,
            );
        }
        Ok(list)
    }

    fn tell(&self, changed: u32) {
        if let Ok(state) = self.element.state.get() {
            state.changed.set(changed);
            // SAFETY: the number that TSF gave us.
            let _ = unsafe { self.manager.UpdateUIElement(self.id) };
        }
    }

    pub fn update(&self, candidates: Candidates) {
        let Ok(state) = self.element.state.get() else { return };
        state.candidates.set(Some(Rc::new(candidates.clone())));
        if let Some(popup) = state.popup.get() {
            popup.choose(candidates);
        }
        if !self.is_ours {
            self.tell(TF_CLUIE_SELECTION | TF_CLUIE_CURRENTPAGE);
        }
    }

    pub fn put_beside(&self, text: RECT) {
        let Ok(state) = self.element.state.get() else { return };
        state.text.set(Some(text));
        if let Some(popup) = state.popup.get() {
            popup.put_beside(text);
        }
    }

    /// The application came to the front, or went to the back.
    pub fn follow_application(&self, in_front: bool) {
        if self.is_ours
            && let Ok(state) = self.element.state.get()
            && let Err(error) = state.show(in_front)
        {
            log!("candidates: {}", error.code());
        }
    }
}

impl Drop for CandidateList {
    fn drop(&mut self) {
        // First, since the application may hold on to the element.
        if let Ok(state) = self.element.state.get() {
            drop(state.popup.take());
        }
        // SAFETY: the number that TSF gave us.
        let _ = unsafe { self.manager.EndUIElement(self.id) };
    }
}

impl State {
    fn show(&self, visible: bool) -> Result<()> {
        let popup = match self.popup.get() {
            Some(popup) => popup,
            None if !visible => return Ok(()),
            None => {
                let candidates = Candidates::clone(&*self.list()?);
                let ask = self.ask.clone();
                let clicked = Box::new(move |index| {
                    ask(Ask::Select(index));
                    ask(Ask::Settle);
                });
                let popup = Rc::new(Popup::new(self.owner, candidates, clicked)?);
                self.popup.set(Some(popup.clone()));
                popup
            }
        };
        if let Some(text) = self.text.get() {
            popup.put_beside(text);
        }
        popup.show(visible);
        Ok(())
    }

    fn list(&self) -> Result<Rc<Candidates>> {
        self.candidates.get().ok_or_else(|| E_FAIL.into())
    }
}

impl ITfUIElement_Impl for Element_Impl {
    fn GetDescription(&self) -> Result<BSTR> {
        guarded(|| Ok("おはぎー 変換候補".into()))
    }
    fn GetGUID(&self) -> Result<GUID> {
        Ok(CANDIDATE_LIST)
    }
    fn Show(&self, visible: BOOL) -> Result<()> {
        guarded(|| self.state.get()?.show(visible.as_bool()))
    }
    fn IsShown(&self) -> Result<BOOL> {
        guarded(|| Ok(self.state.get()?.popup.get().is_some_and(|popup| popup.is_visible()).into()))
    }
}

impl ITfCandidateListUIElement_Impl for Element_Impl {
    fn GetUpdatedFlags(&self) -> Result<u32> {
        guarded(|| Ok(self.state.get()?.changed.get()))
    }
    fn GetDocumentMgr(&self) -> Result<ITfDocumentMgr> {
        Err(E_NOTIMPL.into())
    }
    fn GetCount(&self) -> Result<u32> {
        guarded(|| Ok(self.state.get()?.list()?.words().len() as u32))
    }
    fn GetSelection(&self) -> Result<u32> {
        guarded(|| Ok(self.state.get()?.list()?.selected() as u32))
    }
    fn GetString(&self, index: u32) -> Result<BSTR> {
        guarded(|| {
            let list = self.state.get()?.list()?;
            let word = list.words().get(index as usize).ok_or(E_INVALIDARG)?;
            Ok(word.as_str().into())
        })
    }
    fn GetPageIndex(&self, starts: *mut u32, room: u32, count: *mut u32) -> Result<()> {
        guarded(|| {
            if count.is_null() {
                return Err(E_INVALIDARG.into());
            }
            let words = self.state.get()?.list()?.words().len();
            // SAFETY: the caller's, with room for as many as it says. It asks
            // for the count alone with no room at all.
            unsafe {
                count.write(words.div_ceil(PAGE) as u32);
                if !starts.is_null() {
                    for (page, start) in (0..words).step_by(PAGE).take(room as usize).enumerate() {
                        starts.add(page).write(start as u32);
                    }
                }
            }
            Ok(())
        })
    }
    /// Pages are what the digit keys can reach, whoever draws them.
    fn SetPageIndex(&self, _: *const u32, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
    fn GetCurrentPage(&self) -> Result<u32> {
        guarded(|| Ok((self.state.get()?.list()?.selected() / PAGE) as u32))
    }
}

impl ITfCandidateListUIElementBehavior_Impl for Element_Impl {
    fn SetSelection(&self, index: u32) -> Result<()> {
        guarded(|| {
            (self.state.get()?.ask)(Ask::Select(index as usize));
            Ok(())
        })
    }
    fn Finalize(&self) -> Result<()> {
        guarded(|| {
            (self.state.get()?.ask)(Ask::Settle);
            Ok(())
        })
    }
    fn Abort(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}

/// For the search box of the Start menu, which arranges itself around the list.
impl ITfIntegratableCandidateListUIElement_Impl for Element_Impl {
    fn SetIntegrationStyle(&self, style: &GUID) -> Result<()> {
        if *style == GUID_INTEGRATIONSTYLE_SEARCHBOX { Ok(()) } else { Err(E_NOTIMPL.into()) }
    }
    fn GetSelectionStyle(&self) -> Result<TfIntegratableCandidateListSelectionStyle> {
        Ok(STYLE_ACTIVE_SELECTION)
    }
    fn OnKeyDown(&self, _: WPARAM, _: LPARAM) -> Result<BOOL> {
        Ok(true.into())
    }
    fn ShowCandidateNumbers(&self) -> Result<BOOL> {
        Ok(true.into())
    }
    fn FinalizeExactCompositionString(&self) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
