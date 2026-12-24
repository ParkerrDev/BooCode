use super::Server;
use crate::{Result, interface::Interface};

impl Server<'_> {
    /// Changes the synced interface. A window that saves at the same moment
    /// wins, and the change is made again on top of what it saved.
    pub(super) fn edit_interface(
        &self,
        change: impl Fn(&mut Interface) -> Result<()>,
    ) -> Result<()> {
        let mut last = Ok(());
        for _ in 0..5 {
            let saved = self.store.interface()?;
            let mut next = saved.value;
            change(&mut next)?;
            last = self.store.save_interface(saved.revision, &next).map(drop);
            if last.is_ok() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
        last
    }
}
