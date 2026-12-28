//! Who is live and who sits where. In memory only: a restart ends every show.
//! Holds no addresses or anything else about hosts and viewers.
use proto::{Look, Motion, Refusal};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;

/// What viewers currently see. They always get the newest one; a slow viewer skips the rest.
#[derive(Clone, Default)]
pub struct Scene {
    pub look: Option<Arc<Look>>,
    pub motion: Motion,
}

struct Room {
    seats: usize,
    scene: watch::Receiver<Scene>,
    taken: Arc<watch::Sender<usize>>,
}

#[derive(Clone, Default)]
pub struct Rooms(Arc<Mutex<HashMap<String, Room>>>);

/// A live show. Dropping it ends the show: viewers see `scene` close.
pub struct Stage {
    rooms: Rooms,
    name: String,
    pub scene: watch::Sender<Scene>,
    pub taken: watch::Receiver<usize>,
}

/// A viewer's place. Dropping it frees the seat.
pub struct Seat {
    taken: Arc<watch::Sender<usize>>,
    pub scene: watch::Receiver<Scene>,
}

impl Rooms {
    pub fn open(&self, name: &str, seats: usize) -> Result<Stage, Refusal> {
        let mut g = self.0.lock().unwrap();
        if g.contains_key(name) {
            return Err(Refusal::Taken);
        }
        let (scene, scene_rx) = watch::channel(Scene::default());
        let (taken, taken_rx) = watch::channel(0);
        g.insert(name.into(), Room { seats, scene: scene_rx, taken: Arc::new(taken) });
        Ok(Stage { rooms: self.clone(), name: name.into(), scene, taken: taken_rx })
    }

    /// Takes a seat. (Paid seats would be checked here.)
    pub fn join(&self, name: &str) -> Result<Seat, Refusal> {
        let g = self.0.lock().unwrap();
        let room = g.get(name).ok_or(Refusal::Offline)?;
        let got = room.taken.send_if_modified(|n| {
            let free = *n < room.seats;
            *n += free as usize;
            free
        });
        if !got {
            return Err(Refusal::Full);
        }
        let mut scene = room.scene.clone();
        scene.mark_changed();
        Ok(Seat { taken: room.taken.clone(), scene })
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        self.rooms.0.lock().unwrap().remove(&self.name);
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.taken.send_modify(|n| *n -= 1);
    }
}
