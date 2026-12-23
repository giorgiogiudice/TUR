// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! The witnesses under bad conditions.
//!
//! **Safety** is checked in schedules that are each made from a fixed seed:
//! messages are late, overtake each other and get lost, the network falls
//! apart, nodes crash in the middle of what they do and begin again from their
//! disk, and one of four witnesses is dishonest in one of six ways. No two
//! honest nodes may contradict each other, and no witness may vote twice.
//!
//! * In 128 schedules six people register, change, trade and recover three
//!   names meanwhile ([`Traders`]), and what came of it is checked.
//! * In 48 schedules witnesses crash again and again at the moment they vote.
//! * In 24 schedules a witness loses its disk just after a vote.
//!
//! **Liveness** is checked in the calm case, with a bound.

mod support;

use support::traders::{Tally, Traders};
use support::{
    Behaviour, Disk, Links, Network, genesis_with_delay, node, noted, owner, recorded, shows,
    single,
};
use tur_names::codes::NamesCode;
use tur_names::follower::{Outcome, Standing};
use tur_names::witness::{KEEP_EPOCHS, SILENT_EPOCHS};

const BEHAVIOURS: [Option<Behaviour>; 7] = [
    None,
    Some(Behaviour::TwoBlocks),
    Some(Behaviour::VotesForAll),
    Some(Behaviour::Withholds),
    Some(Behaviour::ServesNothing),
    Some(Behaviour::ServesForgery),
    Some(Behaviour::Equivocates),
];

/// How many schedules each of four tests has.
const SCHEDULES: u64 = 32;

/// One schedule: six times a storm of four epochs and five calm epochs after
/// it. In the calm ones something becomes final, so that there is something to
/// contradict in the next storm.
fn schedule(seed: u64, tally: &mut Tally) {
    // A recovery takes three epochs at least, or none would end in time.
    let mut network = Network::on(genesis_with_delay(4, 3), seed);
    let follower = network.add_follower(20);
    let mut traders = Traders::new(follower);
    if let Some(behaviour) = BEHAVIOURS[(seed % 7) as usize] {
        network.corrupt(node(1 + (seed % 4) as u8), behaviour);
    }
    network.epochs(1);
    for _ in 0..6 {
        for _ in 0..4 {
            storm(&mut network, seed);
            traders.act(&mut network);
            network.epochs(1);
        }
        network.assert_consistent();
        network.heal();
        for _ in 0..5 {
            traders.act(&mut network);
            network.epochs(1);
        }
        network.assert_consistent();
    }
    traders.submit_again(&mut network);
    let quiet = network.until(100, |network| {
        traders.is_decided(network) && network.is_level()
    });
    assert!(quiet.is_some(), "schedule {seed} does not come to rest");
    network.assert_consistent();
    tally.add(traders.check(&network));
}

/// Something bad, for the next epoch or longer.
fn storm(network: &mut Network, seed: u64) {
    // From well within an epoch to longer than one.
    network.links = Links {
        least_ms: 1,
        most_ms: 50 + 150 * (seed % 9),
        loss: 40 * (seed % 5),
    };
    let nodes = network.nodes();
    let victim = nodes[network.random(nodes.len() as u64) as usize];
    match network.random(8) {
        0 => network.crash(victim),
        1 | 2 => {
            let actions = network.random(4) as usize;
            network.crash_soon(victim, actions);
        }
        3 => network.separate(victim, 1),
        4 => network.reunite(),
        5 => {
            let messages = network.random(4) as usize;
            network.crash_at_vote(victim, messages, Disk::Kept);
        }
        _ => {}
    }
    // Who is down does not stay down for long.
    for &id in &nodes {
        if network.random(2) == 0 {
            network.restart(id);
        }
    }
}

fn schedules(from: u64) {
    let mut tally = Tally::default();
    for seed in from..from + SCHEDULES {
        schedule(seed, &mut tally);
    }
    // Otherwise the test would say nothing.
    assert!(tally.contested > 0, "{tally:?}");
    for word in [
        "register-commit",
        "register",
        "set-target",
        "transfer-start",
        "transfer-accept",
        "transfer-cancel",
        "rotate-owner",
        "set-recovery",
        "recovery-start",
        "recovery-finish",
    ] {
        assert!(tally.words.contains_key(word), "no {word}: {tally:?}");
    }
}

#[test]
fn no_schedule_gives_a_name_two_owners_1() {
    schedules(0);
}

#[test]
fn no_schedule_gives_a_name_two_owners_2() {
    schedules(1000);
}

