//! Brings a disk from before there was history up to date.
use crate::{archive::read_state, state::State, types::Event};
use alloc::{format, string::String, vec::Vec};
use fos_log::{old, BlockDevice, Log};

fn replay(snapshot: &[u8], events: &[Vec<u8>]) -> Option<State> {
    let mut s = read_state(snapshot)?;
    for raw in events {
        s.apply(&serde_json::from_slice::<Event>(raw).ok()?);
    }
    Some(s)
}

/// Copy what an old disk holds to a blank one, and check that it's all there.
/// The old one is only read.
pub fn convert<O: BlockDevice, N: BlockDevice>(from: &mut O, to: N, salt: u64) -> Result<N, String> {
    let old = old::read(from).map_err(|e| format!("the old disk can't be read: {e:?}"))?;
    let state = replay(&old.snapshot, &old.events).ok_or("the old disk holds something unknown")?;
    let first = state.events + 1 - old.events.len() as u64;
    let failed = |e| format!("the new disk can't be written: {e:?}");
    let mut log = Log::format_at(to, salt, &old.snapshot, first).map_err(failed)?;
    // The events that are still there become the start of its history.
    for batch in old.events.chunks(200) {
        log.append(batch).map_err(failed)?;
    }
    let again = Log::open(log.into_device()).map_err(|(e, _)| format!("the new disk can't be read: {e:?}"))?;
    let same = replay(&again.snapshot, &again.events).is_some_and(|s| s == state);
    if !same || again.log.next_seq() != state.events + 1 {
        return Err("the new disk isn't the same as the old one".into());
    }
    Ok(again.log.into_device())
}
