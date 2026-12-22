//! Binary persistence with [postbag](https://docs.rs/postbag) (`Full` variant).
//!
//! Postbag writes each field as its identifier plus the length of its value, so fields
//! and variants can be added, removed and reordered. Give a field
//! `#[config(id = N)]` (0..=59) to store its identifier as one byte instead of its name;
//! never reuse an id for another field. `#[config(key = "old_name")]` keeps reading a
//! renamed field.

use std::any::Any;
use std::cell::RefCell;
use std::marker::PhantomData;

use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};

use crate::Error;

/// Serializes any value (a config, a `dyn Value`, ...) to postbag `Full`.
pub fn to_bytes<T: Serialize + ?Sized>(value: &T) -> Result<Vec<u8>, Error> {
    postbag::to_full_vec(&value).map_err(|e| Error::new("", e))
}

/// A deserialization callback for [`load_with`].
pub type LoadFn<S> =
    fn(&mut S, &mut dyn erased_serde::Deserializer<'_>) -> Result<(), erased_serde::Error>;

struct Job<S> {
    state: S,
    load: LoadFn<S>,
    path: Option<String>,
}

thread_local! {
    static JOBS: RefCell<Vec<Box<dyn Any>>> = const { RefCell::new(Vec::new()) };
}

struct Seeded<S>(PhantomData<S>);

impl<'de, S: 'static> Deserialize<'de> for Seeded<S> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut job: Box<Job<S>> = JOBS
            .with_borrow_mut(Vec::pop)
            .and_then(|job| job.downcast().ok())
            .expect("binary::load_with job missing");
        let mut track = serde_path_to_error::Track::new();
        let result = {
            let tracked = serde_path_to_error::Deserializer::new(deserializer, &mut track);
            let mut erased = <dyn erased_serde::Deserializer>::erase(tracked);
            (job.load)(&mut job.state, &mut erased)
        };
        let message = result.err().map(|e| e.to_string());
        if message.is_some() {
            job.path = Some(track.path().to_string());
        }
        JOBS.with_borrow_mut(|jobs| jobs.push(job));
        match message {
            None => Ok(Seeded(PhantomData)),
            Some(message) => Err(D::Error::custom(message)),
        }
    }
}

/// Deserializes postbag `Full` bytes *in place* into `state` with `load`.
///
/// postbag only exposes `DeserializeOwned` entry points, so `state` is moved through a
/// thread-local slot for the duration of the call; it is always handed back, also on
/// failure (possibly partially updated). The error carries the path of the value that
/// failed.
pub fn load_with<S: 'static>(bytes: &[u8], state: S, load: LoadFn<S>) -> (S, Result<(), Error>) {
    JOBS.with_borrow_mut(|jobs| {
        jobs.push(Box::new(Job {
            state,
            load,
            path: None,
        }))
    });
    let result = postbag::from_full_slice::<Seeded<S>>(bytes);
    let job: Box<Job<S>> = JOBS
        .with_borrow_mut(Vec::pop)
        .and_then(|job| job.downcast().ok())
        .expect("binary::load_with job missing");
    let Job { state, path, .. } = *job;
    let result = result
        .map(|_| ())
        .map_err(|e| Error::new(path.unwrap_or_default(), e));
    (state, result)
}
