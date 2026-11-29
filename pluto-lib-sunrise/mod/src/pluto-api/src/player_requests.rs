//! Player requests that only the game can play, shared between
//! PlutoLib's bridge crate and the woven modules in the game that play
//! them.
//!
//! An item-break broadcast (`ServerPlayer.onEquippedItemBroken`) has no
//! call on the mod API's host surface: the game's own equipment-break
//! handling — the broken statistic, the break sound and crumbs where the
//! player stands, and the item-break event for the players around — is
//! reached only from its own wear paths. So the bridge queues the
//! broadcast here, in plain data (a player, a slot, an item key and a
//! count), and the game's player-animate flush, which plays the swings
//! and breaks queued for the player acting now, takes the broadcasts for
//! its player and plays them through that same handling, with the stack
//! rebuilt from its key (the game's own stack construction reads no
//! registry, and the handling reads only the stack's item).
//!
//! Acceptance is a request taken, not a guarantee: a broadcast for a
//! player who never acts again is never played, as the game's own
//! queued swings and breaks for such a player are not.
//!
//! The queue is capped, as the game's own request queues are: a request
//! past the cap is refused, and the bridge reports the refusal.

use std::sync::Mutex;

/// The most broadcasts held at once, across all players.
const CAP: usize = 4096;

/// Which of a player's stacks broke, in plain data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakSlot {
    MainHand,
    OffHand,
    Head,
    Chest,
    Legs,
    Feet,
}

/// One queued item-break broadcast, in plain data: the player whose stack
/// broke, the slot it broke in, and the stack as it broke (its item and
/// how many it was — the break handling reads the item; the count rides
/// along so the rebuilt stack is the stack that broke).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QueuedBreak {
    pub player: u128,
    pub slot: BreakSlot,
    pub item: String,
    pub count: u32,
}

static QUEUE: Mutex<Vec<QueuedBreak>> = Mutex::new(Vec::new());

/// Queues an item-break broadcast for `player` (see the module header);
/// whether the request was taken.
pub fn queue_item_break(player: u128, slot: BreakSlot, item: &str, count: u32) -> bool {
    let Ok(mut queue) = QUEUE.lock() else { return false };
    if queue.len() >= CAP {
        return false;
    }
    queue.push(QueuedBreak { player, slot, item: item.to_owned(), count });
    true
}

/// Takes the queued item-break broadcasts for `player`, in request
/// order, leaving the other players' queued.
pub fn take_item_breaks_for(player: u128) -> Vec<QueuedBreak> {
    let Ok(mut queue) = QUEUE.lock() else { return Vec::new() };
    let mut mine = Vec::new();
    let mut rest = Vec::new();
    for queued in std::mem::take(&mut *queue) {
        if queued.player == player {
            mine.push(queued);
        } else {
            rest.push(queued);
        }
    }
    *queue = rest;
    mine
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn queued_breaks_are_taken_for_their_player_in_order() {
        let player = 0xB1E55ED;
        assert!(queue_item_break(player, BreakSlot::MainHand, "example:tool", 1));
        assert!(queue_item_break(0x07E2, BreakSlot::Feet, "example:boots", 1));
        assert!(queue_item_break(player, BreakSlot::Head, "example:helm", 2));
        let taken = take_item_breaks_for(player);
        assert_eq!(
            taken,
            vec![
                QueuedBreak { player, slot: BreakSlot::MainHand, item: "example:tool".to_owned(), count: 1 },
                QueuedBreak { player, slot: BreakSlot::Head, item: "example:helm".to_owned(), count: 2 },
            ]
        );
        // The other player's broadcast is still queued, and a second take
        // for the first player finds nothing.
        assert_eq!(take_item_breaks_for(0x07E2).len(), 1);
        assert!(take_item_breaks_for(player).is_empty());
    }

    #[test]
    fn the_queue_refuses_past_its_cap() {
        let player = 0xCA9;
        for _ in 0..CAP {
            assert!(queue_item_break(player, BreakSlot::Chest, "example:plate", 1));
        }
        assert!(!queue_item_break(player, BreakSlot::Chest, "example:plate", 1));
        assert_eq!(take_item_breaks_for(player).len(), CAP);
    }
}
