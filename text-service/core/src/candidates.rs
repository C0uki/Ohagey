//! The list to choose from, and which one is chosen.

use crate::keys::Move;

/// As many as the digit keys can name: 1 to 9, then 0.
pub const PAGE: usize = 10;

/// Never empty: with nothing to choose from there is no list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidates {
    words: Vec<String>,
    selected: usize,
}

impl Candidates {
    pub fn new(words: Vec<String>) -> Option<Self> {
        (!words.is_empty()).then_some(Self { words, selected: 0 })
    }

    pub fn words(&self) -> &[String] {
        &self.words
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    pub fn word(&self) -> &str {
        &self.words[self.selected]
    }

    /// The words that are showing, and where they start in the whole list.
    pub fn page(&self) -> (usize, &[String]) {
        let first = self.selected / PAGE * PAGE;
        (first, &self.words[first..self.words.len().min(first + PAGE)])
    }

    /// The list stops at both ends rather than going round.
    pub fn step(&mut self, step: Move) {
        let last = self.words.len() - 1;
        let page = self.selected / PAGE;
        self.selected = match step {
            Move::Up => self.selected.saturating_sub(1),
            Move::Down => (self.selected + 1).min(last),
            Move::PageUp if page == 0 => self.selected,
            Move::PageUp => self.selected - PAGE,
            Move::PageDown if page == last / PAGE => self.selected,
            Move::PageDown => (self.selected + PAGE).min(last),
            Move::First => 0,
            Move::Last => last,
        };
    }

    /// Selects by position on the page that is showing. False if there is
    /// nothing there.
    pub fn choose(&mut self, position: usize) -> bool {
        position < PAGE && self.select(self.page().0 + position)
    }

    /// The same, by position in the whole list.
    pub fn select(&mut self, index: usize) -> bool {
        let exists = index < self.words.len();
        if exists {
            self.selected = index;
        }
        exists
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(count: usize) -> Candidates {
        Candidates::new((0..count).map(|n| n.to_string()).collect()).expect("not empty")
    }

    fn after(count: usize, steps: &[Move]) -> usize {
        let mut list = list(count);
        steps.iter().for_each(|step| list.step(*step));
        list.selected()
    }

    #[test]
    fn nothing_to_choose_from_is_no_list() {
        assert_eq!(Candidates::new(vec![]), None);
    }

    #[test]
    fn it_moves_by_one_and_stops_at_the_ends() {
        assert_eq!(after(3, &[Move::Down]), 1);
        assert_eq!(after(3, &[Move::Down, Move::Down, Move::Up]), 1);
        assert_eq!(after(3, &[Move::Up]), 0);
        assert_eq!(after(3, &[Move::Down; 5]), 2);
        assert_eq!(after(25, &[Move::Last]), 24);
        assert_eq!(after(25, &[Move::Last, Move::First]), 0);
    }

    #[test]
    fn a_page_keeps_the_row() {
        assert_eq!(after(50, &[Move::Down, Move::PageDown]), 11);
        assert_eq!(after(50, &[Move::Down, Move::PageDown, Move::PageUp]), 1);
        assert_eq!(after(50, &[Move::Down, Move::PageUp]), 1, "already the first page");
        assert_eq!(after(13, &[Move::Down, Move::Down, Move::Down, Move::Down, Move::PageDown]), 12);
        assert_eq!(after(13, &[Move::PageDown, Move::PageDown]), 10, "already the last page");
    }

    #[test]
    fn a_digit_names_a_row_of_the_page() {
        let mut list = list(13);
        assert!(list.choose(2));
        assert_eq!(list.word(), "2");
        list.step(Move::PageDown);
        assert!(list.choose(0));
        assert_eq!(list.word(), "10");
        assert!(!list.choose(3), "the last page has three");
        assert_eq!(list.page(), (10, &["10", "11", "12"].map(String::from)[..]));
        assert_eq!(list.word(), "10");
    }
}
