//! Where the candidate window goes: below the text, or above it when there is
//! no room, and never off the screen.

/// In pixels, with the right and the bottom just outside.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

/// The corner for a window of this size. `screen` is what the taskbar leaves.
pub fn beside(text: Area, screen: Area, width: i32, height: i32) -> (i32, i32) {
    let inside = |position: i32, start: i32, end: i32, size: i32| position.min(end - size).max(start);
    let fits = |top: i32| top >= screen.top && top + height <= screen.bottom;
    let (below, above) = (text.bottom, text.top - height);
    let top = if !fits(below) && fits(above) { above } else { below };
    (inside(text.left, screen.left, screen.right, width), inside(top, screen.top, screen.bottom, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area { left: 0, top: 0, right: 1920, bottom: 1040 };

    fn text(left: i32, top: i32) -> Area {
        Area { left, top, right: left + 60, bottom: top + 20 }
    }

    #[test]
    fn below_the_text_unless_there_is_no_room() {
        assert_eq!(beside(text(100, 100), SCREEN, 200, 300), (100, 120));
        assert_eq!(beside(text(100, 720), SCREEN, 200, 300), (100, 740), "just fits");
        assert_eq!(beside(text(100, 721), SCREEN, 200, 300), (100, 421));
    }

    #[test]
    fn never_off_the_screen() {
        assert_eq!(beside(text(1800, 100), SCREEN, 200, 300), (1720, 120));
        assert_eq!(beside(text(-50, 100), SCREEN, 200, 300), (0, 120));
        assert_eq!(beside(text(100, 5000), SCREEN, 200, 300), (100, 740), "text scrolled away");
        assert_eq!(beside(text(100, -5000), SCREEN, 200, 300), (100, 0));
        assert_eq!(beside(text(100, 500), SCREEN, 200, 1000), (100, 40), "no room either way");
    }

    #[test]
    fn on_a_monitor_to_the_left() {
        let left = Area { left: -1920, top: 200, right: 0, bottom: 1240 };
        assert_eq!(beside(text(-1000, 300), left, 200, 300), (-1000, 320));
        assert_eq!(beside(text(-100, 1200), left, 200, 300), (-200, 900));
        assert_eq!(beside(text(-1950, 300), left, 200, 300), (-1920, 320));
    }
}