#[test]
fn no_schedule_gives_a_name_two_owners_3() {
    schedules(2000);
}

#[test]
fn no_schedule_gives_a_name_two_owners_4() {
    schedules(3000);
}

/// The first witness makes two blocks whenever it leads, so there is always
/// another block that a witness could vote for after a crash.
#[test]
fn a_witness_that_crashes_while_it_votes_never_votes_twice() {
    let (mut falls, mut blocks) = (0, 0);
    for seed in 0..48 {
        let mut network = Network::new(4, seed);
        network.corrupt(node(1), Behaviour::Equivocates);
        let follower = network.add_follower(20);
        network.epochs(1);
        for number in 100..120u8 {
            network.ask(follower, "", noted(number), &[&owner(number)]);
            for witness in 2..=4 {
                let id = node(witness);
                network.restart(id);
                match network.random(4) {
                    // Everything is stored, and none, some or all of the
                    // messages leave.
                    0 | 1 => {
                        let messages = network.random(6) as usize;
                        network.crash_at_vote(id, messages, Disk::Kept);
                    }
                    // Not even everything is stored.
                    2 => {
                        let actions = network.random(4) as usize;
                        network.crash_soon(id, actions);
                    }
                    _ => {}
                }
            }
            network.epochs(1);
            network.assert_consistent();
        }
        network.heal();
        network.epochs(6);
        blocks += network.assert_consistent();
        falls += network.falls();
    }
    assert!(falls > 48, "only {falls} crashes");
    assert!(blocks > 24, "only {blocks} blocks became final");
}

/// A witness loses its disk just after it voted, in an epoch whose leader made
/// two blocks. Returns the network a while later, and in which epoch it was.
fn after_a_loss(seed: u64, disk: Disk) -> (Network, Option<u64>) {
    let victim = node(2 + (seed % 3) as u8);
    let mut network = Network::new(4, seed);
    network.corrupt(node(1), Behaviour::TwoBlocks);
    let follower = network.add_follower(20);
    network.epochs(1);
    let mut lost = None;
    for number in 100..140u8 {
        network.ask(follower, "", noted(number), &[&owner(number)]);
        let epoch = network.epoch();
        if network.genesis.leader(epoch) == node(1) {
            network.crash_at_vote(victim, usize::MAX, disk);
        }
        network.epochs(1);
        if network.falls() > 0 {
            lost = Some(epoch);
            break;
        }
    }
    (network, lost)
}

#[test]
fn a_witness_that_lost_its_disk_and_says_so_does_not_vote_twice() {
    let mut losses = 0;
    for seed in 0..12 {
        let victim = node(2 + (seed % 3) as u8);
        let (mut network, lost) = after_a_loss(seed, Disk::Lost);
        let Some(lost) = lost else {
            continue;
        };
        losses += 1;
        network.epochs(KEEP_EPOCHS - 2);
        network.assert_consistent();
        let silent = network.last_vote(victim).expect("it voted before");
        assert!(silent <= lost + 1, "{seed}: {lost}, {silent}");
        // Then it helps again.
        for number in 140..160u8 {
            network.ask(node(20), "", noted(number), &[&owner(number)]);
            network.epochs(1);
        }
        network.epochs(6);
        network.assert_consistent();
        let last = network.last_vote(victim).expect("it voted before");
        assert!(last > lost + KEEP_EPOCHS, "{seed}: {lost}, {last}");
    }
    assert!(losses > 6, "only {losses} losses");
}

/// Why it has to be said. This also shows that the simulation notices a second
/// vote.
#[test]
fn a_witness_that_lost_its_disk_unnoticed_can_vote_twice() {
    let mut twice = 0;
    for seed in 0..12 {
        let (network, _) = after_a_loss(seed, Disk::LostUnnoticed);
        twice += network.double_votes().len();
    }
    assert!(twice > 0);
}

/// All witnesses of a new ledger have a new store, and none can know that the
/// others have one as well.
#[test]
fn a_new_ledger_begins_after_the_silence() {
    let mut network = Network::new(4, 8);
    let follower = network.add_follower(20);
    for number in 1..=4 {
        network.delete_disk(node(number));
    }
    network.epochs(1);
    let id = network.ask(follower, "", noted(100), &[&owner(100)]);
    network.epochs(SILENT_EPOCHS - 2);
    for number in 1..=4 {
        assert_eq!(network.last_vote(node(number)), None);
    }
    let after = network.until(30, |network| network.is_final(follower, id));
    assert!(after.is_some());
    network.assert_consistent();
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
