// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What owners, administrators, managers and recovery keys can do with names,
//! on a ledger that four witnesses run.
//!
//! What is done is submitted by a follower and waited for until every node has
//! it. What is refused is judged by the last final state, as every node does
//! it.

mod support;

use support::{DAY_MS, EPOCH_MS, Network, name, owner, recorded, registration, shows, single};
use tur_names::codes::NamesCode;
use tur_names::op::{Operation, Permission, Recovery, SubnameMode, TargetChoice};
use tur_names::record::{Change, Mode, NameRecord};
use tur_names::{Action, LedgerId, OpId, OwnerSecret, OwnerSpec, SignedOperation};
use tur_network::NodeId;

const NAME: &str = "example.tur";
const CHILD: &str = "shop.example.tur";

/// The delay of every recovery here.
const DELAY_MS: u64 = 10 * EPOCH_MS;

struct Town {
    network: Network,
    /// The follower that everybody here uses.
    office: NodeId,
}

impl Town {
    fn new() -> Town {
        let mut network = Network::new(4, 11);
        let office = network.add_follower(20);
        network.epochs(1);
        Town { network, office }
    }

    /// With `example.tur` of owner 1, showing site 1.
    fn with_name() -> Town {
        let mut town = Town::new();
        town.network.register(town.office, NAME, 1, shows(1));
        town
    }

    fn done(&mut self, subject: &str, action: Action, signers: &[&OwnerSecret]) -> OpId {
        self.network.done(self.office, subject, action, signers)
    }

    /// Why an operation is refused now.
    fn refused(&self, subject: &str, action: Action, signers: &[&OwnerSecret]) -> NamesCode {
        let operation = self.network.sign_on(self.office, subject, action, signers);
        self.judged(&operation)
            .expect_err("it should have been refused")
    }

    fn judged(&self, operation: &SignedOperation) -> Result<(), NamesCode> {
        let verified = operation.verify().expect("good signatures");
        let chain = self.network.follower(self.office).chain();
        chain
            .final_state()
            .check(&verified, self.network.now())
            .map_err(|error| error.code)
    }

    fn record(&self, subject: &str) -> &NameRecord {
        self.network.record(self.office, subject)
    }

    fn offer(&self, to: OwnerSpec) -> Action {
        Action::TransferStart {
            to,
            keep_target: true,
            expires_at: self.network.now() + DAY_MS,
            note_hash: None,
        }
    }

    /// The name goes from one owner to another.
    fn transfer(&mut self, subject: &str, from: u8, to: u8) {
        let offer = self.offer(single(to));
        let transfer = self.done(subject, offer, &[&owner(from)]);
        self.done(subject, accept(transfer), &[&owner(to)]);
        assert_eq!(self.record(subject).owner, single(to));
    }

    fn with_recovery() -> Town {
        let mut town = Town::with_name();
        let recovery = Some(Recovery::new(single(9), DELAY_MS));
        town.done(NAME, Action::SetRecovery { recovery }, &[&owner(1)]);
        town
    }
}

fn accept(transfer: OpId) -> Action {
    Action::TransferAccept {
        transfer,
        target: TargetChoice::Keep,
    }
}

fn target(number: u8) -> Action {
    Action::SetTarget {
        target: Some(shows(number)),
    }
}

fn delegated(child: &str, manager: u8) -> Action {
    Action::SubnameCreate {
        child: name(child),
        mode: SubnameMode::Delegated {
            manager: Some(owner(manager).key()),
        },
    }
}

fn independent(child: &str, number: u8) -> Action {
    Action::SubnameCreate {
        child: name(child),
        mode: SubnameMode::Independent {
            owner: single(number),
        },
    }
}

fn recover_for(number: u8) -> Action {
    Action::RecoveryStart {
        new_owner: single(number),
    }
}

fn cancel_of(recovery: OpId) -> Action {
    Action::RecoveryCancel { recovery }
}

