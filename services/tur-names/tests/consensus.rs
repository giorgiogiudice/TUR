// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The witnesses under bad conditions.
//!
//! **Safety** is checked in three hundred schedules, each made from a fixed
//! seed: messages are late, overtake each other and get lost, the network
//! falls apart, nodes crash in the middle of what they do and begin again
//! from their disk, and one of four witnesses is dishonest in one of five
//! ways. After each step no two honest nodes may contradict each other.
//!
//! **Liveness** is checked in the calm case, with a bound.

mod support;

use support::{Behaviour, CALM, Links, Network, node, noted, owner, recorded, shows, single};
use tur_names::codes::NamesCode;
use tur_names::follower::{Outcome, Standing};

const BEHAVIOURS: [Option<Behaviour>; 6] = [
    None,
    Some(Behaviour::TwoBlocks),
    Some(Behaviour::VotesForAll),
    Some(Behaviour::Withholds),
    Some(Behaviour::ServesNothing),
    Some(Behaviour::ServesForgery),
];

/// One schedule. Returns the height of the last final block.
fn schedule(seed: u64) -> u64 {
    let mut network = Network::new(4, seed);
    let follower = network.add_follower(20);
    let dishonest = node(1 + (seed % 4) as u8);
    if let Some(behaviour) = BEHAVIOURS[(seed % 6) as usize] {
        network.corrupt(dishonest, behaviour);
    }
    // From well within an epoch to longer than one.
    network.links = Links {
        least_ms: 1,
        most_ms: 50 + 150 * (seed % 9),
        loss: 40 * (seed % 5),
    };
    let nodes = network.nodes();
    for step in 0..16u8 {
        if network.is_up(follower) && network.random(3) != 0 {
            let number = 100 + step;
            network.ask(follower, "", noted(number), &[&owner(number)]);
        }
        let victim = nodes[network.random(nodes.len() as u64) as usize];
        match network.random(8) {
            0 => network.crash(victim),
            1 | 2 => {
                let actions = network.random(4) as usize;
                network.crash_soon(victim, actions);
            }
            3 => network.separate(victim, 1),
            4 => network.reunite(),
            _ => {}
        }
        // Who is down does not stay down for long.
        for &id in &nodes {
            if network.random(2) == 0 {
                network.restart(id);
            }
        }
        network.epochs(1);
        if step % 4 == 3 {
            network.assert_consistent();
        }
    }
    network.reunite();
    network.links = CALM;
    for &id in &nodes {
        network.restart(id);
    }
    network.epochs(4);
    network.assert_consistent()
}

fn schedules(from: u64) {
    let mut total = 0;
    for seed in from..from + 75 {
        total += schedule(seed);
    }
    // Otherwise the test would say nothing.
    assert!(total > 75, "only {total} blocks became final");
}

#[test]
fn no_schedule_makes_honest_nodes_contradict_each_other_1() {
    schedules(0);
}

#[test]
fn no_schedule_makes_honest_nodes_contradict_each_other_2() {
    schedules(1000);
}

#[test]
fn no_schedule_makes_honest_nodes_contradict_each_other_3() {
    schedules(2000);
}

#[test]
fn no_schedule_makes_honest_nodes_contradict_each_other_4() {
    schedules(3000);
}

/// The bound: an operation is final at every witness within four epochs and
/// at a follower within five.
///
/// It is submitted somewhere in epoch `e` and reaches all witnesses in it. The
/// leaders of `e + 1`, `e + 2` and `e + 3` each see it, or see it not final
/// yet, and make a block; each block has its votes long before the next epoch.
/// So the third is notarized early in `e + 3`, and the operation is final at
/// the witnesses before `e + 4` begins. A follower asks when an epoch begins,
/// so it knows before `e + 5` begins.
#[test]
fn in_a_calm_network_an_operation_is_final_within_five_epochs() {
    let mut network = Network::new(4, 1);
    let follower = network.add_follower(20);
    network.epochs(1);
    for number in 100..115u8 {
        // Somewhere in the first half of an epoch.
        let offset = network.random(500);
        network.advance(offset);
        let id = network.ask(follower, "", noted(number), &[&owner(number)]);
        network.advance(1000 - offset);
        network.epochs(3);
        for witness in 1..=4 {
            let chain = network.chain(node(witness)).expect("running");
            let state = chain.final_state();
            assert!(recorded(state, "", &id), "{number} at witness {witness}");
        }
        network.epochs(1);
        assert!(network.is_final(follower, id), "{number}");
    }
    network.assert_consistent();
}

/// The bound for the silence: after an operation there are exactly two more
/// blocks, the last in epoch `e + 3`, if it was submitted in epoch `e`.
#[test]
fn a_ledger_where_nothing_happens_does_not_grow() {
    let mut network = Network::new(4, 2);
    let follower = network.add_follower(20);
    // Nothing at all happens before the first operation.
    network.epochs(20);
    assert_eq!(network.chain(node(1)).expect("running").tip().1, 0);
    let id = network.ask(follower, "", noted(100), &[&owner(100)]);
    network.epochs(4);
    let height = network.assert_consistent();
    let tip = network.chain(node(1)).expect("running").tip();
    let state = network.chain(node(1)).expect("running").final_state();
    assert!(recorded(state, "", &id));
    assert_eq!((height, tip.1), (2, 3));
    network.epochs(50);
    assert_eq!(network.assert_consistent(), height);
    assert_eq!(network.chain(node(1)).expect("running").tip(), tip);
    assert_eq!(network.outcome(follower, id), Some(&Outcome::Final(1)));
    // And the follower knows that nothing is missing, up to this minute.
    let confirmed = network.follower(follower).verified_as_of();
    assert!(confirmed.is_some_and(|at| at + 5000 > network.now()));
    assert!(matches!(
        network.follower(follower).standing(),
        Standing::Current { .. }
    ));
}

