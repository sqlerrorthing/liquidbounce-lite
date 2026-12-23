//! Runs GPUI's tasks: foreground ones on the GUI thread, the rest on a small pool.

use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::{self, ThreadId};
use std::time::{Duration, Instant};

use gpui::{PlatformDispatcher, Priority, RunnableVariant};
use parking_lot::Mutex;

use super::Message;

const WORKERS: usize = 2;

struct Timer {
    due: Instant,
    sequence: u64,
    runnable: RunnableVariant,
}

impl PartialEq for Timer {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Timer {}

impl PartialOrd for Timer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Timer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.due, self.sequence).cmp(&(other.due, other.sequence))
    }
}

pub(super) struct Dispatcher {
    main: Sender<Message>,
    main_thread: ThreadId,
    background: Sender<RunnableVariant>,
    timers: Sender<(Instant, RunnableVariant)>,
}

impl Dispatcher {
    /// The calling thread becomes GPUI's main thread; it receives `main`.
    pub(super) fn new(main: Sender<Message>) -> std::io::Result<Self> {
        let (background, tasks) = mpsc::channel::<RunnableVariant>();
        let tasks = Arc::new(Mutex::new(tasks));
        for _ in 0..WORKERS {
            let tasks = tasks.clone();
            thread::Builder::new()
                .name("liquidbounce-gui-worker".into())
                .spawn(move || {
                    loop {
                        let task = tasks.lock().recv();
                        match task {
                            Ok(task) => _ = task.run(),
                            Err(_) => break,
                        }
                    }
                })?;
        }
        let (timers, new_timers) = mpsc::channel();
        thread::Builder::new()
            .name("liquidbounce-gui-timer".into())
            .spawn({
                let background = background.clone();
                move || run_timers(&new_timers, &background)
            })?;
        Ok(Self {
            main,
            main_thread: thread::current().id(),
            background,
            timers,
        })
    }
}

fn run_timers(new: &Receiver<(Instant, RunnableVariant)>, background: &Sender<RunnableVariant>) {
    let mut timers = BinaryHeap::new();
    for sequence in 0.. {
        let now = Instant::now();
        while timers
            .peek()
            .is_some_and(|Reverse(timer): &Reverse<Timer>| timer.due <= now)
        {
            if let Some(Reverse(timer)) = timers.pop()
                && let Err(error) = background.send(timer.runnable)
            {
                std::mem::forget(error);
            }
        }
        let received = match timers.peek() {
            Some(Reverse(timer)) => new.recv_timeout(timer.due - now),
            None => new.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match received {
            Ok((due, runnable)) => timers.push(Reverse(Timer {
                due,
                sequence,
                runnable,
            })),
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
}

// A task that cannot be sent is leaked: dropping it here would drop a future that may
// belong to another thread. It only happens when the process exits.
impl PlatformDispatcher for Dispatcher {
    fn is_main_thread(&self) -> bool {
        thread::current().id() == self.main_thread
    }

    fn dispatch(&self, runnable: RunnableVariant, _: Priority) {
        if let Err(error) = self.background.send(runnable) {
            std::mem::forget(error);
        }
    }

    fn dispatch_on_main_thread(&self, runnable: RunnableVariant, _: Priority) {
        if let Err(error) = self.main.send(Message::Task(runnable)) {
            std::mem::forget(error);
        }
    }

    fn dispatch_after(&self, duration: Duration, runnable: RunnableVariant) {
        if let Err(error) = self.timers.send((Instant::now() + duration, runnable)) {
            std::mem::forget(error);
        }
    }

    fn spawn_realtime(&self, f: Box<dyn FnOnce() + Send>) {
        thread::spawn(f);
    }
}
