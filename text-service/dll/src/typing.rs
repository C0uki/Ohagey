//! What is being typed, and what each action does to it.

use std::cell::Cell;

use ohagey_core::buffer::Buffer;
use ohagey_core::candidates::Candidates;
use ohagey_core::keys::{Action, Phase};
use windows::Win32::UI::TextServices::{ITfCompositionSink, ITfContext};
use windows::core::Result;

use crate::document::{Composition, Edit};
use crate::engine::Engine;
use crate::log::log;

/// One value, so that nothing else has to agree with it about whether there is
/// a composition or a list of candidates.
#[derive(Default)]
enum Typing {
    #[default]
    Idle,
    Composing(Composition, Buffer),
    Choosing(Composition, Buffer, Candidates),
}

pub struct Typist {
    /// Out of here while something is being done to it. A call back from
    /// Windows in the meantime, or anything after a fault, finds nobody typing.
    typing: Cell<Typing>,
    engine: Engine,
    /// How text looks while it is being typed.
    attribute: u32,
    /// Not on the sign-in screen, whatever the setting says (decision 0025).
    learn: bool,
}

impl Typist {
    pub fn new(attribute: u32, learn: bool) -> Self {
        Self { typing: Cell::default(), engine: Engine::default(), attribute, learn }
    }

    pub fn warm_up(&self) {
        self.engine.warm_up();
    }

    fn look<T>(&self, at: impl FnOnce(&Typing) -> T) -> T {
        let typing = self.typing.take();
        let seen = at(&typing);
        self.typing.set(typing);
        seen
    }

    pub fn phase(&self) -> Phase {
        self.look(|typing| match typing {
            Typing::Idle => Phase::Idle,
            Typing::Composing(..) => Phase::Composing,
            Typing::Choosing(..) => Phase::Choosing,
        })
    }

    pub fn perform(&self, edit: &Edit, action: Action, sink: &ITfCompositionSink) {
        let typing = self.next(edit, action, sink, self.typing.take());
        self.typing.set(typing);
    }

    fn next(&self, edit: &Edit, action: Action, sink: &ITfCompositionSink, typing: Typing) -> Typing {
        match (action, typing) {
            (Action::Input(c), Typing::Composing(composition, mut buffer)) => {
                if composition.holds_caret(edit) {
                    buffer.push(c);
                    self.show(edit, &composition, &buffer.display());
                }
                Typing::Composing(composition, buffer)
            }
            (Action::Input(c), typing) => {
                self.settle(edit, typing);
                let Some(composition) = noted("start", Composition::start(edit, sink)) else {
                    return Typing::Idle;
                };
                let mut buffer = Buffer::default();
                buffer.push(c);
                self.show(edit, &composition, &buffer.display());
                Typing::Composing(composition, buffer)
            }
            (Action::Insert(c), typing) => {
                self.settle(edit, typing);
                noted("insert", edit.insert(c.encode_utf8(&mut [0; 4])));
                Typing::Idle
            }
            (Action::Commit | Action::CommitAndPass, typing) => {
                self.settle(edit, typing);
                Typing::Idle
            }
            (Action::Backspace, Typing::Composing(composition, mut buffer)) => {
                buffer.backspace();
                if buffer.is_empty() {
                    discard(edit, &composition);
                    return Typing::Idle;
                }
                self.show(edit, &composition, &buffer.display());
                Typing::Composing(composition, buffer)
            }
            (Action::Cancel, Typing::Composing(composition, _) | Typing::Choosing(composition, ..)) => {
                discard(edit, &composition);
                Typing::Idle
            }
            (Action::Convert, Typing::Composing(composition, buffer)) => {
                let words = self.engine.convert(&buffer.reading(), &composition.preceding(edit));
                match Candidates::new(words) {
                    Some(candidates) => Typing::Choosing(composition, buffer, candidates),
                    None => Typing::Composing(composition, buffer),
                }
            }
            (Action::Move(step), Typing::Choosing(composition, buffer, mut candidates)) => {
                candidates.step(step);
                Typing::Choosing(composition, buffer, candidates)
            }
            (Action::Choose(position), Typing::Choosing(composition, buffer, mut candidates)) => {
                let exists = candidates.choose(position);
                let typing = Typing::Choosing(composition, buffer, candidates);
                if !exists {
                    return typing;
                }
                self.settle(edit, typing);
                Typing::Idle
            }
            // The application may run an action late, when it no longer fits.
            (_, typing) => typing,
        }
    }

    /// Ends it with the chosen candidate, or the kana if none was asked for,
    /// and tells the engine (decisions 0024, 0025).
    fn settle(&self, edit: &Edit, typing: Typing) {
        let (composition, buffer, text) = match typing {
            Typing::Idle => return,
            Typing::Composing(composition, buffer) => {
                let text = buffer.display();
                (composition, buffer, text)
            }
            Typing::Choosing(composition, buffer, candidates) => {
                self.show(edit, &composition, candidates.word());
                (composition, buffer, candidates.word().to_owned())
            }
        };
        noted("end", composition.end(edit));
        self.engine.commit(&buffer.reading(), &text, self.learn);
    }

    fn show(&self, edit: &Edit, composition: &Composition, text: &str) {
        noted("show", composition.show(edit, text, self.attribute));
    }

    /// Whether the caret was moved out of what is being typed.
    pub fn is_left(&self, edit: &Edit) -> bool {
        self.look(|typing| match typing {
            Typing::Idle => false,
            Typing::Composing(composition, _) | Typing::Choosing(composition, ..) => {
                !composition.holds_caret(edit)
            }
        })
    }

    /// Lets go of it as it stands.
    pub fn leave(&self, edit: &Edit) {
        if let Typing::Composing(composition, _) | Typing::Choosing(composition, ..) = self.typing.take() {
            noted("leave", composition.end(edit));
        }
    }

    /// The application ended it. What was typed stays where it is.
    pub fn terminated(&self, cookie: u32) {
        if let Typing::Composing(composition, _) | Typing::Choosing(composition, ..) = self.typing.take() {
            noted("terminated", composition.clear_look(cookie));
        }
    }

    /// The document it is in.
    pub fn context(&self) -> Option<ITfContext> {
        self.look(|typing| match typing {
            Typing::Idle => None,
            Typing::Composing(composition, _) | Typing::Choosing(composition, ..) => {
                composition.context().ok()
            }
        })
    }
}

fn discard(edit: &Edit, composition: &Composition) {
    noted("erase", composition.erase(edit));
    noted("end", composition.end(edit));
}

fn noted<T>(what: &str, result: Result<T>) -> Option<T> {
    result.inspect_err(|error| log!("composition: {what} {}", error.code())).ok()
}
