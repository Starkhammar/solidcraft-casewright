//! A budget of work for the dialog hook.
//!
//! SolidCraft gives the dialog hook at most 10 million fuel, and a hook that runs out ends the
//! dialog's update with an error the person cannot act on. Three review rounds in a row found
//! input whose hook went over (the eighth to the tenth reviews of 2026-12-05): the hook tries many
//! cases (each header choice, each add-on, each vent place, each Grow at, the clearance a refusal
//! suggests), and what one costs depends on the input in ways no list of cases covers. So the
//! work is counted, and the hook runs within a budget (`within`): once it is spent, `out` is
//! true, the rules' searches stop at their next step, and the hook takes every answer it gets
//! from then on as unknown (it leaves the choice open; the run decides, and refuses in words).
//! Outside `within` (a script's run, the tests) nothing is limited.
//!
//! The unit of work is one memory allocation (the plugin counts them with `Counting` as its
//! allocator), and a few loops that work without allocating count their own steps
//! (`CaseSpec::boxes_covered`, a way of holding the cover in `corner_candidates`). Measured
//! against the fuel SolidCraft counts, a unit is 1,300 to 1,950 fuel (docs/development.md,
//! "The tenth review"); counts of the rules' steps had spread three to four times as wide.

use std::cell::Cell;

thread_local! {
    static SPENT: Cell<u64> = const { Cell::new(0) };
    static LIMIT: Cell<u64> = const { Cell::new(u64::MAX) };
}

/// Counts `units` of work.
pub fn spend(units: u64) {
    let _ = SPENT.try_with(|s| s.set(s.get().saturating_add(units)));
}

/// Whether the budget of the `within` running now is spent (never outside one).
pub fn out() -> bool {
    SPENT.with(Cell::get) >= LIMIT.with(Cell::get)
}

/// The units counted so far (on this thread).
pub fn spent() -> u64 {
    SPENT.with(Cell::get)
}

/// Runs `work` with at most `limit` units (fewer if it runs within another budget that has
/// less left); returns what it gives and the units it spent.
pub fn within<T>(limit: u64, work: impl FnOnce() -> T) -> (T, u64) {
    let (start, outer) = (SPENT.with(Cell::get), LIMIT.with(Cell::get));
    LIMIT.with(|l| l.set(outer.min(start.saturating_add(limit))));
    let result = work();
    LIMIT.with(|l| l.set(outer));
    (result, SPENT.with(Cell::get) - start)
}

/// Whether a budget is running (the dialog hook's).
pub fn limited() -> bool {
    LIMIT.with(Cell::get) != u64::MAX
}

thread_local! {
    static PLAIN: Cell<bool> = const { Cell::new(false) };
}

/// Runs `work` asking only whether a case builds: a refusal then leaves out where an opening
/// could go instead (searching for it, place by place against the pressers, was most of the
/// dialog hook's trials of vents and add-ons, the tenth review).
pub fn plainly<T>(work: impl FnOnce() -> T) -> T {
    let before = PLAIN.with(|p| p.replace(true));
    let result = work();
    PLAIN.with(|p| p.set(before));
    result
}

/// Whether a refusal's places may be left out (`plainly`, or the budget spent: the hook then
/// takes the refusal as unknown anyway).
pub fn plain() -> bool {
    PLAIN.with(Cell::get) || out()
}

/// The field of the refusal a search stopped by the budget gives: the hook takes it as unknown.
pub const KEY: &str = "budget";

pub fn refusal() -> crate::Refusal {
    crate::Refusal { field: KEY, message: "Too much to work out while the dialog is open: the command works it out when it runs.".into() }
}

/// The plugin's allocator: the system's, each allocation counted (`spend`).
pub struct Counting;

// SAFETY: every call is passed on to the system allocator unchanged; counting touches only a
// thread-local cell (const, without a destructor).
unsafe impl std::alloc::GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: std::alloc::Layout) -> *mut u8 {
        spend(1);
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: std::alloc::Layout) -> *mut u8 {
        spend(1);
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: std::alloc::Layout) {
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: std::alloc::Layout, size: usize) -> *mut u8 {
        spend(1);
        unsafe { std::alloc::System.realloc(ptr, layout, size) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_budget_runs_out_and_is_put_back() {
        let ((early, late), used) = within(10, || {
            spend(4);
            let early = out();
            spend(6);
            (early, out())
        });
        assert_eq!((early, late), (false, true));
        assert_eq!(used, 10);
        assert!(!out());
    }
}
