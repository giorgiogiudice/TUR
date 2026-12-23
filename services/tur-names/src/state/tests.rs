// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

use super::*;
use crate::op::{Pin, Recovery, SignedOperation};
use crate::owner::OwnerSecret;
use crate::testing::{
    DAY_MS as DAY, SALT, announce, genesis, last_moment, name, owner, register, shows, sign_at,
    signed, site,
};
use tur_network::ContentId;

const NAME: &str = "example.tur";
const CHILD: &str = "www.example.tur";

/// A ledger without blocks: operations are applied one by one.
struct Ledger {
    state: State,
    at: u64,
    height: u64,
}

impl Ledger {
    fn new() -> Ledger {
        Ledger {
            state: State::new(&genesis(4)),
            at: 1000,
            height: 1,
        }
    }

    /// With `example.tur` of owner 1, showing site 1.
    fn with_name() -> Ledger {
        let mut ledger = Ledger::new();
        ledger.registered(NAME, 1);
        ledger
    }

    /// Announces a name as long ago as the rules want at least.
    fn announced(&mut self, subject: &str, number: u8) {
        let action = announce(&self.state, subject, number);
        let at = self.at - 1000;
        let operation = sign_at(&self.state, at, "", action, at + DAY, &[&owner(number)]);
        let operation = operation.verify().expect("good signatures");
        self.state
            .apply(&operation, at, self.height)
            .expect("announced");
    }

    fn registered(&mut self, subject: &str, number: u8) {
        self.announced(subject, number);
        self.ok(subject, register(number), &[&owner(number)]);
    }

    fn try_apply(
        &mut self,
        subject: &str,
        action: Action,
        signers: &[&OwnerSecret],
    ) -> Result<OpId, NamesError> {
        let operation = self.sign(subject, action, signers);
        self.apply(&operation)
    }

    /// Signs for the state that a name has at this time.
    fn sign(&self, subject: &str, action: Action, signers: &[&OwnerSecret]) -> VerifiedOperation {
        let last = last_moment(&action, self.at);
        sign_at(&self.state, self.at, subject, action, last, signers)
            .verify()
            .expect("good signatures")
    }

    fn apply(&mut self, operation: &VerifiedOperation) -> Result<OpId, NamesError> {
        let before = self.state.clone();
        let result = self.state.apply(operation, self.at, self.height);
        self.height += 1;
        match result {
            Ok(applied) => {
                assert_eq!(applied.operation, operation.id());
                assert_ne!(self.state.hash(), before.hash());
                Ok(applied.operation)
            }
            Err(error) => {
                assert_eq!(self.state, before, "a refusal changes nothing");
                Err(error)
            }
        }
    }

    fn ok(&mut self, subject: &str, action: Action, signers: &[&OwnerSecret]) -> OpId {
        let word = action.word();
        self.try_apply(subject, action, signers)
            .unwrap_or_else(|error| panic!("{word} on {subject}: {error}"))
    }

    fn refused(&mut self, subject: &str, action: Action, signers: &[&OwnerSecret]) -> NamesCode {
        let word = action.word();
        match self.try_apply(subject, action, signers) {
            Ok(_) => panic!("{word} on {subject} was not refused"),
            Err(error) => error.code,
        }
    }

    fn record(&self, subject: &str) -> &NameRecord {
        self.state.record(&name(subject)).expect("it exists")
    }
}

fn single(number: u8) -> OwnerSpec {
    OwnerSpec::single(owner(number).key())
}

/// A state with these records and nothing else.
fn restore(records: Vec<NameRecord>) -> Result<State, NamesError> {
    let (removed, counts, committed, spent) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    State::restore(&genesis(4), records, removed, counts, committed, spent)
}

fn target(number: u8) -> Action {
    Action::SetTarget {
        target: Some(shows(number)),
    }
}

fn admin(number: u8, permissions: &[Permission]) -> Action {
    Action::SetAdmin {
        key: owner(number).key(),
        permissions: permissions.to_vec(),
        until: 10 * DAY,
    }
}

fn offer_to(number: u8) -> Action {
    Action::TransferStart {
        to: single(number),
        keep_target: true,
        expires_at: 5 * DAY,
        note_hash: None,
    }
}

fn accept(transfer: OpId) -> Action {
    Action::TransferAccept {
        transfer,
        target: TargetChoice::Keep,
    }
}