fn finish_of(recovery: OpId) -> Action {
    Action::RecoveryFinish { recovery }
}

/// Two of the owners 21, 22 and 23.
fn two_of_three() -> OwnerSpec {
    let keys = vec![owner(21).key(), owner(22).key(), owner(23).key()];
    OwnerSpec::new(keys, 2).expect("2 of 3")
}

// ----- Names below ----------------------------------------------------------

#[test]
fn a_delegated_name_goes_along_with_a_transfer_and_loses_its_manager() {
    let mut town = Town::with_name();
    town.done(NAME, delegated(CHILD, 3), &[&owner(1)]);
    town.done(CHILD, target(3), &[&owner(3)]);
    town.transfer(NAME, 1, 2);

    let child = town.record(CHILD);
    assert_eq!(child.owner, single(2));
    assert_eq!(child.manager, None);
    assert_eq!(child.epoch, 2);
    // It shows what it showed, until the new owner says otherwise.
    assert_eq!(child.target, Some(shows(3)));
    for number in [1, 3] {
        let code = town.refused(CHILD, target(4), &[&owner(number)]);
        assert_eq!(code, NamesCode::NotAuthorised);
    }
    town.done(CHILD, target(5), &[&owner(2)]);
}

#[test]
fn an_independent_name_outlives_the_owner_above_and_is_transferred_by_itself() {
    let mut town = Town::with_name();
    town.done(NAME, independent(CHILD, 4), &[&owner(1)]);
    let before = town.record(CHILD).clone();
    town.transfer(NAME, 1, 2);
    assert_eq!(*town.record(CHILD), before);
    // Neither the old nor the new owner above has a say.
    for number in [1, 2] {
        let code = town.refused(CHILD, target(9), &[&owner(number)]);
        assert_eq!(code, NamesCode::NotAuthorised);
    }
    let child = name(CHILD);
    let code = town.refused(NAME, Action::SubnameRemove { child }, &[&owner(2)]);
    assert_eq!(code, NamesCode::ChildIndependent);

    town.transfer(CHILD, 4, 5);
    assert_eq!(town.record(NAME).owner, single(2));
    assert_eq!(town.record(CHILD).epoch, 2);
}

#[test]
fn a_released_name_belongs_to_its_owner_for_good() {
    let mut town = Town::with_name();
    town.done(NAME, delegated(CHILD, 3), &[&owner(1)]);
    let child = name(CHILD);
    town.done(NAME, Action::SubnameRelease { child }, &[&owner(1)]);
    let record = town.record(CHILD);
    assert_eq!(record.mode, Mode::Independent);
    assert_eq!((record.owner.clone(), record.manager), (single(1), None));
    town.transfer(NAME, 1, 2);
    assert_eq!(town.record(CHILD).owner, single(1));
    town.done(CHILD, target(6), &[&owner(1)]);
}

#[test]
fn an_administrator_for_names_below_can_do_that_and_nothing_else() {
    let mut town = Town::with_name();
    let appoint = Action::SetAdmin {
        key: owner(7).key(),
        permissions: vec![Permission::Subnames],
        until: town.network.now() + DAY_MS,
    };
    let appointment = town.done(NAME, appoint, &[&owner(1)]);
    town.done(NAME, delegated(CHILD, 3), &[&owner(7)]);
    let child = name(CHILD);
    let offer = town.offer(single(7));
    for action in [
        target(7),
        independent("mail.example.tur", 7),
        Action::SubnameRemove {
            child: child.clone(),
        },
        Action::SubnameRelease { child },
        Action::RemoveAdmin {
            key: owner(7).key(),
            appointment,
        },
        Action::RotateOwner {
            new_owner: single(7),
        },
        offer,
    ] {
        let word = action.word();
        let code = town.refused(NAME, action, &[&owner(7)]);
        assert_eq!(code, NamesCode::PermissionMissing, "{word}");
    }
}

