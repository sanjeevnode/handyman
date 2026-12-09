//! This PC, as the task engine's conditions see it.

use handyman_engine::Machine;

pub struct ThisPc;

impl Machine for ThisPc {
    fn plugged_in(&self) -> Option<bool> {
        handyman_win::plugged_in()
    }

    fn idle_minutes(&self) -> Option<u32> {
        handyman_win::idle_time().map(|idle| u32::try_from(idle.as_secs() / 60).unwrap_or(u32::MAX))
    }

    fn free_bytes(&self, drive: &str) -> Option<u64> {
        handyman_win::free_bytes(drive)
    }
}
