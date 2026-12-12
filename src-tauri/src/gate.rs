//! Orders library scans that run at the same time, so an older scan never replaces a newer
//! scan's list. Each scan takes a generation when it starts. When it finishes, its list is
//! published only if no newer scan has finished first and the folders didn't change meanwhile.
//! Otherwise the newest published list stands.

/// Scan generations and the newest published result.
#[derive(Default)]
pub struct ScanGate<T> {
    started: u64,
    /// Scans with a generation up to this one walked folders that are no longer the library.
    invalid_up_to: u64,
    published: u64,
    latest: T,
}

impl<T: Clone> ScanGate<T> {
    /// A new scan starts: its generation.
    pub fn start(&mut self) -> u64 {
        self.started += 1;
        self.started
    }

    /// The folders changed: no scan started so far may publish anything.
    pub fn invalidate(&mut self) {
        self.invalid_up_to = self.started;
    }

    /// Whether scan `scan` may still report (partials or its final list).
    pub fn current(&self, scan: u64) -> bool {
        scan > self.invalid_up_to && scan > self.published
    }

    /// Scan `scan` finished with `result`. Returns the newest published generation and list,
    /// and whether that is this scan's own (so it should be announced).
    pub fn finish(&mut self, scan: u64, result: T) -> (u64, T, bool) {
        if self.current(scan) {
            self.published = scan;
            self.latest = result.clone();
            (scan, result, true)
        } else {
            (self.published, self.latest.clone(), false)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generations_increase() {
        let mut g = ScanGate::<u32>::default();
        assert_eq!((g.start(), g.start()), (1, 2));
    }

    #[test]
    fn a_lone_scan_publishes() {
        let mut g = ScanGate::default();
        let a = g.start();
        assert!(g.current(a));
        assert_eq!(g.finish(a, "a"), (a, "a", true));
    }

    #[test]
    fn a_scan_superseded_by_a_newer_finished_one_does_not_publish() {
        let mut g = ScanGate::default();
        let old = g.start();
        let new = g.start();
        assert_eq!(g.finish(new, "new"), (new, "new", true));
        assert!(!g.current(old), "the old scan's partials must stop");
        assert_eq!(g.finish(old, "old"), (new, "new", false), "the old scan gets the newer list");
    }

    #[test]
    fn an_older_scan_finishing_first_still_publishes_then_the_newer_one_does() {
        let mut g = ScanGate::default();
        let old = g.start();
        let new = g.start();
        assert_eq!(g.finish(old, "old"), (old, "old", true));
        assert!(g.current(new));
        assert_eq!(g.finish(new, "new"), (new, "new", true));
    }

    #[test]
    fn scans_over_old_folders_never_publish() {
        let mut g = ScanGate::default();
        let first = g.start();
        assert_eq!(g.finish(first, "first"), (first, "first", true));
        let old = g.start();
        g.invalidate();
        assert!(!g.current(old));
        assert_eq!(g.finish(old, "old folders"), (first, "first", false));
        let fresh = g.start();
        assert_eq!(g.finish(fresh, "new folders"), (fresh, "new folders", true));
    }

    #[test]
    fn nothing_published_yet_gives_generation_zero() {
        let mut g = ScanGate::<Vec<u8>>::default();
        let a = g.start();
        g.invalidate();
        assert_eq!(g.finish(a, vec![1]), (0, vec![], false));
    }
}
