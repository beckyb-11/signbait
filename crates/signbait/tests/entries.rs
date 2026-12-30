//! `Entry::read` takes text from outside, so nothing that arrives may make it panic.

use base64::{engine::general_purpose::STANDARD, Engine};
use proptest::{prelude::*, sample::Index};
use signbait::{Answer, Entry, ALL};
use soroban_sdk::xdr::{Limits, ReadXdr, SorobanAuthorizationEntry, WriteXdr};
use std::sync::LazyLock;

/// Each entry of every scenario as bytes, with the scenario's name. Later requests are included.
static ENTRIES: LazyLock<Vec<(&str, Vec<u8>)>> = LazyLock::new(|| {
    let mut entries = Vec::new();
    for scenario in ALL {
        let mut answers = Vec::new();
        while let Some(request) = scenario.request_after(0, &answers) {
            let bytes = request.entries.iter().map(|text| STANDARD.decode(text));
            entries.extend(bytes.map(|bytes| (scenario.name, bytes.unwrap())));
            answers.push(Answer::sign([0]));
        }
    }
    entries
});

/// Read these bytes and look at the result as a signer does. Says whether they were an entry.
fn reads(bytes: &[u8]) -> bool {
    let Some(entry) = Entry::read(&STANDARD.encode(bytes)) else {
        return false;
    };
    for call in entry.root.all() {
        let _ = (call.movement("transfer"), call.movement("approve"));
        let _ = call.address(0);
    }
    true
}

/// Whether these bytes, all of them and no others, are the encoding of an entry.
fn is_entry(bytes: &[u8]) -> bool {
    let limits = Limits {
        depth: 200,
        len: 200_000,
    };
    SorobanAuthorizationEntry::from_xdr(bytes, limits)
        .is_ok_and(|entry| entry.to_xdr(Limits::none()).unwrap() == bytes)
}

#[test]
fn the_undamaged_entries_of_every_scenario_can_be_read() {
    for scenario in ALL {
        let mut own = ENTRIES.iter().filter(|(name, _)| *name == scenario.name);
        assert!(own.clone().count() > 0, "{}", scenario.name);
        assert!(own.all(|(_, bytes)| reads(bytes)), "{}", scenario.name);
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..600)) {
        prop_assert_eq!(reads(&bytes), is_entry(&bytes));
    }

    /// The same damage to every entry of every scenario. Some of these still are entries, with another
    /// amount for example, and all others give `None`.
    #[test]
    fn a_changed_byte_never_panics(at in any::<Index>(), change in 1..=u8::MAX) {
        for (name, bytes) in ENTRIES.iter() {
            let mut damaged = bytes.clone();
            let at = at.index(bytes.len());
            damaged[at] ^= change;
            prop_assert_eq!(reads(&damaged), is_entry(&damaged), "{}, byte {}", name, at);
        }
    }

    /// A sound beginning leads further into the entry than random bytes alone.
    #[test]
    fn a_sound_beginning_with_a_random_end_never_panics(
        at in any::<Index>(),
        end in prop::collection::vec(any::<u8>(), 0..200),
    ) {
        for (name, bytes) in ENTRIES.iter() {
            let damaged = [&bytes[..at.index(bytes.len())], &end[..]].concat();
            prop_assert_eq!(reads(&damaged), is_entry(&damaged), "{}", name);
        }
    }

    #[test]
    fn an_entry_that_was_cut_or_has_more_behind_it_is_none(
        at in any::<Index>(),
        more in prop::collection::vec(any::<u8>(), 1..9),
    ) {
        for (name, bytes) in ENTRIES.iter() {
            prop_assert!(!reads(&bytes[..at.index(bytes.len())]), "{} was cut", name);
            prop_assert!(!reads(&[&bytes[..], &more[..]].concat()), "{} has more", name);
        }
    }
}
