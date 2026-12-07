//! The user's other PCs' documents of a map, merged into wherever this PC holds it: sync's one door into the maps.

use anyhow::{Result, anyhow};
use blocking::unblock;
use client::map::state::{self, Replica};
use gpui_kit::{Context, Task};
use model::Ref;

use super::Maps;

impl Maps {
    /// Merges `replicas` into map `id` and answers what this PC then holds of it. The big board holding the map takes
    /// them into its memory; otherwise the files do, off the UI thread, behind the map's claim so that no board loads or
    /// erases half of it. Busy maps and a failed write answer an error: the round leaves them for the next.
    pub fn merge(&mut self, id: Ref, replicas: Vec<Replica>, cx: &mut Context<Self>) -> Task<Result<Replica>> {
        if self.board.read(cx).writes(&id) {
            return Task::ready(self.board.update(cx, |board, cx| board.merge(&replicas, cx)));
        }
        let Some(claim) = state::claim(&id) else { return Task::ready(Err(anyhow!("the map's files are in use"))) };
        let (paths, documents) = (self.paths.clone(), replicas.iter().map(Replica::bytes).collect::<Vec<_>>());
        // With nothing new the files stay as they were.
        let live = (!documents.is_empty()).then(|| self.live_map.read(cx).board.clone());
        // Started here, in the update that took the claim: a load that waits for it needs the worker running already.
        let work = unblock(move || claim.merge(&paths, &documents));
        cx.spawn(async move |_, cx| {
            let merged = work.await?;
            // The minimap's copy of the state is older than the files now.
            if let Some(live) = live {
                live.update(cx, |board, cx| {
                    if board.id() == Some(&id) {
                        board.reload(cx);
                    }
                });
            }
            Replica::parse(&merged).map_err(|e| anyhow!("{e}"))
        })
    }
}
