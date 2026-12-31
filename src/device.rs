//! One queue per IPv4 controller, shared by operator, MCP v1 and MCP v2.
//! Only worker threads enter this queue. A stream releases its turn between
//! requests. A write keeps its turn through read-back and program restoration.
use std::{
    collections::HashMap,
    marker::PhantomData,
    net::Ipv4Addr,
    rc::Rc,
    sync::{Arc, Condvar, LazyLock, Mutex, Weak},
    thread::{self, ThreadId},
};
#[derive(Default)]
struct Queue {
    inner: Mutex<State>,
    wake: Condvar,
}
#[derive(Default)]
struct State {
    next: u64,
    served: u64,
    owner: Option<ThreadId>,
    depth: usize,
}
static QUEUES: LazyLock<Mutex<HashMap<Ipv4Addr, Weak<Queue>>>> = LazyLock::new(Default::default);

#[must_use]
pub struct Turn(Arc<Queue>, PhantomData<Rc<()>>);
pub fn enter(ip: Ipv4Addr) -> Turn {
    let queue = {
        let mut map = QUEUES.lock().unwrap_or_else(|e| e.into_inner());
        map.retain(|_, q| q.strong_count() > 0);
        map.get(&ip).and_then(Weak::upgrade).unwrap_or_else(|| {
            let queue = Arc::new(Queue::default());
            map.insert(ip, Arc::downgrade(&queue));
            queue
        })
    };
    let mut state = queue.inner.lock().unwrap_or_else(|e| e.into_inner());
    let owner = thread::current().id();
    if state.owner != Some(owner) {
        let ticket = state.next;
        state.next = state.next.wrapping_add(1);
        while state.served != ticket {
            state = queue.wake.wait(state).unwrap_or_else(|e| e.into_inner());
        }
        state.owner = Some(owner);
    }
    state.depth += 1;
    drop(state);
    Turn(queue, PhantomData)
}
impl Drop for Turn {
    fn drop(&mut self) {
        let mut state = self.0.inner.lock().unwrap_or_else(|e| e.into_inner());
        state.depth -= 1;
        if state.depth == 0 {
            state.owner = None;
            state.served = state.served.wrapping_add(1);
            self.0.wake.notify_all();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nested_transaction_blocks_only_the_same_controller() {
        let ip = Ipv4Addr::new(192, 0, 2, 70);
        let turn = enter(ip);
        let nested = enter(ip);
        let (send, recv) = std::sync::mpsc::channel();
        let other = thread::spawn(move || {
            {
                let _other = enter(Ipv4Addr::new(192, 0, 2, 71));
                send.send(false).unwrap();
            }
            let _waiting = enter(ip);
            send.send(true).unwrap();
        });
        assert!(
            !recv
                .recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        );
        drop(nested);
        assert!(recv.try_recv().is_err());
        drop(turn);
        assert!(
            recv.recv_timeout(std::time::Duration::from_secs(2))
                .unwrap()
        );
        other.join().unwrap()
    }
}
