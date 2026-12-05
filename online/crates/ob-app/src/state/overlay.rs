//! One thing open over the window at a time: the command bar, a sheet, a dialog or a popover.
//! Opening one closes the rest (the rule from the Mac app's `AppModel.opened`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overlay {
    Palette,
    NewTask,
    TaskSheet(String),
    Dialog(String),
    Popover(String),
}

#[derive(Debug, Default)]
pub struct Overlays {
    open: Option<Overlay>,
}

impl Overlays {
    /// Opens `overlay`, closing whatever was open.
    pub fn open(&mut self, overlay: Overlay) {
        self.open = Some(overlay);
    }

    /// Opens `overlay`, or closes it if it is the one open.
    pub fn toggle(&mut self, overlay: Overlay) {
        if self.open.as_ref() == Some(&overlay) { self.open = None } else { self.open = Some(overlay) }
    }

    pub fn close(&mut self) {
        self.open = None;
    }

    pub fn current(&self) -> Option<&Overlay> {
        self.open.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opening_one_closes_the_other() {
        let mut o = Overlays::default();
        o.open(Overlay::Palette);
        o.open(Overlay::NewTask);
        assert_eq!(o.current(), Some(&Overlay::NewTask));
        o.toggle(Overlay::NewTask);
        assert_eq!(o.current(), None);
    }
}
