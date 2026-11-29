//! Entity requests that only the game can apply, shared between
//! PlutoLib's bridge crate and the woven modules in the game that apply
//! them.
//!
//! A leave-ground lift, a spin attack and a creeper ignite have no call
//! on the mod API's host surface: the bridge cannot name the game's own
//! motion and creeper paths. So the bridge queues the request here, in
//! plain data (a dimension and an entity number), and the game's entity
//! drain — the head of its rider synchronisation, where its own queued
//! pushes and ignites are applied — takes the requests for its dimension
//! and applies them through the same paths. Acceptance is a request
//! taken, not a guarantee: a target the game no longer holds, or of the
//! wrong kind, is dropped at application, as the game's own transports
//! drop theirs.
//!
//! The queue is capped, as the game's own request queues are: a request
//! past the cap is refused, and the bridge reports the refusal.

use std::sync::Mutex;

/// The most requests held at once, across all dimensions.
const CAP: usize = 1024;

/// One queued request, in plain data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Request {
    LeaveGround(u32),
    SpinAttack(u32),
    IgniteCreeper(u32),
}

static QUEUE: Mutex<Vec<(String, Request)>> = Mutex::new(Vec::new());

fn queue(dimension: &str, request: Request) -> bool {
    let Ok(mut queue) = QUEUE.lock() else { return false };
    if queue.len() >= CAP {
        return false;
    }
    queue.push((dimension.to_string(), request));
    true
}

/// Queues a leave-ground lift of the player `entity` in `dimension`
/// (see the module header); whether the request was taken.
pub fn request_leave_ground(dimension: &str, entity: u32) -> bool {
    queue(dimension, Request::LeaveGround(entity))
}

/// Queues a spin attack of the player `entity` in `dimension` (see the
/// module header); whether the request was taken.
pub fn request_spin_attack(dimension: &str, entity: u32) -> bool {
    queue(dimension, Request::SpinAttack(entity))
}

/// Queues an ignite of the creeper `entity` in `dimension` (see the
/// module header); whether the request was taken.
pub fn request_ignite_creeper(dimension: &str, entity: u32) -> bool {
    queue(dimension, Request::IgniteCreeper(entity))
}

/// A motion request the game's push drain applies: a leave-ground lift
/// or a spin attack, by entity number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MotionRequest {
    LeaveGround(u32),
    SpinAttack(u32),
}

/// Takes this dimension's queued motion requests, in request order.
/// Requests for other dimensions, and ignites, stay queued.
pub fn take_motion(dimension: &str) -> Vec<MotionRequest> {
    let Ok(mut queue) = QUEUE.lock() else { return Vec::new() };
    let mut taken = Vec::new();
    let mut index = 0;
    while index < queue.len() {
        let motion = match queue[index].1 {
            Request::LeaveGround(entity) if queue[index].0 == dimension => Some(MotionRequest::LeaveGround(entity)),
            Request::SpinAttack(entity) if queue[index].0 == dimension => Some(MotionRequest::SpinAttack(entity)),
            _ => None,
        };
        match motion {
            Some(motion) => {
                queue.remove(index);
                taken.push(motion);
            }
            None => index += 1,
        }
    }
    taken
}

/// Takes this dimension's queued creeper ignites, in request order, as
/// entity numbers. Requests for other dimensions, and motion requests,
/// stay queued.
pub fn take_ignites(dimension: &str) -> Vec<u32> {
    let Ok(mut queue) = QUEUE.lock() else { return Vec::new() };
    let mut taken = Vec::new();
    let mut index = 0;
    while index < queue.len() {
        let ignite = match queue[index].1 {
            Request::IgniteCreeper(entity) if queue[index].0 == dimension => Some(entity),
            _ => None,
        };
        match ignite {
            Some(entity) => {
                queue.remove(index);
                taken.push(entity);
            }
            None => index += 1,
        }
    }
    taken
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drain_all() {
        let _ = take_motion("minecraft:overworld");
        let _ = take_motion("minecraft:the_nether");
        let _ = take_ignites("minecraft:overworld");
        let _ = take_ignites("minecraft:the_nether");
    }

    #[test]
    fn motion_and_ignite_takes_are_separate_and_dimension_scoped() {
        drain_all();
        assert!(request_leave_ground("minecraft:overworld", 7));
        assert!(request_ignite_creeper("minecraft:overworld", 8));
        assert!(request_spin_attack("minecraft:the_nether", 9));
        assert!(request_ignite_creeper("minecraft:the_nether", 10));
        assert_eq!(take_motion("minecraft:overworld"), vec![MotionRequest::LeaveGround(7)]);
        // The nether's spin stayed queued through the overworld's take,
        // and the overworld's ignite was not a motion take's to give.
        assert_eq!(take_motion("minecraft:the_nether"), vec![MotionRequest::SpinAttack(9)]);
        assert_eq!(take_ignites("minecraft:overworld"), vec![8]);
        assert_eq!(take_ignites("minecraft:the_nether"), vec![10]);
        assert!(take_motion("minecraft:overworld").is_empty());
        assert!(take_ignites("minecraft:overworld").is_empty());
    }

    #[test]
    fn order_within_a_dimension_is_request_order() {
        drain_all();
        assert!(request_spin_attack("minecraft:overworld", 3));
        assert!(request_leave_ground("minecraft:overworld", 1));
        assert!(request_spin_attack("minecraft:overworld", 2));
        assert_eq!(
            take_motion("minecraft:overworld"),
            vec![MotionRequest::SpinAttack(3), MotionRequest::LeaveGround(1), MotionRequest::SpinAttack(2)]
        );
    }
}