#[test]
fn after_a_partition_the_witnesses_go_on_together() {
    for seed in 0..20 {
        let mut network = Network::new(4, seed);
        let follower = network.add_follower(20);
        network.epochs(1);
        network.separate(node(1), 1);
        network.separate(node(2), 1);
        let id = network.ask(follower, "", noted(100), &[&owner(100)]);
        network.epochs(10 + seed % 5);
        // Two of four are not enough on either side.
        assert_eq!(network.assert_consistent(), 0);
        network.reunite();
        let after = network.until(12, |network| network.is_final(follower, id));
        assert!(after.is_some(), "{seed}");
        network.epochs(2);
        network.assert_consistent();
    }
}

#[test]
fn a_restart_of_every_witness_loses_nothing() {
    let mut network = Network::new(4, 3);
    let follower = network.add_follower(20);
    network.epochs(1);
    network.register(follower, "one.tur", 100, shows(1));
    let height = network.assert_consistent();
    let nodes = network.nodes();
    for &id in &nodes {
        network.crash(id);
    }
    network.epochs(2);
    for &id in &nodes {
        network.restart(id);
    }
    assert_eq!(network.assert_consistent(), height);
    network.register(follower, "two.tur", 101, shows(2));
    assert_eq!(network.record(follower, "one.tur").owner, single(100));
    network.assert_consistent();
}

#[test]
fn a_witness_that_votes_for_everything_is_found_out() {
    let mut network = Network::new(4, 4);
    network.corrupt(node(2), Behaviour::VotesForAll);
    let follower = network.add_follower(20);
    network.epochs(1);
    for number in 100..104u8 {
        network.done(follower, "", noted(number), &[&owner(number)]);
    }
    assert!(!network.evidence().is_empty());
    for found in network.evidence() {
        assert_eq!(found.witness, node(2));
        assert_eq!(found.code(), NamesCode::VoteEquivocation);
    }
    network.assert_consistent();
}

#[test]
fn a_witness_that_withholds_cannot_stop_the_others() {
    let mut network = Network::new(4, 5);
    network.corrupt(node(3), Behaviour::Withholds);
    let follower = network.add_follower(20);
    network.epochs(1);
    for number in 100..104u8 {
        network.done(follower, "", noted(number), &[&owner(number)]);
    }
    network.assert_consistent();
}

#[test]
fn a_follower_is_not_misled_by_a_forgery() {
    let mut network = Network::new(4, 6);
    network.corrupt(node(4), Behaviour::ServesForgery);
    let follower = network.add_follower(20);
    network.epochs(2);
    network.register(follower, "example.tur", 100, shows(1));
    network.epochs(2);
    assert!(
        network
            .rejections(follower)
            .contains(&NamesCode::BlockUncertified)
    );
    let names = network.follower(follower).chain().final_state().records();
    assert_eq!(names.count(), 1);
    // One witness that claims to have more does not make it doubt either.
    assert!(matches!(
        network.follower(follower).standing(),
        Standing::Current { .. }
    ));
    network.assert_consistent();
}

#[test]
fn a_follower_that_hears_only_a_liar_knows_that_it_does_not_know() {
    for behaviour in [Behaviour::ServesNothing, Behaviour::ServesForgery] {
        let mut network = Network::new(4, 7);
        network.corrupt(node(4), behaviour);
        let informed = network.add_follower(20);
        let misled = network.add_follower(21);
        network.epochs(1);
        // It hears witness 4 and nobody else, and so do the others.
        for number in 1..=3 {
            network.separate(node(number), 1);
        }
        network.separate(informed, 1);
        network.announce(informed, "example.tur", 100);
        let action = support::registration(single(100), Some(shows(100)));
        let id = network.ask(informed, "example.tur", action, &[&owner(100)]);
        let after = network.until(100, |network| network.is_final(informed, id));
        assert!(after.is_some());
        // What the honest ones said before is too old by then.
        network.epochs(12);
        let answer = network
            .follower(misled)
            .resolve(&support::name("example.tur"));
        assert_eq!(answer.value, None);
        assert_eq!(answer.standing, Standing::Unconfirmed);
        // The time for which it is sure stands still.
        assert!(
            answer
                .verified_as_of
                .is_none_or(|at| at + 12_000 < network.now())
        );

        network.reunite();
        network.epochs(3);
        let answer = network
            .follower(misled)
            .resolve(&support::name("example.tur"));
        assert_eq!(answer.value, Some(shows(100)));
        assert!(matches!(answer.standing, Standing::Current { .. }));
        network.assert_consistent();
    }
}