#[test]
fn a_transfer_ends_every_appointment() {
    let mut town = Town::with_name();
    let appoint = Action::SetAdmin {
        key: owner(7).key(),
        permissions: vec![Permission::Target],
        until: town.network.now() + DAY_MS,
    };
    town.done(NAME, appoint, &[&owner(1)]);
    town.done(NAME, target(7), &[&owner(7)]);
    let kept = town
        .network
        .sign_on(town.office, NAME, target(8), &[&owner(7)]);
    town.transfer(NAME, 1, 2);
    assert!(town.record(NAME).admins.is_empty());
    assert_eq!(town.judged(&kept), Err(NamesCode::OpWrongEpoch));
    let code = town.refused(NAME, target(8), &[&owner(7)]);
    assert_eq!(code, NamesCode::NotAuthorised);
}

#[test]
fn while_a_name_is_offered_nothing_below_it_changes() {
    let mut town = Town::with_name();
    town.done(NAME, delegated(CHILD, 3), &[&owner(1)]);
    let offer = town.offer(single(2));
    let transfer = town.done(NAME, offer, &[&owner(1)]);
    let child = name(CHILD);
    for (subject, action, signer) in [
        (NAME, target(4), 1),
        (NAME, delegated("mail.example.tur", 3), 1),
        (NAME, independent("mail.example.tur", 1), 1),
        (NAME, delegated(CHILD, 4), 1),
        (
            NAME,
            Action::SubnameRemove {
                child: child.clone(),
            },
            1,
        ),
        (NAME, Action::SubnameRelease { child }, 1),
        (CHILD, target(4), 1),
        (CHILD, target(4), 3),
    ] {
        let word = action.word();
        let code = town.refused(subject, action, &[&owner(signer)]);
        assert_eq!(code, NamesCode::TransferPending, "{word} on {subject}");
    }
    // The recipient sees what comes along.
    let answer = town.network.follower(town.office).below(&name(NAME));
    assert_eq!(answer.value.included, [town.record(CHILD)]);
    assert!(answer.value.not_included.is_empty());
    assert!(answer.verified_as_of.is_some());
    // What was offered is what is transferred.
    let shown = town.record(CHILD).target;
    town.done(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(town.record(CHILD).target, shown);
}

// ----- Owners with several keys ---------------------------------------------

#[test]
fn an_owner_with_three_keys_needs_two_of_them() {
    let mut town = Town::with_name();
    let offer = town.offer(two_of_three());
    let transfer = town.done(NAME, offer, &[&owner(1)]);
    // One of the recipients alone cannot accept.
    let code = town.refused(NAME, accept(transfer), &[&owner(21)]);
    assert_eq!(code, NamesCode::ThresholdNotMet);
    // Nor can a stranger help.
    let code = town.refused(NAME, accept(transfer), &[&owner(21), &owner(5)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    town.done(NAME, accept(transfer), &[&owner(21), &owner(23)]);
    assert_eq!(town.record(NAME).owner, two_of_three());

    let code = town.refused(NAME, target(2), &[&owner(22)]);
    assert_eq!(code, NamesCode::ThresholdNotMet);
    town.done(NAME, target(2), &[&owner(22), &owner(23)]);
    town.done(NAME, target(3), &[&owner(21), &owner(22), &owner(23)]);
    assert_eq!(town.record(NAME).target, Some(shows(3)));
}

#[test]
fn an_owner_changes_keys_without_giving_the_name_away() {
    let mut town = Town::with_recovery();
    town.done(NAME, delegated(CHILD, 3), &[&owner(1)]);
    let rotate = Action::RotateOwner {
        new_owner: two_of_three(),
    };
    // The new keys have to sign as well, as many as they need later.
    for signers in [vec![1], vec![1, 21]] {
        let secrets: Vec<OwnerSecret> = signers.into_iter().map(owner).collect();
        let secrets: Vec<&OwnerSecret> = secrets.iter().collect();
        let code = town.refused(NAME, rotate.clone(), &secrets);
        assert_eq!(code, NamesCode::NewOwnerUnproven);
    }
    town.done(NAME, rotate, &[&owner(1), &owner(21), &owner(22)]);
    let record = town.record(NAME);
    assert_eq!((record.owner.clone(), record.epoch), (two_of_three(), 2));
    assert!(record.recovery.is_some());
    assert_eq!(town.record(CHILD).manager, Some(owner(3).key()));
    let last = record.history.last().map(|entry| &entry.change);
    assert!(matches!(last, Some(Change::Rotated { .. })));
    let code = town.refused(NAME, target(2), &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    town.done(NAME, target(2), &[&owner(21), &owner(22)]);
}

// ----- Recovery -------------------------------------------------------------

#[test]
fn everybody_sees_a_recovery_and_the_owner_stops_it() {
    let mut town = Town::with_recovery();
    let started = town.done(NAME, recover_for(10), &[&owner(9), &owner(10)]);
    let follower = town.network.follower(town.office);
    let seen = follower.recoveries_of(&owner(1).key()).value;
    assert_eq!(seen.len(), 1);
    let pending = seen[0].pending_recovery.as_ref().expect("it is pending");
    assert_eq!((pending.id, &pending.new_owner), (started, &single(10)));
    assert_eq!(pending.ready_at, pending.started_at + DELAY_MS);

    town.done(NAME, cancel_of(started), &[&owner(1)]);
    town.network.epochs(12);
    let code = town.refused(NAME, finish_of(started), &[&owner(9)]);
    assert_eq!(code, NamesCode::RecoveryNotPending);
    assert_eq!(town.record(NAME).owner, single(1));
}

#[test]
fn a_name_whose_key_is_lost_is_recovered_after_the_delay() {
    let mut town = Town::with_recovery();
    // Nobody has the key of owner 1 any more.
    let started = town.done(NAME, recover_for(10), &[&owner(9), &owner(10)]);
    let early = town.refused(NAME, finish_of(started), &[&owner(9)]);
    assert_eq!(early, NamesCode::RecoveryTooEarly);
    town.network.epochs(11);
    // Not even now can the new owner take it without the recovery keys.
    let code = town.refused(NAME, finish_of(started), &[&owner(10)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    town.done(NAME, finish_of(started), &[&owner(9)]);
    let record = town.record(NAME);
    assert_eq!((record.owner.clone(), record.epoch), (single(10), 2));
    let code = town.refused(NAME, target(2), &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    town.done(NAME, target(2), &[&owner(10)]);
}

#[test]
fn recovery_keys_that_watch_stop_a_thief() {
    let mut town = Town::with_name();
    let recovery = Some(Recovery {
        owner_can_cancel: false,
        guard_ms: 2 * DELAY_MS,
        ..Recovery::new(single(9), DELAY_MS)
    });
    town.done(NAME, Action::SetRecovery { recovery }, &[&owner(1)]);
    // The thief uses the key of owner 1, and the recovery keys see it.
    let offer = town.offer(single(2));
    let change = town.done(NAME, offer, &[&owner(1)]);
    let follower = town.network.follower(town.office);
    let seen = follower.guarded_by(&owner(9).key()).value;
    assert_eq!(seen, [town.record(NAME)]);
    town.done(NAME, Action::GuardVeto { change }, &[&owner(9)]);
    // The recovery is signed, and then the thief changes the name all the time.
    let start = town
        .network
        .sign_on(town.office, NAME, recover_for(10), &[&owner(9), &owner(10)]);
    town.done(NAME, target(2), &[&owner(1)]);
    let office = town.office;
    let started = town.network.submit(office, start);
    town.network.ask(office, NAME, target(3), &[&owner(1)]);
    let recorded = town
        .network
        .until(20, |network| network.is_final(office, started));
    assert!(recorded.is_some());
    let code = town.refused(NAME, cancel_of(started), &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryNotCancellable);
    town.done(NAME, target(4), &[&owner(1)]);
    town.network.epochs(11);
    town.done(NAME, finish_of(started), &[&owner(9)]);
    assert_eq!(town.record(NAME).owner, single(10));
}

#[test]
fn nobody_accepts_a_name_while_it_is_being_recovered() {
    let mut town = Town::with_recovery();
    let offer = town.offer(single(2));
    let transfer = town.done(NAME, offer, &[&owner(1)]);
    // Bob signs, and before that counts, a recovery starts.
    let accepted = town
        .network
        .sign_on(town.office, NAME, accept(transfer), &[&owner(2)]);
    let started = town.done(NAME, recover_for(10), &[&owner(9), &owner(10)]);
    let judged = town.judged(&accepted);
    assert_eq!(judged, Err(NamesCode::TransferDuringRecovery));
    // The owner stops it, and what Bob signed is still good.
    town.done(NAME, cancel_of(started), &[&owner(1)]);
    let office = town.office;
    let id = town.network.submit(office, accepted);
    let after = town
        .network
        .until(20, |network| network.is_final(office, id));
    assert!(after.is_some());
    assert_eq!(town.record(NAME).owner, single(2));
}

// ----- Registration ---------------------------------------------------------

#[test]
fn a_witness_that_sees_a_registration_cannot_take_the_name() {
    let mut town = Town::new();
    let office = town.office;
    town.network.announce(office, NAME, 1);
    // Alice (1) shows the name now. Mallory (2) reads it in the message, and
    // is a witness: Mallory's own registration comes to every witness first.
    let alice = town.network.sign_on(
        office,
        NAME,
        registration(single(1), Some(shows(1))),
        &[&owner(1)],
    );
    let stolen = registration(single(2), Some(shows(2)));
    let stolen = town.network.sign_on(office, NAME, stolen, &[&owner(2)]);
    assert_eq!(town.judged(&stolen), Err(NamesCode::CommitmentMissing));
    let late = support::announcement(&town.network.genesis, NAME, &single(2));
    let late = town.network.ask(office, "", late, &[&owner(2)]);
    town.network.shout(office, &stolen);
    let stolen = town.network.submit(office, stolen);
    let alice = town.network.submit(office, alice);
    let decided = town.network.until(50, |network| {
        network.is_final(office, late)
            && network.is_final(office, alice)
            && network.outcome(office, stolen).is_some()
    });
    assert!(decided.is_some());
    assert_eq!(town.record(NAME).owner, single(1));
    let refusal = town.network.refusal(office, stolen);
    assert_eq!(refusal, Some(NamesCode::NameTaken));
}

/// What Mallory (2) does who leads the next epoch and has just read a name in
/// a registration: only Mallory's announcement of the same name is in the next
/// block. Returns Mallory's registration.
fn mallory_runs_ahead(town: &mut Town) -> SignedOperation {
    let network = &mut town.network;
    let next = network.genesis.epoch_at(network.now()) + 1;
    let mallory = network.genesis.leader(next);
    let late = support::announcement(&network.genesis, NAME, &single(2));
    let late = network.sign_on(town.office, "", late, &[&owner(2)]);
    network.favour(mallory, late);
    let stolen = registration(single(2), Some(shows(2)));
    network.sign_on(town.office, NAME, stolen, &[&owner(2)])
}

/// Sends registrations to all witnesses in every epoch, in this order, until
/// one of them is final. A witness keeps only what is valid when it comes.
fn insist(town: &mut Town, registrations: &[SignedOperation]) {
    let office = town.office;
    for _ in 0..50 {
        let state = town.network.follower(office).chain().final_state();
        if state.record(&name(NAME)).is_some() {
            return;
        }
        for registration in registrations {
            town.network.shout(office, registration);
        }
        town.network.epochs(1);
    }
    panic!("nobody got the name");
}

#[test]
fn whoever_shows_the_name_too_early_can_lose_it_to_a_witness() {
    let mut town = Town::new();
    let office = town.office;
    // Mallory must not lead the epoch in which Mallory's registration can be
    // in a block, because whoever made two blocks lost touch with the others.
    loop {
        let genesis = &town.network.genesis;
        let epoch = genesis.epoch_at(town.network.now());
        if genesis.leader(epoch + 1) != genesis.leader(epoch + 2 + support::COMMIT_EPOCHS) {
            break;
        }
        town.network.epochs(1);
    }
    // Alice (1) is impatient and shows both to everybody.
    let first = support::announcement(&town.network.genesis, NAME, &single(1));
    let first = town.network.sign_on(office, "", first, &[&owner(1)]);
    let second = registration(single(1), Some(shows(1)));
    let second = town.network.sign_on(office, NAME, second, &[&owner(1)]);
    town.network.shout(office, &first);
    town.network.shout(office, &second);
    let stolen = mallory_runs_ahead(&mut town);
    insist(&mut town, &[second, stolen]);
    assert_eq!(town.record(NAME).owner, single(2));
    assert!(town.network.halted().is_empty());
}

#[test]
fn a_follower_shows_the_name_when_nobody_can_be_first_any_more() {
    let mut town = Town::new();
    let office = town.office;
    // Alice gives both to the follower at once, and that one waits.
    let first = support::announcement(&town.network.genesis, NAME, &single(1));
    town.network.ask(office, "", first, &[&owner(1)]);
    let second = registration(single(1), Some(shows(1)));
    let second = town.network.ask(office, NAME, second, &[&owner(1)]);
    let held = |network: &Network| {
        let tracked = network.follower(office).tracked().get(&second);
        tracked.is_some_and(|tracked| tracked.is_held())
    };
    assert!(held(&town.network));
    let shown = town.network.until(50, |network| !held(network));
    assert!(shown.is_some_and(|epochs| epochs >= support::COMMIT_EPOCHS));
    // Now Mallory reads the name, leads the next epoch, and is too late.
    let stolen = mallory_runs_ahead(&mut town);
    insist(&mut town, &[stolen]);
    assert_eq!(town.record(NAME).owner, single(1));
}

#[test]
fn a_key_announces_only_so_many_names_in_a_day() {
    let mut town = Town::new();
    let action = |town: &Town, number: u8| {
        let subject = format!("name-{number}.tur");
        support::announcement(&town.network.genesis, &subject, &single(1))
    };
    for number in 0..5 {
        let announced = action(&town, number);
        town.done("", announced, &[&owner(1)]);
    }
    let code = town.refused("", action(&town, 5), &[&owner(1)]);
    assert_eq!(code, NamesCode::RegistrationLimit);
    // Another key has a limit of its own.
    let announced = action(&town, 5);
    town.done("", announced, &[&owner(2)]);
}

// ----- Replays --------------------------------------------------------------

#[test]
fn an_operation_counts_once_and_on_one_ledger() {
    let mut town = Town::with_name();
    let office = town.office;
    let once = town.network.sign_on(office, NAME, target(2), &[&owner(1)]);
    let id = town.network.submit(office, once.clone());
    let after = town
        .network
        .until(20, |network| network.is_final(office, id));
    assert!(after.is_some());
    town.done(NAME, target(3), &[&owner(1)]);
    assert_eq!(town.judged(&once), Err(NamesCode::OpWrongVersion));
    let state = town.network.follower(office).chain().final_state();
    assert!(recorded(state, NAME, &id));

    let record = town.record(NAME);
    let elsewhere = Operation {
        ledger: LedgerId::from_bytes([1; 32]),
        name: Some(record.name.clone()),
        epoch: record.epoch,
        version: record.version,
        valid_until: town.network.now() + DAY_MS,
        action: target(4),
    };
    let elsewhere = SignedOperation::sign(&elsewhere, &[&owner(1)]).expect("signed");
    assert_eq!(town.judged(&elsewhere), Err(NamesCode::OpWrongLedger));
}