fn recovery(number: u8) -> Action {
    Action::SetRecovery {
        recovery: Some(Recovery::new(single(number), DAY)),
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

fn guard_finish(change: OpId) -> Action {
    Action::GuardFinish { change }
}

fn dismiss(number: u8, appointment: OpId) -> Action {
    Action::RemoveAdmin {
        key: owner(number).key(),
        appointment,
    }
}

/// The identifier of an operation that nobody has seen.
fn unknown() -> OpId {
    OpId::from_bytes([1; 32])
}

fn delegate(manager: Option<u8>) -> Action {
    Action::SubnameCreate {
        child: name(CHILD),
        mode: SubnameMode::Delegated {
            manager: manager.map(|number| owner(number).key()),
        },
    }
}

fn give_child_to(number: u8) -> Action {
    Action::SubnameCreate {
        child: name(CHILD),
        mode: SubnameMode::Independent {
            owner: single(number),
        },
    }
}

#[test]
fn a_registration_makes_a_record() {
    let ledger = Ledger::with_name();
    let record = ledger.record(NAME);
    assert_eq!(record.owner, single(1));
    assert_eq!((record.epoch, record.version), (1, 1));
    assert_eq!(record.target, Some(shows(1)));
    assert_eq!(record.mode, Mode::TopLevel);
    assert_eq!(record.created_at, 1000);
    assert_eq!(record.id, name(NAME).id(&ledger.state.ledger()));
    assert_eq!(record.history.len(), 1);
    assert_eq!(record.history[0].signers, vec![owner(1).key()]);
}

#[test]
fn only_names_directly_under_an_open_suffix_are_registered() {
    let mut ledger = Ledger::with_name();
    for closed in ["example.com", "a.example.tur", "a.b.tur", "tur.com"] {
        let code = ledger.refused(closed, register(1), &[&owner(1)]);
        assert_eq!(code, NamesCode::SuffixClosed, "{closed}");
    }
    ledger.registered("example.ai", 2);
}

#[test]
fn the_first_registration_gets_the_name() {
    let mut ledger = Ledger::new();
    ledger.announced(NAME, 1);
    ledger.announced(NAME, 2);
    let first = signed(&ledger.state, NAME, register(1), &[&owner(1)]);
    let second = signed(&ledger.state, NAME, register(2), &[&owner(2)]);
    ledger.apply(&first).expect("the first");
    let error = ledger.apply(&second).expect_err("the second");
    assert_eq!(error.code, NamesCode::NameTaken);
    // The first one again is no better.
    let error = ledger.apply(&first).expect_err("again");
    assert_eq!(error.code, NamesCode::NameTaken);
    assert_eq!(ledger.record(NAME).owner, single(1));
}

#[test]
fn a_registration_is_signed_by_the_owner() {
    let mut ledger = Ledger::new();
    let code = ledger.refused(NAME, register(1), &[&owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    let code = ledger.refused(NAME, register(1), &[&owner(1), &owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
}

#[test]
fn a_key_announces_so_many_names_in_a_day() {
    let mut ledger = Ledger::new();
    let make = |ledger: &Ledger, text: &str, number: u8| announce(&ledger.state, text, number);
    for number in 0..5 {
        let action = make(&ledger, &format!("name{number}.tur"), 1);
        ledger.ok("", action, &[&owner(1)]);
    }
    let sixth = make(&ledger, "name5.tur", 1);
    let code = ledger.refused("", sixth.clone(), &[&owner(1)]);
    assert_eq!(code, NamesCode::RegistrationLimit);
    assert!(code.may_pass());
    // With another key it does not help to sign as well.
    let code = ledger.refused("", sixth.clone(), &[&owner(1), &owner(2)]);
    assert_eq!(code, NamesCode::RegistrationLimit);
    let other = make(&ledger, "name5.tur", 2);
    ledger.ok("", other, &[&owner(2)]);
    ledger.at = DAY - 1;
    let code = ledger.refused("", sixth.clone(), &[&owner(1)]);
    assert_eq!(code, NamesCode::RegistrationLimit);
    ledger.at = DAY;
    ledger.ok("", sixth, &[&owner(1)]);
    // What does not count any more is not kept.
    assert_eq!(ledger.state.registrations().count(), 1);
}

#[test]
fn nobody_else_uses_up_the_limit_of_a_key() {
    let mut ledger = Ledger::new();
    // Owner 2 names owner 1 as the second key and signs alone.
    let both = OwnerSpec::new(vec![owner(1).key(), owner(2).key()], 1).expect("1 of 2");
    for number in 0..5 {
        let subject = name(&format!("name{number}.tur"));
        let action = Action::RegisterCommit {
            commitment: commitment(&ledger.state.ledger(), &subject, &both, &SALT),
        };
        ledger.ok("", action, &[&owner(2)]);
    }
    let action = announce(&ledger.state, "mine.tur", 1);
    ledger.ok("", action, &[&owner(1)]);
}

#[test]
fn an_operation_is_for_one_ledger_and_for_a_time() {
    let mut ledger = Ledger::with_name();
    let make = |ledger_id: LedgerId, valid_until: u64| {
        let operation = Operation {
            ledger: ledger_id,
            name: Some(name(NAME)),
            epoch: 1,
            version: 1,
            valid_until,
            action: target(2),
        };
        SignedOperation::sign(&operation, &[&owner(1)])
            .and_then(|signed| signed.verify())
            .expect("signed")
    };
    let here = ledger.state.ledger();
    let elsewhere = make(LedgerId::from_bytes([1; 32]), DAY);
    let error = ledger.apply(&elsewhere).expect_err("another ledger");
    assert_eq!(error.code, NamesCode::OpWrongLedger);
    let error = ledger.apply(&make(here, 999)).expect_err("too late");
    assert_eq!(error.code, NamesCode::OpExpired);
    // The last moment counts.
    ledger.apply(&make(here, 1000)).expect("just in time");
}

#[test]
fn an_operation_is_for_one_version() {
    let mut ledger = Ledger::with_name();
    let first = signed(&ledger.state, NAME, target(2), &[&owner(1)]);
    let second = signed(&ledger.state, NAME, target(3), &[&owner(1)]);
    ledger.apply(&first).expect("the first");
    for late in [&first, &second] {
        let error = ledger.apply(late).expect_err("the version moved on");
        assert_eq!(error.code, NamesCode::OpWrongVersion);
    }
    let ahead = signed(&ledger.state, NAME, target(3), &[&owner(1)]);
    let mut other = Ledger::with_name();
    let error = other.apply(&ahead).expect_err("ahead");
    assert_eq!(error.code, NamesCode::OpAhead);
    assert!(matches!(
        other.state.judge(&ahead, other.at),
        Verdict::NotYet(_)
    ));
    assert_eq!(ledger.state.judge(&ahead, ledger.at), Verdict::Valid);
    assert!(matches!(
        ledger.state.judge(&first, ledger.at),
        Verdict::Never(_)
    ));
}

#[test]
fn a_name_that_does_not_exist_cannot_be_changed() {
    let mut ledger = Ledger::with_name();
    let code = ledger.refused("other.tur", target(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::NameUnknown);
}

#[test]
fn the_target_is_changed_and_removed() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, target(2), &[&owner(1)]);
    assert_eq!(ledger.record(NAME).target, Some(shows(2)));
    ledger.ok(NAME, Action::SetTarget { target: None }, &[&owner(1)]);
    assert_eq!(ledger.record(NAME).target, None);
    assert_eq!(ledger.record(NAME).version, 3);
    let code = ledger.refused(NAME, target(1), &[&owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
}

#[test]
fn an_administrator_does_what_it_may_and_no_more() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, admin(2, &[Permission::Target]), &[&owner(1)]);
    ledger.ok(NAME, target(2), &[&owner(2)]);
    for action in [
        delegate(None),
        admin(3, &[Permission::Target]),
        dismiss(2, unknown()),
        recovery(2),
        offer_to(2),
    ] {
        let code = ledger.refused(NAME, action, &[&owner(2)]);
        assert_eq!(code, NamesCode::PermissionMissing);
    }
    // To give a name away for good is for the owner, whatever is permitted.
    ledger.ok(
        NAME,
        admin(2, &[Permission::Target, Permission::Subnames]),
        &[&owner(1)],
    );
    ledger.ok(NAME, delegate(None), &[&owner(2)]);
    let child = name("mail.example.tur");
    let independent = Action::SubnameCreate {
        child: child.clone(),
        mode: SubnameMode::Independent { owner: single(2) },
    };
    let release = Action::SubnameRelease { child: name(CHILD) };
    let remove = Action::SubnameRemove { child: name(CHILD) };
    for action in [independent, release, remove] {
        let code = ledger.refused(NAME, action, &[&owner(2)]);
        assert_eq!(code, NamesCode::PermissionMissing);
    }
    ledger.at = 10 * DAY;
    ledger.ok(NAME, target(3), &[&owner(2)]);
    ledger.at += 1;
    let code = ledger.refused(NAME, target(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::AdminExpired);
}

#[test]
fn a_dismissed_administrator_has_no_say() {
    let mut ledger = Ledger::with_name();
    let appoint = || admin(2, &[Permission::Target]);
    let first = ledger.ok(NAME, appoint(), &[&owner(1)]);
    let code = ledger.refused(NAME, dismiss(2, unknown()), &[&owner(1)]);
    assert_eq!(code, NamesCode::OpAhead);
    let dismissal = ledger.sign(NAME, dismiss(2, first), &[&owner(1)]);
    // The administrator changes the name before that counts, and gains nothing.
    ledger.ok(NAME, target(3), &[&owner(2)]);
    ledger.apply(&dismissal).expect("for this appointment");
    let code = ledger.refused(NAME, target(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    let code = ledger.apply(&dismissal).expect_err("again").code;
    assert_eq!(code, NamesCode::AdminUnknown);
    // A later appointment is another one.
    let second = ledger.ok(NAME, appoint(), &[&owner(1)]);
    assert_ne!(first, second);
    let code = ledger.apply(&dismissal).expect_err("an old one").code;
    assert_eq!(code, NamesCode::AdminUnknown);
    assert!(ledger.record(NAME).admin(&owner(2).key()).is_some());
    // A name that is offered does not keep its administrators.
    ledger.ok(NAME, offer_to(4), &[&owner(1)]);
    ledger.ok(NAME, dismiss(2, second), &[&owner(1)]);
    assert!(ledger.record(NAME).admins.is_empty());
}

#[test]
fn an_appointment_has_to_make_sense() {
    let mut ledger = Ledger::with_name();
    for permissions in [
        vec![],
        vec![Permission::Target, Permission::Target],
        vec![Permission::Subnames, Permission::Target],
    ] {
        let code = ledger.refused(NAME, admin(2, &permissions), &[&owner(1)]);
        assert_eq!(code, NamesCode::AdminInvalid);
    }
    let past = Action::SetAdmin {
        key: owner(2).key(),
        permissions: vec![Permission::Target],
        until: 1000,
    };
    let code = ledger.refused(NAME, past, &[&owner(1)]);
    assert_eq!(code, NamesCode::AdminInvalid);

    for number in 10..26 {
        ledger.ok(NAME, admin(number, &[Permission::Target]), &[&owner(1)]);
    }
    let code = ledger.refused(NAME, admin(26, &[Permission::Target]), &[&owner(1)]);
    assert_eq!(code, NamesCode::AdminInvalid);
    // A new appointment of the same key takes the place of the old one.
    let both = [Permission::Target, Permission::Subnames];
    ledger.ok(NAME, admin(10, &both), &[&owner(1)]);
    assert_eq!(ledger.record(NAME).admins.len(), MAX_ADMINS);
    let keys: Vec<OwnerKey> = ledger
        .record(NAME)
        .admins
        .iter()
        .map(|one| one.key)
        .collect();
    assert!(keys.is_sorted());
}

#[test]
fn a_transfer_needs_both_sides() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, admin(5, &[Permission::Target]), &[&owner(1)]);
    ledger.ok(NAME, recovery(6), &[&owner(1)]);
    let id = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    assert_eq!(ledger.record(NAME).owner, single(1));
    for wrong in [1, 3, 5, 6] {
        let code = ledger.refused(NAME, accept(id), &[&owner(wrong)]);
        assert_eq!(code, NamesCode::NotAuthorised, "{wrong}");
    }
    ledger.ok(NAME, accept(id), &[&owner(2)]);

    let record = ledger.record(NAME);
    assert_eq!(record.owner, single(2));
    assert_eq!((record.epoch, record.version), (2, 5));
    assert_eq!(record.target, Some(shows(1)));
    assert!(record.admins.is_empty());
    assert_eq!(record.recovery, None);
    assert_eq!(record.pending_transfer, None);
    let last = record.history.last().expect("an entry");
    let Change::Transferred {
        transfer,
        previous,
        admins_removed,
        recovery_removed,
        ..
    } = &last.change
    else {
        panic!("{:?}", last.change);
    };
    assert_eq!(transfer.id, id);
    assert_eq!(*previous, single(1));
    assert_eq!(admins_removed.len(), 1);
    assert!(recovery_removed.is_some());
}

#[test]
fn the_recipient_decides_about_the_target() {
    for (choice, expected) in [
        (TargetChoice::Keep, Some(shows(1))),
        (TargetChoice::Clear, None),
        (TargetChoice::Set(shows(2)), Some(shows(2))),
    ] {
        let mut ledger = Ledger::with_name();
        let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
        let action = Action::TransferAccept {
            transfer,
            target: choice,
        };
        ledger.ok(NAME, action, &[&owner(2)]);
        assert_eq!(ledger.record(NAME).target, expected);
    }
}

#[test]
fn an_excluded_target_is_not_kept() {
    let mut ledger = Ledger::with_name();
    let offer = Action::TransferStart {
        to: single(2),
        keep_target: false,
        expires_at: DAY,
        note_hash: None,
    };
    let transfer = ledger.ok(NAME, offer, &[&owner(1)]);
    let code = ledger.refused(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(code, NamesCode::TransferTargetExcluded);
    let action = Action::TransferAccept {
        transfer,
        target: TargetChoice::Clear,
    };
    ledger.ok(NAME, action, &[&owner(2)]);
    assert_eq!(ledger.record(NAME).target, None);
}

#[test]
fn an_offered_name_does_not_change() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    let both = [Permission::Target, Permission::Subnames];
    ledger.ok(NAME, admin(3, &both), &[&owner(1)]);
    ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let child = name(CHILD);
    for (action, signer) in [
        (target(2), 1),
        (target(2), 3),
        (admin(3, &[Permission::Target]), 1),
        (recovery(4), 1),
        (offer_to(3), 1),
        (delegate(None), 1),
        (delegate(None), 3),
        (give_child_to(3), 1),
        (
            Action::RotateOwner {
                new_owner: single(3),
            },
            1,
        ),
        (
            Action::SubnameRemove {
                child: child.clone(),
            },
            1,
        ),
        (Action::SubnameRelease { child }, 1),
    ] {
        let code = ledger.refused(NAME, action, &[&owner(signer)]);
        assert_eq!(code, NamesCode::TransferPending);
    }
    // The name below is part of what is offered.
    for signer in [1, 4] {
        let code = ledger.refused(CHILD, target(2), &[&owner(signer)]);
        assert_eq!(code, NamesCode::TransferPending);
    }
}

#[test]
fn an_offer_is_cancelled_by_one_side_and_declined_by_the_other() {
    let mut ledger = Ledger::with_name();
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let code = ledger.refused(NAME, Action::TransferCancel { transfer }, &[&owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, Action::TransferCancel { transfer }, &[&owner(1)]);
    let code = ledger.refused(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(code, NamesCode::TransferNone);

    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let code = ledger.refused(NAME, Action::TransferDecline { transfer }, &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, Action::TransferDecline { transfer }, &[&owner(2)]);
    ledger.ok(NAME, target(2), &[&owner(1)]);
    assert_eq!(ledger.record(NAME).owner, single(1));
}

#[test]
fn an_offer_runs_out_of_time() {
    let mut ledger = Ledger::with_name();
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    ledger.at = 5 * DAY;
    let accepted = signed(&ledger.state, NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(ledger.state.judge(&accepted, ledger.at), Verdict::Valid);
    assert!(ledger.record(NAME).open_transfer(ledger.at).is_some());

    ledger.at += 1;
    assert!(ledger.record(NAME).open_transfer(ledger.at).is_none());
    let error = ledger.apply(&accepted).expect_err("too late");
    assert_eq!(error.code, NamesCode::TransferExpired);
    let code = ledger.refused(NAME, Action::TransferCancel { transfer }, &[&owner(1)]);
    assert_eq!(code, NamesCode::TransferExpired);
    // The next operation removes it and says so. That is a change of its own.
    ledger.ok(NAME, target(2), &[&owner(1)]);
    let record = ledger.record(NAME);
    assert_eq!(record.pending_transfer, None);
    assert_eq!(record.version, 4);
    let expired = Change::TransferExpired { transfer };
    assert_eq!(record.history[2].change, expired);
    assert_eq!(record.history.len(), 4);
}

#[test]
fn an_offer_has_to_make_sense() {
    let mut ledger = Ledger::with_name();
    let code = ledger.refused(NAME, offer_to(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::TransferInvalid);
    ledger.at = 5 * DAY;
    let code = ledger.refused(NAME, offer_to(2), &[&owner(1)]);
    assert_eq!(code, NamesCode::TransferInvalid);
    // The offer may be on its way.
    let code = ledger.refused(NAME, accept(OpId::from_bytes([1; 32])), &[&owner(2)]);
    assert_eq!(code, NamesCode::OpAhead);
}

#[test]
fn what_was_signed_before_a_transfer_is_void() {
    let mut ledger = Ledger::with_name();
    let kept = signed(&ledger.state, NAME, target(3), &[&owner(1)]);
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    ledger.ok(NAME, accept(transfer), &[&owner(2)]);
    let error = ledger.apply(&kept).expect_err("another epoch");
    assert_eq!(error.code, NamesCode::OpWrongEpoch);
    let code = ledger.refused(NAME, target(3), &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
}

#[test]
fn a_recovery_takes_its_time() {
    let mut ledger = Ledger::with_name();
    let code = ledger.refused(NAME, recover_for(4), &[&owner(3)]);
    assert_eq!(code, NamesCode::RecoveryNotConfigured);
    let short = Action::SetRecovery {
        recovery: Some(Recovery::new(single(3), DAY - 1)),
    };
    let code = ledger.refused(NAME, short, &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryDelayTooShort);

    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    let code = ledger.refused(NAME, recover_for(4), &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    let code = ledger.refused(NAME, finish_of(unknown()), &[&owner(3)]);
    assert_eq!(code, NamesCode::OpAhead);
    let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let code = ledger.refused(NAME, recover_for(5), &[&owner(3)]);
    assert_eq!(code, NamesCode::RecoveryPending);

    ledger.at = 1000 + DAY - 1;
    let code = ledger.refused(NAME, finish_of(started), &[&owner(3)]);
    assert_eq!(code, NamesCode::RecoveryTooEarly);
    assert!(code.may_pass());
    ledger.at += 1;
    let code = ledger.refused(NAME, finish_of(started), &[&owner(4)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, finish_of(started), &[&owner(3)]);
    let record = ledger.record(NAME);
    assert_eq!((record.owner.clone(), record.epoch), (single(4), 2));
    assert_eq!(record.recovery, None);
    assert_eq!(record.pending_recovery, None);
}

#[test]
fn the_owner_stops_a_recovery() {
    let mut ledger = Ledger::with_name();
    let code = ledger.refused(NAME, cancel_of(unknown()), &[&owner(1)]);
    assert_eq!(code, NamesCode::OpAhead);
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    // No offer while it is pending.
    let code = ledger.refused(NAME, offer_to(2), &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryPending);
    let code = ledger.refused(NAME, cancel_of(started), &[&owner(3)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, cancel_of(started), &[&owner(1)]);
    let code = ledger.refused(NAME, cancel_of(started), &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryNotPending);
    assert_eq!(ledger.record(NAME).owner, single(1));
}

#[test]
fn no_offer_is_accepted_during_a_recovery() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let code = ledger.refused(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(code, NamesCode::TransferDuringRecovery);
    ledger.at = 1000 + DAY;
    ledger.ok(NAME, finish_of(started), &[&owner(3)]);
    let record = ledger.record(NAME);
    assert_eq!(record.owner, single(4));
    assert_eq!(record.pending_transfer, None);
    let code = ledger.refused(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(code, NamesCode::TransferNone);
}

#[test]
fn a_delegated_name_belongs_to_the_one_above() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, delegate(Some(3)), &[&owner(1)]);
    let child = ledger.record(CHILD);
    assert_eq!(
        (child.mode, child.epoch, child.version),
        (Mode::Delegated, 1, 1)
    );
    assert_eq!(child.owner, single(1));
    assert_eq!(child.parent, Some(ledger.record(NAME).id));
    ledger.ok(CHILD, target(3), &[&owner(3)]);
    ledger.ok(CHILD, target(1), &[&owner(1)]);
    let code = ledger.refused(CHILD, target(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    // It has no owner of its own, and nothing is created below it.
    let below = Action::SubnameCreate {
        child: name("a.www.example.tur"),
        mode: SubnameMode::Delegated { manager: None },
    };
    for action in [
        offer_to(2),
        recovery(2),
        admin(2, &[Permission::Target]),
        below,
    ] {
        let code = ledger.refused(CHILD, action, &[&owner(1)]);
        assert_eq!(code, NamesCode::DelegatedOnly);
    }
    // The manager has no say in the name above.
    let code = ledger.refused(NAME, target(3), &[&owner(3)]);
    assert_eq!(code, NamesCode::NotAuthorised);
}

#[test]
fn the_owner_replaces_a_manager() {
    let mut ledger = Ledger::with_name();
    let both = [Permission::Target, Permission::Subnames];
    ledger.ok(NAME, admin(5, &both), &[&owner(1)]);
    ledger.ok(NAME, delegate(Some(3)), &[&owner(1)]);
    ledger.ok(CHILD, target(3), &[&owner(3)]);
    let old = signed(&ledger.state, CHILD, target(4), &[&owner(3)]);
    let code = ledger.refused(NAME, delegate(Some(5)), &[&owner(5)]);
    assert_eq!(code, NamesCode::ChildExists);
    ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    assert_eq!(ledger.record(CHILD).target, Some(shows(3)));
    let error = ledger.apply(&old).expect_err("signed before");
    assert_eq!(error.code, NamesCode::OpWrongVersion);
    let code = ledger.refused(CHILD, target(4), &[&owner(3)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(CHILD, target(4), &[&owner(4)]);
}

#[test]
fn a_name_below_is_one_label_below() {
    let mut ledger = Ledger::with_name();
    for wrong in ["a.b.example.tur", "a.other.tur", "example.tur", "other.tur"] {
        let child = name(wrong);
        for action in [
            Action::SubnameCreate {
                child: child.clone(),
                mode: SubnameMode::Delegated { manager: None },
            },
            Action::SubnameRemove {
                child: child.clone(),
            },
            Action::SubnameRelease { child },
        ] {
            let code = ledger.refused(NAME, action, &[&owner(1)]);
            assert_eq!(code, NamesCode::ChildInvalid, "{wrong}");
        }
    }
    let child = name(CHILD);
    let code = ledger.refused(NAME, Action::SubnameRemove { child }, &[&owner(1)]);
    assert_eq!(code, NamesCode::NameUnknown);
}

#[test]
fn an_independent_name_is_never_changed_from_above() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, give_child_to(2), &[&owner(1)]);
    let child = name(CHILD);
    let remove = Action::SubnameRemove {
        child: child.clone(),
    };
    for (action, expected) in [
        (remove, NamesCode::ChildIndependent),
        (
            Action::SubnameRelease { child },
            NamesCode::ChildIndependent,
        ),
        (delegate(None), NamesCode::ChildExists),
        (give_child_to(1), NamesCode::ChildExists),
    ] {
        assert_eq!(ledger.refused(NAME, action, &[&owner(1)]), expected);
    }
    let code = ledger.refused(CHILD, target(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(CHILD, target(2), &[&owner(2)]);
}

#[test]
fn a_released_name_stays_with_its_owner_when_the_one_above_goes() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, delegate(Some(3)), &[&owner(1)]);
    let child = name(CHILD);
    ledger.ok(NAME, Action::SubnameRelease { child }, &[&owner(1)]);
    let record = ledger.record(CHILD);
    assert_eq!((record.mode, record.epoch), (Mode::Independent, 2));
    assert_eq!(record.manager, None);
    let before = record.clone();
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    ledger.ok(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(*ledger.record(CHILD), before);
}

#[test]
fn a_name_that_is_created_again_goes_on_counting() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, delegate(Some(3)), &[&owner(1)]);
    let old = signed(&ledger.state, CHILD, target(3), &[&owner(3)]);
    let child = name(CHILD);
    ledger.ok(NAME, Action::SubnameRemove { child }, &[&owner(1)]);
    assert!(ledger.state.record(&name(CHILD)).is_none());
    assert_eq!(ledger.state.removed().count(), 1);
    let error = ledger.apply(&old).expect_err("removed");
    assert_eq!(error.code, NamesCode::OpWrongEpoch);

    // The same manager again: what it signed for the old name stays void.
    ledger.ok(NAME, delegate(Some(3)), &[&owner(1)]);
    assert_eq!(ledger.state.removed().count(), 0);
    let error = ledger.apply(&old).expect_err("for the old one");
    assert_eq!(error.code, NamesCode::OpWrongEpoch);
    let record = ledger.record(CHILD);
    assert_eq!((record.epoch, record.version), (2, 3));
    assert_eq!(record.history.len(), 3);
}

#[test]
fn a_name_that_comes_back_does_not_revive_old_signatures() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, delegate(None), &[&owner(1)]);
    let old = signed(&ledger.state, CHILD, target(3), &[&owner(1)]);
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    ledger.ok(NAME, accept(transfer), &[&owner(2)]);
    let transfer = ledger.ok(NAME, offer_to(1), &[&owner(2)]);
    ledger.ok(NAME, accept(transfer), &[&owner(1)]);
    assert_eq!(ledger.record(CHILD).owner, single(1));
    let error = ledger.apply(&old).expect_err("three owners ago");
    assert_eq!(error.code, NamesCode::OpWrongEpoch);
}

#[test]
fn the_hash_depends_on_the_content_and_on_nothing_else() {
    let build = |order: [u8; 3]| {
        let mut ledger = Ledger::new();
        for number in order {
            // The same height for the same name, whatever the order.
            ledger.height = u64::from(number);
            let subject = format!("name{number}.tur");
            ledger.announced(&subject, number);
        }
        for number in order {
            ledger.height = u64::from(number) + 10;
            let subject = format!("name{number}.tur");
            if number < 3 {
                ledger.ok(&subject, register(number), &[&owner(number)]);
            }
        }
        ledger.state
    };
    let state = build([1, 2, 3]);
    assert_eq!(state.hash(), build([3, 1, 2]).hash());
    assert_eq!(state.hash(), state.clone().hash());

    let records: Vec<NameRecord> = state.records().cloned().collect();
    let counts: Vec<Registrations> = state.registrations().copied().collect();
    let committed: Vec<Committed> = state.committed().copied().collect();
    let spent: Vec<Spent> = state.spent().copied().collect();
    assert_eq!((committed.len(), spent.len()), (1, 3));
    let again = |records: Vec<NameRecord>, removed: Vec<NameRecord>| {
        State::restore(
            &genesis(4),
            records,
            removed,
            counts.clone(),
            committed.clone(),
            spent.clone(),
        )
        .expect("restored")
    };
    let restored = again(records.clone(), Vec::new());
    assert_eq!(restored, state);
    assert_eq!(restored.hash(), state.hash());

    // Every part of a record counts.
    let changes: [fn(&mut NameRecord); 6] = [
        |record| record.epoch += 1,
        |record| record.version += 1,
        |record| record.target = None,
        |record| record.created_at += 1,
        |record| record.mode = Mode::Independent,
        |record| record.manager = Some(record.owner.keys()[0]),
    ];
    for (number, change) in changes.iter().enumerate() {
        let mut changed = records.clone();
        change(&mut changed[0]);
        let other = again(changed, Vec::new());
        assert_ne!(other.hash(), state.hash(), "{number}");
    }
    // A removed name is not the same as one that exists.
    let other = again(Vec::new(), records.clone());
    assert_ne!(other.hash(), state.hash());
    // Neither the counts nor the commitments nor their operations can be left
    // out.
    for missing in 0..3 {
        let mut counts = counts.clone();
        let mut committed = committed.clone();
        let mut spent = spent.clone();
        match missing {
            0 => counts.clear(),
            1 => committed.clear(),
            _ => spent.clear(),
        }
        let removed = Vec::new();
        let other = State::restore(
            &genesis(4),
            records.clone(),
            removed,
            counts,
            committed,
            spent,
        )
        .expect("restored");
        assert_ne!(other.hash(), state.hash(), "{missing}");
    }
}

#[test]
fn a_damaged_state_is_not_restored() {
    let ledger = Ledger::with_name();
    let record = ledger.record(NAME).clone();
    let twice = vec![record.clone(), record.clone()];
    let error = restore(twice).expect_err("twice");
    assert_eq!(error.code, NamesCode::StateInvalid);
    // A history that lacks something does not go with its hash.
    let mut cut = record.clone();
    cut.history.clear();
    let error = restore(vec![cut]).expect_err("cut");
    assert_eq!(error.code, NamesCode::StateInvalid);
    let mut changed = record.clone();
    changed.history[0].at += 1;
    let error = restore(vec![changed]).expect_err("changed");
    assert_eq!(error.code, NamesCode::StateInvalid);
    let mut renamed = record;
    renamed.name = name("other.tur");
    let error = restore(vec![renamed]).expect_err("renamed");
    assert_eq!(error.code, NamesCode::StateInvalid);
}

#[test]
fn a_counter_at_its_end_is_an_error_and_no_panic() {
    let ledger = Ledger::with_name();
    let mut record = ledger.record(NAME).clone();
    record.version = u64::MAX;
    let state = restore(vec![record]).expect("restored");
    let operation = signed(&state, NAME, target(2), &[&owner(1)]);
    let error = state.check(&operation, 1000).expect_err("the last version");
    assert_eq!(error.code, NamesCode::CounterExhausted);
}

#[test]
fn a_name_is_announced_long_enough_before() {
    let mut ledger = Ledger::new();
    ledger.at = 5000;
    let code = ledger.refused(NAME, register(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::CommitmentMissing);
    assert!(code.may_pass(), "the announcement may be on its way");
    let action = announce(&ledger.state, NAME, 1);
    ledger.ok("", action.clone(), &[&owner(1)]);
    ledger.at = 5999;
    let code = ledger.refused(NAME, register(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::CommitmentTooYoung);
    assert!(code.may_pass());
    // The same announcement again is the same operation, whoever signs it.
    let code = ledger.refused("", action.clone(), &[&owner(2)]);
    assert_eq!(code, NamesCode::CommitmentUsed);
    // Another announcement of the same thing does not make it younger.
    let again = sign_at(&ledger.state, ledger.at, "", action, DAY, &[&owner(2)])
        .verify()
        .expect("good signatures");
    let error = ledger.apply(&again).expect_err("it is announced already");
    assert_eq!(error.code, NamesCode::CommitmentExists);
    ledger.at = 6000;
    ledger.ok(NAME, register(1), &[&owner(1)]);
    // It is used up.
    assert_eq!(ledger.state.committed().count(), 0);
}

#[test]
fn an_announcement_gets_too_old() {
    let mut ledger = Ledger::new();
    ledger.at = 5000;
    let action = announce(&ledger.state, NAME, 1);
    ledger.ok("", action.clone(), &[&owner(1)]);
    ledger.at = 5000 + DAY;
    let registration = signed(&ledger.state, NAME, register(1), &[&owner(1)]);
    assert_eq!(ledger.state.judge(&registration, ledger.at), Verdict::Valid);
    ledger.at += 1;
    let error = ledger.apply(&registration).expect_err("a day and more");
    assert_eq!(error.code, NamesCode::CommitmentMissing);
    // It can be made again, and the old one is gone.
    let again = sign_at(&ledger.state, ledger.at, "", action, 2 * DAY, &[&owner(1)]);
    let again = again.verify().expect("good signatures");
    ledger.apply(&again).expect("a new announcement");
    assert_eq!(ledger.state.committed().count(), 1);
    ledger.at += 1000;
    ledger.apply(&registration).expect("announced again");
}

#[test]
fn whoever_sees_a_registration_cannot_take_the_name() {
    let mut ledger = Ledger::new();
    ledger.at = 5000;
    let action = announce(&ledger.state, NAME, 1);
    // Mallory (2) copies the announcement without knowing what it hides, and
    // is even first. It still counts for owner 1 only.
    ledger.ok("", action, &[&owner(2)]);
    ledger.at = 6000;
    let alice = signed(&ledger.state, NAME, register(1), &[&owner(1)]);
    // Now everybody can read the name and the salt in it.
    let code = ledger.refused(NAME, register(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::CommitmentMissing);
    let late = announce(&ledger.state, NAME, 2);
    ledger.ok("", late, &[&owner(2)]);
    let code = ledger.refused(NAME, register(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::CommitmentTooYoung);
    ledger.apply(&alice).expect("the one who announced it");
    ledger.at = 7000;
    let code = ledger.refused(NAME, register(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::NameTaken);
    assert_eq!(ledger.record(NAME).owner, single(1));
}

#[test]
fn an_announcement_does_not_say_its_name() {
    let mut ledger = Ledger::new();
    let action = announce(&ledger.state, NAME, 1);
    let make = |name: Option<Name>, version: u64, action: Action| {
        let operation = Operation {
            ledger: ledger.state.ledger(),
            name,
            epoch: 0,
            version,
            valid_until: DAY,
            action,
        };
        SignedOperation::sign(&operation, &[&owner(1)])
            .and_then(|signed| signed.verify())
            .expect("signed")
    };
    let wrong = [
        make(Some(name(NAME)), 0, action.clone()),
        make(None, 1, action.clone()),
        make(None, 0, register(1)),
        make(None, 0, target(1)),
    ];
    let right = make(None, 0, action);
    for operation in &wrong {
        let error = ledger.apply(operation).expect_err("malformed");
        assert_eq!(error.code, NamesCode::OpMalformed);
    }
    ledger.apply(&right).expect("an announcement");
}

#[test]
fn an_owner_takes_other_keys_and_keeps_everything() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, admin(5, &[Permission::Target]), &[&owner(1)]);
    ledger.ok(NAME, recovery(6), &[&owner(1)]);
    ledger.ok(NAME, delegate(Some(3)), &[&owner(1)]);
    let old = signed(&ledger.state, NAME, target(3), &[&owner(1)]);
    let rotate = |number: u8| Action::RotateOwner {
        new_owner: single(number),
    };
    for (wrong, expected) in [
        (2, NamesCode::NotAuthorised),
        (5, NamesCode::PermissionMissing),
        (6, NamesCode::NotAuthorised),
    ] {
        assert_eq!(ledger.refused(NAME, rotate(2), &[&owner(wrong)]), expected);
    }
    let code = ledger.refused(NAME, rotate(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::OwnerSpecInvalid);
    ledger.ok(NAME, rotate(2), &[&owner(1), &owner(2)]);

    let record = ledger.record(NAME);
    assert_eq!((record.owner.clone(), record.epoch), (single(2), 2));
    assert_eq!(record.admins.len(), 1);
    assert!(record.recovery.is_some());
    let expected = Change::Rotated {
        previous: single(1),
        owner: single(2),
    };
    assert_eq!(
        record.history.last().map(|last| &last.change),
        Some(&expected)
    );
    let child = ledger.record(CHILD);
    assert_eq!((child.owner.clone(), child.epoch), (single(2), 2));
    assert_eq!(child.manager, Some(owner(3).key()));
    let error = ledger.apply(&old).expect_err("with the old key");
    assert_eq!(error.code, NamesCode::OpWrongEpoch);
    ledger.ok(NAME, target(5), &[&owner(5)]);
    ledger.ok(CHILD, target(3), &[&owner(3)]);

    // Not while somebody else may be about to get the name.
    ledger.ok(NAME, recover_for(7), &[&owner(6), &owner(7)]);
    let code = ledger.refused(NAME, rotate(1), &[&owner(2)]);
    assert_eq!(code, NamesCode::RecoveryPending);
}

#[test]
fn a_signed_acceptance_survives_other_changes_of_the_version() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let accepted = signed(&ledger.state, NAME, accept(transfer), &[&owner(2)]);
    let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    assert!(matches!(
        ledger.state.judge(&accepted, ledger.at),
        Verdict::NotYet(_)
    ));
    ledger.ok(NAME, cancel_of(started), &[&owner(1)]);
    ledger.apply(&accepted).expect("the offer is the same");
    assert_eq!(ledger.record(NAME).owner, single(2));
}

#[test]
fn an_answer_is_for_one_offer_and_states_no_version() {
    let mut ledger = Ledger::with_name();
    let first = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let accepted = signed(&ledger.state, NAME, accept(first), &[&owner(2)]);
    ledger.ok(
        NAME,
        Action::TransferCancel { transfer: first },
        &[&owner(1)],
    );
    // The same offer once more is another offer.
    ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let error = ledger.apply(&accepted).expect_err("for the first offer");
    assert_eq!(error.code, NamesCode::TransferNone);

    let operation = Operation {
        version: 4,
        ..accepted.operation().clone()
    };
    let numbered = SignedOperation::sign(&operation, &[&owner(2)])
        .and_then(|signed| signed.verify())
        .expect("signed");
    let error = ledger.apply(&numbered).expect_err("with a version");
    assert_eq!(error.code, NamesCode::OpMalformed);
}

#[test]
fn a_kept_target_can_be_pinned() {
    let pin = Pin {
        seq: 7,
        record_id: ContentId::of(b"record 7"),
    };
    let mut ledger = Ledger::with_name();
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let pinned = Action::TransferAccept {
        transfer,
        target: TargetChoice::KeepPinned(pin),
    };
    ledger.ok(NAME, pinned, &[&owner(2)]);
    let expected = Target {
        site: site(1),
        pin: Some(pin),
    };
    assert_eq!(ledger.record(NAME).target, Some(expected));

    // Where nothing is shown, nothing is pinned.
    ledger.ok(NAME, Action::SetTarget { target: None }, &[&owner(2)]);
    let transfer = ledger.ok(NAME, offer_to(1), &[&owner(2)]);
    let pinned = Action::TransferAccept {
        transfer,
        target: TargetChoice::KeepPinned(pin),
    };
    let code = ledger.refused(NAME, pinned, &[&owner(1)]);
    assert_eq!(code, NamesCode::TransferInvalid);
}

#[test]
fn the_hash_of_a_history_follows_from_its_entries() {
    let mut ledger = Ledger::with_name();
    let first = ledger.record(NAME).history_hash;
    ledger.ok(NAME, target(2), &[&owner(1)]);
    let record = ledger.record(NAME);
    assert!(record.history_is_whole());
    assert_eq!(record.history[1].after(&first), record.history_hash);
    assert_ne!(first, record.history_hash);
    // The digest needs the hash and not the list.
    let mut light = record.clone();
    light.history.clear();
    assert_eq!(light.digest(), record.digest());
}

#[test]
fn a_well_formed_registration_of_a_taken_name_is_told_so() {
    let mut ledger = Ledger::with_name();
    // Everything is right about it, and its announcement is old enough.
    ledger.announced(NAME, 2);
    let second = signed(&ledger.state, NAME, register(2), &[&owner(2)]);
    let stated = (second.operation().epoch, second.operation().version);
    assert_eq!(stated, (0, 0));
    let error = ledger.apply(&second).expect_err("taken");
    assert_eq!(error.code, NamesCode::NameTaken);
    assert!(!error.code.may_pass());
    // One that claims to be for the record that is there is no registration.
    let operation = Operation {
        epoch: 1,
        version: 1,
        ..second.operation().clone()
    };
    let second = SignedOperation::sign(&operation, &[&owner(2)])
        .and_then(|signed| signed.verify())
        .expect("signed");
    let error = ledger.apply(&second).expect_err("malformed");
    assert_eq!(error.code, NamesCode::OpMalformed);
}

#[test]
fn an_announcement_is_not_recorded_twice() {
    let mut ledger = Ledger::new();
    ledger.at = 5000;
    let action = announce(&ledger.state, NAME, 1);
    let first = signed(&ledger.state, "", action, &[&owner(1)]);
    let last = first.operation().valid_until;
    ledger.apply(&first).expect("announced");
    // Neither while it waits, nor after its use, nor when it is too old to
    // count: whoever sends it again does not use up the limit of its signer.
    let code = ledger.apply(&first).expect_err("it waits").code;
    assert_eq!(code, NamesCode::CommitmentUsed);
    assert!(!code.may_pass());
    ledger.at = 6000;
    ledger.ok(NAME, register(1), &[&owner(1)]);
    let code = ledger.apply(&first).expect_err("it is used").code;
    assert_eq!(code, NamesCode::CommitmentUsed);
    ledger.at = last;
    let code = ledger.apply(&first).expect_err("the last moment").code;
    assert_eq!(code, NamesCode::CommitmentUsed);
    ledger.at = last + 1;
    let code = ledger.apply(&first).expect_err("out of time").code;
    assert_eq!(code, NamesCode::OpExpired);
    // So it is forgotten with the next announcement.
    assert_eq!(ledger.state.spent().count(), 1);
    let other = announce(&ledger.state, "other.tur", 2);
    let other = sign_at(&ledger.state, ledger.at, "", other, 3 * DAY, &[&owner(2)]);
    let other = other.verify().expect("good signatures");
    // That is more than a day and an hour away.
    let code = ledger.apply(&other).expect_err("for too long").code;
    assert_eq!(code, NamesCode::CommitmentLasting);
    assert!(code.may_pass());
    ledger.at = 3 * DAY - DAY - COMMIT_MARGIN_MS;
    ledger.apply(&other).expect("near enough");
    let kept: Vec<OpId> = ledger.state.spent().map(|one| one.operation).collect();
    assert_eq!(kept, [other.id()]);
    assert_eq!(ledger.state.spent_at(&first.id()), None);
}

/// A name with a delegated one below it, both with a change that was refused
/// because of an offer. The offer is over.
fn after_a_refusal() -> (Ledger, OpId, [VerifiedOperation; 2]) {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let refused = [
        ledger.sign(NAME, target(7), &[&owner(1)]),
        ledger.sign(CHILD, target(7), &[&owner(4)]),
    ];
    for operation in &refused {
        let code = ledger.apply(operation).expect_err("offered").code;
        assert_eq!(code, NamesCode::TransferPending);
        assert!(!code.may_pass());
    }
    ledger.at = 5 * DAY + 1;
    (ledger, transfer, refused)
}

#[test]
fn what_an_offer_stopped_stays_stopped_if_it_comes_first_afterwards() {
    let (mut ledger, _, refused) = after_a_refusal();
    // Nothing has touched the name since the offer ended.
    for operation in &refused {
        let code = ledger.apply(operation).expect_err("signed before").code;
        assert_eq!(code, NamesCode::OpWrongVersion);
    }
    ledger.ok(NAME, target(2), &[&owner(1)]);
    assert_eq!(ledger.record(NAME).target, Some(shows(2)));
}

#[test]
fn what_an_offer_stopped_stays_stopped_if_something_else_comes_first() {
    for subject in [NAME, CHILD] {
        let (mut ledger, transfer, refused) = after_a_refusal();
        // An operation on either of the two ends the offer for both.
        ledger.ok(subject, target(2), &[&owner(1)]);
        assert_eq!(ledger.record(NAME).pending_transfer, None);
        let expired = Change::TransferExpired { transfer };
        let ended = Change::OfferEnded { transfer };
        for (name, change) in [(NAME, expired), (CHILD, ended)] {
            let history = &ledger.record(name).history;
            assert!(history.iter().any(|entry| entry.change == change), "{name}");
        }
        for operation in &refused {
            let code = ledger.apply(operation).expect_err("signed before").code;
            assert_eq!(code, NamesCode::OpWrongVersion);
        }
        ledger.ok(NAME, target(3), &[&owner(1)]);
        ledger.ok(CHILD, target(3), &[&owner(4)]);
    }
}

#[test]
fn the_end_of_an_offer_ends_what_was_signed_for_names_below() {
    for (cancelled, signer) in [(true, 1), (false, 2)] {
        let mut ledger = Ledger::with_name();
        ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
        let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
        let below = ledger.sign(CHILD, target(7), &[&owner(4)]);
        let code = ledger.apply(&below).expect_err("offered").code;
        assert_eq!(code, NamesCode::TransferPending);
        let action = if cancelled {
            Action::TransferCancel { transfer }
        } else {
            Action::TransferDecline { transfer }
        };
        ledger.ok(NAME, action, &[&owner(signer)]);
        let code = ledger.apply(&below).expect_err("signed before").code;
        assert_eq!(code, NamesCode::OpWrongVersion);
        ledger.ok(CHILD, target(7), &[&owner(4)]);
    }
}

#[test]
fn nobody_gets_a_name_by_new_keys_that_nobody_has() {
    let mut ledger = Ledger::with_name();
    let two = OwnerSpec::new(vec![owner(4).key(), owner(5).key()], 2).expect("2 of 2");
    let rotate = Action::RotateOwner {
        new_owner: two.clone(),
    };
    for (signers, expected) in [
        (vec![1], NamesCode::NewOwnerUnproven),
        (vec![1, 4], NamesCode::NewOwnerUnproven),
        // The new keys alone have no say.
        (vec![4, 5], NamesCode::NotAuthorised),
        // Nor can a stranger help.
        (vec![1, 4, 5, 6], NamesCode::NotAuthorised),
    ] {
        let secrets: Vec<OwnerSecret> = signers.into_iter().map(owner).collect();
        let secrets: Vec<&OwnerSecret> = secrets.iter().collect();
        assert_eq!(ledger.refused(NAME, rotate.clone(), &secrets), expected);
    }
    ledger.ok(NAME, rotate, &[&owner(1), &owner(4), &owner(5)]);
    assert_eq!(ledger.record(NAME).owner, two);

    // A key that is an old and a new one signs once for both.
    let grown = OwnerSpec::new(vec![owner(4).key(), owner(6).key()], 1).expect("1 of 2");
    let rotate = Action::RotateOwner { new_owner: grown };
    ledger.ok(NAME, rotate, &[&owner(4), &owner(5)]);
}

#[test]
fn a_recovery_is_signed_by_the_new_owner_as_well() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    let code = ledger.refused(NAME, recover_for(4), &[&owner(3)]);
    assert_eq!(code, NamesCode::NewOwnerUnproven);
    let code = ledger.refused(NAME, recover_for(4), &[&owner(4)]);
    assert_eq!(code, NamesCode::ThresholdNotMet);
    let code = ledger.refused(NAME, recover_for(4), &[&owner(3), &owner(5)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    // The recovery keys can be the new owner.
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    ledger.ok(NAME, recover_for(3), &[&owner(3)]);
}

#[test]
fn a_name_is_listed_with_what_a_transfer_includes_and_what_not() {
    let mut ledger = Ledger::with_name();
    ledger.registered("other.tur", 2);
    ledger.registered("notexample.tur", 2);
    ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    let independent = |child: &str, number: u8| Action::SubnameCreate {
        child: name(child),
        mode: SubnameMode::Independent {
            owner: single(number),
        },
    };
    ledger.ok(NAME, independent("shop.example.tur", 5), &[&owner(1)]);
    ledger.ok(NAME, independent("mail.example.tur", 6), &[&owner(1)]);
    // What is part of an independent name is not part of the name above that.
    let deeper = Action::SubnameCreate {
        child: name("eu.shop.example.tur"),
        mode: SubnameMode::Delegated { manager: None },
    };
    ledger.ok("shop.example.tur", deeper, &[&owner(5)]);
    let names = |records: &[&NameRecord]| -> Vec<String> {
        records.iter().map(|one| one.name.to_string()).collect()
    };
    let below = ledger.state.below(&name(NAME));
    assert_eq!(names(&below.included), [CHILD]);
    let others = [
        "eu.shop.example.tur",
        "mail.example.tur",
        "shop.example.tur",
    ];
    assert_eq!(names(&below.not_included), others);
    let below = ledger.state.below(&name("shop.example.tur"));
    assert_eq!(names(&below.included), ["eu.shop.example.tur"]);
    assert_eq!(ledger.state.below(&name("other.tur")), Below::default());

    // That is what a transfer does.
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    ledger.ok(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(ledger.record(CHILD).owner, single(2));
    assert_eq!(ledger.record("shop.example.tur").owner, single(5));
}

/// The first moment at which `example.tur` of [`Ledger::with_name`] has
/// expired, and the first at which anybody can have it.
const OVER: u64 = 1000 + 30 * DAY + 1;
const FREE: u64 = OVER + 6 * DAY;

fn life(ledger: &Ledger, subject: &str) -> Life {
    let life = ledger.state.life(&name(subject), ledger.at);
    life.expect("it exists")
}

fn give(child: &str, number: u8) -> Action {
    Action::SubnameCreate {
        child: name(child),
        mode: SubnameMode::Independent {
            owner: single(number),
        },
    }
}

#[test]
fn the_owner_renews_a_name_for_one_lifetime_more() {
    let mut ledger = Ledger::with_name();
    assert_eq!(ledger.record(NAME).expires_at, Some(1000 + 30 * DAY));
    ledger.ok(NAME, admin(5, &[Permission::Target]), &[&owner(1)]);
    ledger.at = 1000 + 20 * DAY - 1;
    let code = ledger.refused(NAME, Action::Renew, &[&owner(1)]);
    assert_eq!(code, NamesCode::RenewalTooEarly);
    assert!(code.may_pass());
    ledger.at += 1;
    let code = ledger.refused(NAME, Action::Renew, &[&owner(5)]);
    assert_eq!(code, NamesCode::PermissionMissing);
    ledger.ok(NAME, Action::Renew, &[&owner(1)]);
    // Counted from the old end and not from now, and once.
    assert_eq!(ledger.record(NAME).expires_at, Some(1000 + 60 * DAY));
    let code = ledger.refused(NAME, Action::Renew, &[&owner(1)]);
    assert_eq!(code, NamesCode::RenewalTooEarly);
}

#[test]
fn an_expired_name_shows_nothing_and_only_its_owner_can_renew_it() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    ledger.ok(CHILD, target(4), &[&owner(4)]);
    ledger.at = OVER - 1;
    let shown = |ledger: &Ledger, subject: &str| ledger.state.resolve(&name(subject), ledger.at);
    assert_eq!(life(&ledger, NAME), Life::Active);
    assert_eq!(shown(&ledger, NAME), Some(shows(1)));
    assert_eq!(shown(&ledger, CHILD), Some(shows(4)));

    ledger.at = OVER;
    for subject in [NAME, CHILD] {
        assert_eq!(life(&ledger, subject), Life::Grace);
        assert_eq!(shown(&ledger, subject), None);
    }
    for (subject, action, signer) in [
        (NAME, target(2), 1),
        (CHILD, target(2), 4),
        (NAME, delegate(None), 1),
        (NAME, admin(5, &[Permission::Target]), 1),
        (NAME, recovery(6), 1),
    ] {
        let code = ledger.refused(subject, action, &[&owner(signer)]);
        assert_eq!(code, NamesCode::NameExpired, "{subject}");
    }
    let code = ledger.refused(NAME, Action::Renew, &[&owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    // Nobody else can have it yet, prepared or not.
    ledger.at = FREE - 1;
    ledger.announced(NAME, 2);
    let code = ledger.refused(NAME, register(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::NameTaken);

    ledger.ok(NAME, Action::Renew, &[&owner(1)]);
    assert_eq!(ledger.record(NAME).expires_at, Some(1000 + 60 * DAY));
    assert_eq!(shown(&ledger, NAME), Some(shows(1)));
    assert_eq!(shown(&ledger, CHILD), Some(shows(4)));
}

#[test]
fn after_the_grace_period_a_name_begins_anew_and_old_signatures_are_dead() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, admin(5, &[Permission::Target]), &[&owner(1)]);
    ledger.ok(NAME, recovery(6), &[&owner(1)]);
    ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    let old = [
        ledger.sign(NAME, target(7), &[&owner(1)]),
        ledger.sign(NAME, target(7), &[&owner(5)]),
        ledger.sign(NAME, Action::Renew, &[&owner(1)]),
    ];
    let below = ledger.sign(CHILD, target(7), &[&owner(4)]);
    let before = ledger.record(NAME).clone();

    ledger.at = FREE;
    assert_eq!(life(&ledger, NAME), Life::Free);
    let code = ledger.refused(NAME, Action::Renew, &[&owner(1)]);
    assert_eq!(code, NamesCode::NameExpired);
    // It is announced like any other name.
    let code = ledger.refused(NAME, register(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::CommitmentMissing);
    ledger.registered(NAME, 2);

    let record = ledger.record(NAME);
    assert_eq!((record.id, &record.owner), (before.id, &single(2)));
    assert_eq!(record.epoch, before.epoch + 1);
    assert_eq!(record.version, before.version + 1);
    assert_eq!(record.expires_at, Some(FREE + 30 * DAY));
    assert!(record.admins.is_empty());
    assert_eq!(record.recovery, None);
    // The history goes on.
    assert_eq!(record.history.len(), before.history.len() + 1);
    assert_eq!(record.history[..before.history.len()], before.history[..]);
    assert!(record.history_is_whole());
    for operation in &old {
        let code = ledger.apply(operation).expect_err("signed before").code;
        assert_eq!(code, NamesCode::OpWrongEpoch);
    }
    for signer in [1, 5] {
        let code = ledger.refused(NAME, target(7), &[&owner(signer)]);
        assert_eq!(code, NamesCode::NotAuthorised);
    }
    // The delegated name was part of the old one. Created again, it goes on
    // with its counters.
    assert_eq!(ledger.state.record(&name(CHILD)), None);
    assert!(ledger.apply(&below).is_err());
    ledger.ok(NAME, delegate(Some(4)), &[&owner(2)]);
    let code = ledger.apply(&below).expect_err("signed before").code;
    assert_eq!(code, NamesCode::OpWrongEpoch);
}

#[test]
fn an_independent_name_outlives_the_name_above() {
    let mut ledger = Ledger::with_name();
    ledger.at = 20 * DAY;
    ledger.ok(NAME, give("shop.example.tur", 5), &[&owner(1)]);
    ledger.ok(NAME, delegate(None), &[&owner(1)]);
    let release = Action::SubnameRelease { child: name(CHILD) };
    ledger.ok(NAME, release, &[&owner(1)]);
    ledger.at = FREE;
    ledger.registered(NAME, 2);
    for (subject, number) in [("shop.example.tur", 5), (CHILD, 1)] {
        assert_eq!(life(&ledger, subject), Life::Active);
        assert_eq!(ledger.record(subject).owner, single(number));
        assert_eq!(ledger.record(subject).expires_at, Some(50 * DAY));
        ledger.ok(subject, target(number), &[&owner(number)]);
    }
    // The new owner above cannot take it before its own time is over.
    ledger.at = 56 * DAY;
    let again = ledger.sign(NAME, give("shop.example.tur", 2), &[&owner(2)]);
    let code = ledger.apply(&again).expect_err("in grace").code;
    assert_eq!(code, NamesCode::ChildExists);
    let judged = ledger.state.judge(&again, ledger.at);
    assert!(matches!(judged, Verdict::NotYet(_)));
    ledger.at += 1;
    let epoch = ledger.record("shop.example.tur").epoch;
    ledger.apply(&again).expect("it is free");
    let record = ledger.record("shop.example.tur");
    assert_eq!((&record.owner, record.epoch), (&single(2), epoch + 1));
}

#[test]
fn a_name_whose_key_is_lost_is_recovered_in_the_grace_period() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    ledger.at = OVER;
    let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    ledger.at += DAY;
    ledger.ok(NAME, finish_of(started), &[&owner(3)]);
    assert_eq!(life(&ledger, NAME), Life::Grace);
    ledger.ok(NAME, Action::Renew, &[&owner(4)]);
    assert_eq!(life(&ledger, NAME), Life::Active);
}

#[test]
fn a_registration_waits_for_a_name_that_is_nearly_free() {
    let ledger = Ledger::with_name();
    for (last, waits) in [(FREE - 1, false), (FREE, true)] {
        let signers = [&owner(2)];
        let operation = sign_at(&ledger.state, 0, NAME, register(2), last, &signers);
        let operation = operation.verify().expect("good signatures");
        // By the time of the last block, long before.
        let judged = ledger.state.judge(&operation, 1000);
        assert_eq!(matches!(judged, Verdict::NotYet(_)), waits);
        assert_eq!(matches!(judged, Verdict::Never(_)), !waits);
    }
}

/// Recovery by owner 3 after a day, with a guard of two days or none.
fn guarded(owner_can_cancel: bool, guard_ms: u64) -> Action {
    let recovery = Some(Recovery {
        owner_can_cancel,
        guard_ms,
        ..Recovery::new(single(3), DAY)
    });
    Action::SetRecovery { recovery }
}

/// `example.tur` of owner 1 with these settings.
fn with_guard(owner_can_cancel: bool, guard_ms: u64) -> Ledger {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, guarded(owner_can_cancel, guard_ms), &[&owner(1)]);
    ledger
}

const NO_RECOVERY: Action = Action::SetRecovery { recovery: None };

#[test]
fn a_thief_with_the_key_of_the_owner_takes_a_name_without_a_guard() {
    // Without a guard this is so whatever the owner said about cancelling.
    for owner_can_cancel in [true, false] {
        let mut ledger = with_guard(owner_can_cancel, 0);
        ledger.ok(NAME, NO_RECOVERY, &[&owner(1)]);
        let transfer = ledger.ok(NAME, offer_to(9), &[&owner(1)]);
        ledger.ok(NAME, accept(transfer), &[&owner(9)]);
        assert_eq!(ledger.record(NAME).owner, single(9));
        let code = ledger.refused(NAME, recover_for(4), &[&owner(3), &owner(4)]);
        assert_eq!(code, NamesCode::RecoveryNotConfigured);
    }
}

#[test]
fn with_a_guard_the_recovery_keys_stop_a_thief_and_recover_the_name() {
    let mut ledger = with_guard(false, 2 * DAY);
    // The thief has the key of owner 1 and offers the name to 9.
    let offered = ledger.ok(NAME, offer_to(9), &[&owner(1)]);
    assert_eq!(ledger.record(NAME).pending_transfer, None);
    let code = ledger.refused(NAME, accept(offered), &[&owner(9)]);
    assert_eq!(code, NamesCode::OpAhead);
    let code = ledger.refused(NAME, NO_RECOVERY, &[&owner(1)]);
    assert_eq!(code, NamesCode::GuardPending);
    let veto = ledger.sign(NAME, Action::GuardVeto { change: offered }, &[&owner(3)]);
    // To change something else in every block does not help the thief.
    ledger.ok(NAME, target(9), &[&owner(1)]);
    ledger.apply(&veto).expect("the recovery keys object");
    let code = ledger.refused(NAME, guard_finish(offered), &[&owner(1)]);
    assert_eq!(code, NamesCode::GuardNotPending);
    let code = ledger.refused(NAME, accept(offered), &[&owner(9)]);
    assert_eq!(code, NamesCode::TransferNone);
    // Now to the keys: that waits as well, and a pending recovery holds it up.
    let rotate = Action::RotateOwner {
        new_owner: single(9),
    };
    let change = ledger.ok(NAME, rotate, &[&owner(1), &owner(9)]);
    assert_eq!(ledger.record(NAME).owner, single(1));
    let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let code = ledger.refused(NAME, cancel_of(started), &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryNotCancellable);
    ledger.at += 3 * DAY;
    let taken = ledger.sign(NAME, guard_finish(change), &[&owner(1)]);
    let code = ledger.apply(&taken).expect_err("not now").code;
    assert_eq!(code, NamesCode::RecoveryPending);
    let judged = ledger.state.judge(&taken, ledger.at);
    assert!(matches!(judged, Verdict::NotYet(_)));
    ledger.ok(NAME, finish_of(started), &[&owner(3)]);
    let record = ledger.record(NAME);
    assert_eq!(record.owner, single(4));
    assert_eq!(record.pending_guarded, None);
    let code = ledger.refused(NAME, target(9), &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
}

#[test]
fn if_the_owner_can_cancel_a_thief_and_the_recovery_keys_block_each_other() {
    let mut ledger = with_guard(true, 2 * DAY);
    for _ in 0..3 {
        let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
        ledger.ok(NAME, cancel_of(started), &[&owner(1)]);
        let change = ledger.ok(NAME, NO_RECOVERY, &[&owner(1)]);
        ledger.at += DAY;
        ledger.ok(NAME, Action::GuardVeto { change }, &[&owner(3)]);
    }
    let record = ledger.record(NAME);
    assert_eq!(record.owner, single(1));
    assert!(record.recovery.is_some());
    // Who does not watch loses: nobody vetoes this one.
    let change = ledger.ok(NAME, NO_RECOVERY, &[&owner(1)]);
    ledger.at += 2 * DAY;
    ledger.ok(NAME, guard_finish(change), &[&owner(1)]);
    assert_eq!(ledger.record(NAME).recovery, None);
}

#[test]
fn hostile_recovery_keys_win_only_if_the_owner_cannot_cancel() {
    for guard_ms in [0, 2 * DAY] {
        // An honest owner who watches stops them, as often as they try.
        let mut ledger = with_guard(true, guard_ms);
        let started = ledger.ok(NAME, recover_for(3), &[&owner(3)]);
        ledger.ok(NAME, cancel_of(started), &[&owner(1)]);
        let code = ledger.refused(NAME, finish_of(started), &[&owner(3)]);
        assert_eq!(code, NamesCode::RecoveryNotPending);
        assert_eq!(ledger.record(NAME).owner, single(1));

        // An owner who gave that right away can do nothing.
        let mut ledger = with_guard(false, guard_ms);
        let started = ledger.ok(NAME, recover_for(3), &[&owner(3)]);
        let code = ledger.refused(NAME, cancel_of(started), &[&owner(1)]);
        assert_eq!(code, NamesCode::RecoveryNotCancellable);
        for action in [NO_RECOVERY, offer_to(2)] {
            let code = ledger.refused(NAME, action, &[&owner(1)]);
            assert_eq!(code, NamesCode::RecoveryPending);
        }
        ledger.at += DAY;
        ledger.ok(NAME, finish_of(started), &[&owner(3)]);
        assert_eq!(ledger.record(NAME).owner, single(3));
    }
}

#[test]
fn owner_and_recovery_keys_together_cancel_a_recovery() {
    let mut ledger = with_guard(false, 0);
    let started = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let code = ledger.refused(NAME, cancel_of(started), &[&owner(3)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    let three = [&owner(1), &owner(3), &owner(5)];
    let code = ledger.refused(NAME, cancel_of(started), &three);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, cancel_of(started), &[&owner(1), &owner(3)]);
    assert_eq!(ledger.record(NAME).pending_recovery, None);
}

#[test]
fn an_honest_owner_waits_for_the_guard_and_goes_on() {
    let mut ledger = with_guard(true, 2 * DAY);
    let other = ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    let code = ledger.refused(NAME, guard_finish(other), &[&owner(1)]);
    assert_eq!(code, NamesCode::GuardNotPending);
    let code = ledger.refused(NAME, guard_finish(unknown()), &[&owner(1)]);
    assert_eq!(code, NamesCode::OpAhead);
    // An offer, which can be accepted under the identifier it began with.
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let accepted = ledger.sign(NAME, accept(transfer), &[&owner(2)]);
    ledger.at += 2 * DAY - 1;
    let code = ledger.refused(NAME, guard_finish(transfer), &[&owner(1)]);
    assert_eq!(code, NamesCode::GuardTooEarly);
    assert!(code.may_pass());
    ledger.at += 1;
    let code = ledger.refused(NAME, guard_finish(transfer), &[&owner(3)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, guard_finish(transfer), &[&owner(1)]);
    ledger.apply(&accepted).expect("it is open now");
    assert_eq!(ledger.record(NAME).owner, single(2));

    // New keys, which the delegated name follows when they count.
    let mut ledger = with_guard(true, 2 * DAY);
    ledger.ok(NAME, delegate(Some(4)), &[&owner(1)]);
    let rotate = Action::RotateOwner {
        new_owner: single(2),
    };
    let code = ledger.refused(NAME, rotate.clone(), &[&owner(1)]);
    assert_eq!(code, NamesCode::NewOwnerUnproven);
    let change = ledger.ok(NAME, rotate.clone(), &[&owner(1), &owner(2)]);
    // The owner can think again.
    ledger.ok(NAME, Action::GuardVeto { change }, &[&owner(1)]);
    let change = ledger.ok(NAME, rotate, &[&owner(1), &owner(2)]);
    let finish = ledger.sign(NAME, guard_finish(change), &[&owner(1)]);
    ledger.at += 2 * DAY;
    assert_eq!(ledger.record(CHILD).owner, single(1));
    // Whatever else has changed since that was signed.
    ledger.ok(NAME, target(6), &[&owner(1)]);
    ledger.apply(&finish).expect("for this change");
    assert_eq!(ledger.record(NAME).owner, single(2));
    assert_eq!(ledger.record(CHILD).owner, single(2));
    assert_eq!(ledger.record(NAME).epoch, 2);
}

#[test]
fn an_offer_has_to_last_longer_than_the_guard() {
    let mut ledger = with_guard(true, 2 * DAY);
    ledger.at = 3 * DAY;
    let code = ledger.refused(NAME, offer_to(2), &[&owner(1)]);
    assert_eq!(code, NamesCode::TransferInvalid);
    ledger.at = 2 * DAY;
    let change = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    // Nobody finished it in time, so it is of no use, and can be withdrawn.
    ledger.at = 5 * DAY;
    let code = ledger.refused(NAME, guard_finish(change), &[&owner(1)]);
    assert_eq!(code, NamesCode::TransferInvalid);
    let other = Action::GuardVeto { change: unknown() };
    let code = ledger.refused(NAME, other, &[&owner(1)]);
    assert_eq!(code, NamesCode::OpAhead);
    ledger.ok(NAME, Action::GuardVeto { change }, &[&owner(1)]);
    assert_eq!(ledger.record(NAME).pending_guarded, None);
}

#[test]
fn a_thief_who_changes_the_name_in_every_block_does_not_delay_a_recovery() {
    let mut ledger = with_guard(false, 2 * DAY);
    // Both are signed before the thief begins.
    let start = ledger.sign(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let finish = ledger.sign(NAME, finish_of(start.id()), &[&owner(3)]);
    assert_eq!(start.operation().version, 0);
    for number in 5..8 {
        ledger.ok(NAME, target(number), &[&owner(1)]);
    }
    let code = ledger.apply(&finish).expect_err("too early").code;
    assert_eq!(code, NamesCode::OpAhead);
    ledger.apply(&start).expect("for this owner");
    for number in 5..8 {
        ledger.ok(NAME, target(number), &[&owner(1)]);
    }
    ledger.at += DAY;
    ledger.ok(NAME, target(9), &[&owner(1)]);
    ledger.apply(&finish).expect("for this recovery");
    assert_eq!(ledger.record(NAME).owner, single(4));
    // Neither counts again.
    for operation in [&start, &finish] {
        let code = ledger.apply(operation).expect_err("again").code;
        assert_eq!(code, NamesCode::OpWrongEpoch);
    }
}

#[test]
fn the_start_of_a_recovery_counts_once() {
    let mut ledger = with_guard(true, 0);
    let start = ledger.sign(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let last = start.operation().valid_until;
    ledger.apply(&start).expect("started");
    let code = ledger.apply(&start).expect_err("it is pending").code;
    assert_eq!(code, NamesCode::RecoveryUsed);
    ledger.ok(NAME, cancel_of(start.id()), &[&owner(1)]);
    for at in [ledger.at, last] {
        ledger.at = at;
        let code = ledger.apply(&start).expect_err("it was cancelled").code;
        assert_eq!(code, NamesCode::RecoveryUsed);
        let judged = ledger.state.judge(&start, at);
        assert!(matches!(judged, Verdict::Never(_)));
    }
    ledger.at = last + 1;
    let code = ledger.apply(&start).expect_err("out of time").code;
    assert_eq!(code, NamesCode::OpExpired);
    // The recovery keys can sign another one, and the old one is forgotten.
    let next = ledger.ok(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let kept: Vec<OpId> = ledger.state.spent().map(|one| one.operation).collect();
    assert_eq!(kept, [next]);
}

#[test]
fn the_start_of_a_recovery_is_not_valid_for_long() {
    let mut ledger = with_guard(true, 0);
    let last = ledger.at + MAX_RECOVERY_START_MS + 1;
    let signers = [&owner(3), &owner(4)];
    let start = sign_at(
        &ledger.state,
        ledger.at,
        NAME,
        recover_for(4),
        last,
        &signers,
    );
    let start = start.verify().expect("good signatures");
    let code = ledger.apply(&start).expect_err("for too long").code;
    assert_eq!(code, NamesCode::RecoveryLasting);
    assert!(code.may_pass());
    ledger.at += 1;
    ledger.apply(&start).expect("near enough");
}

#[test]
fn the_start_of_a_recovery_waits_for_what_it_needs() {
    let mut ledger = Ledger::with_name();
    let start = ledger.sign(NAME, recover_for(4), &[&owner(3), &owner(4)]);
    let waits = |ledger: &Ledger| {
        let judged = ledger.state.judge(&start, ledger.at);
        matches!(judged, Verdict::NotYet(_))
    };
    assert!(waits(&ledger), "there are no recovery keys");
    ledger.ok(NAME, recovery(5), &[&owner(1)]);
    assert!(waits(&ledger), "they are others");
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    assert_eq!(ledger.state.judge(&start, ledger.at), Verdict::Valid);
    let other = ledger.ok(NAME, recover_for(3), &[&owner(3)]);
    assert!(waits(&ledger), "another recovery is pending");
    ledger.ok(NAME, cancel_of(other), &[&owner(1)]);
    ledger.apply(&start).expect("now it is its turn");
}

#[test]
fn an_owner_gets_rid_of_hostile_recovery_keys_while_they_recover() {
    let mut ledger = with_guard(true, 0);
    let first = ledger.ok(NAME, recover_for(3), &[&owner(3)]);
    ledger.ok(NAME, cancel_of(first), &[&owner(1)]);
    // They are quicker than the next change by the owner.
    let late = ledger.sign(NAME, NO_RECOVERY, &[&owner(1)]);
    let second = ledger.ok(NAME, recover_for(5), &[&owner(3), &owner(5)]);
    let code = ledger
        .apply(&late)
        .expect_err("the version is another")
        .code;
    assert_eq!(code, NamesCode::OpWrongVersion);
    // Now it is the turn of the owner, and they can do nothing about it.
    let removal = ledger.sign(NAME, NO_RECOVERY, &[&owner(1)]);
    let code = ledger.refused(NAME, recover_for(6), &[&owner(3), &owner(6)]);
    assert_eq!(code, NamesCode::RecoveryPending);
    ledger
        .apply(&removal)
        .expect("it ends the recovery as well");
    let record = ledger.record(NAME);
    assert_eq!((&record.recovery, &record.pending_recovery), (&None, &None));
    let changes: Vec<&Change> = record.history.iter().map(|entry| &entry.change).collect();
    let expected = [
        &Change::RecoveryCancelled { recovery: second },
        &Change::RecoverySet { recovery: None },
    ];
    assert!(changes.ends_with(&expected));
    let code = ledger.refused(NAME, recover_for(6), &[&owner(3), &owner(6)]);
    assert_eq!(code, NamesCode::RecoveryNotConfigured);

    // With a guard they could veto it, so it does not end a recovery either.
    let mut ledger = with_guard(true, 2 * DAY);
    ledger.ok(NAME, recover_for(3), &[&owner(3)]);
    let code = ledger.refused(NAME, NO_RECOVERY, &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryPending);
}
