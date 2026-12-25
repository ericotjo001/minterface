//! Who is live and who sits where. In memory only: a restart ends every show.
use proto::{Msg, Refusal};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Mutex;
use tokio::sync::mpsc::Sender;

struct Room {
    seats: usize,
    host: Sender<Msg>,
    viewers: HashMap<u64, Sender<Msg>>,
}

#[derive(Default)]
struct Inner {
    rooms: HashMap<String, Room>,
    next_id: u64,
}

#[derive(Default)]
pub struct Rooms(Mutex<Inner>);

// try_send throughout: a client that stops reading loses messages, never blocks the others.
impl Rooms {
    pub fn open(&self, name: &str, seats: usize, host: Sender<Msg>) -> Result<(), Refusal> {
        let mut g = self.0.lock().unwrap();
        if g.rooms.contains_key(name) {
            return Err(Refusal::Taken);
        }
        g.rooms.insert(name.into(), Room { seats, host, viewers: HashMap::new() });
        Ok(())
    }

    pub fn close(&self, name: &str) {
        if let Some(room) = self.0.lock().unwrap().rooms.remove(name) {
            for v in room.viewers.values() {
                let _ = v.try_send(Msg::Ended);
            }
        }
    }

    /// Takes a seat. `seat` goes to the viewer before the host hears of them, so it always
    /// arrives ahead of the host's offer. (Paid seats would be checked here.)
    pub fn join(&self, name: &str, viewer: Sender<Msg>, seat: Msg) -> Result<u64, Refusal> {
        let mut g = self.0.lock().unwrap();
        g.next_id += 1;
        let id = g.next_id;
        let room = g.rooms.get_mut(name).ok_or(Refusal::Offline)?;
        if room.viewers.len() >= room.seats {
            return Err(Refusal::Full);
        }
        let _ = viewer.try_send(seat);
        room.viewers.insert(id, viewer);
        let _ = room.host.try_send(Msg::Join { id });
        Ok(id)
    }

    pub fn leave(&self, name: &str, id: u64) {
        if let Some(room) = self.0.lock().unwrap().rooms.get_mut(name) {
            if room.viewers.remove(&id).is_some() {
                let _ = room.host.try_send(Msg::Leave { id });
            }
        }
    }

    pub fn to_viewer(&self, name: &str, id: u64, data: Value) {
        if let Some(v) = self.0.lock().unwrap().rooms.get(name).and_then(|r| r.viewers.get(&id)) {
            let _ = v.try_send(Msg::Signal { id: None, data });
        }
    }

    pub fn to_host(&self, name: &str, id: u64, data: Value) {
        // The viewer may belong to a show that ended while another began under the same name.
        if let Some(r) = self.0.lock().unwrap().rooms.get(name).filter(|r| r.viewers.contains_key(&id)) {
            let _ = r.host.try_send(Msg::Signal { id: Some(id), data });
        }
    }
}
