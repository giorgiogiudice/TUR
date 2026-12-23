// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

use super::*;
use crate::op::{Recovery, SignedOperation};
use crate::owner::OwnerSecret;
use crate::testing::{DAY_MS as DAY, genesis, name, owner, signed, site};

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
        ledger.ok(NAME, register(1), &[&owner(1)]);
        ledger
    }

    fn try_apply(
        &mut self,
        subject: &str,
        action: Action,
        signers: &[&OwnerSecret],
    ) -> Result<OpId, NamesError> {
        let operation = signed(&self.state, subject, action, signers);
        self.apply(&operation)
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

fn register(number: u8) -> Action {
    Action::Register {
        owner: single(number),
        target: Some(site(number)),
    }
}

fn target(number: u8) -> Action {
    Action::SetTarget {
        target: Some(site(number)),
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
        recovery: Some(Recovery {
            by: single(number),
            delay_ms: DAY,
        }),
    }
}

fn recover_for(number: u8) -> Action {
    Action::RecoveryStart {
        new_owner: single(number),
    }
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
    assert_eq!(record.target, Some(site(1)));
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
    ledger.ok("example.ai", register(2), &[&owner(2)]);
}

#[test]
fn the_first_registration_gets_the_name() {
    let mut ledger = Ledger::new();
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
fn a_key_registers_so_many_names_in_a_day() {
    let mut ledger = Ledger::new();
    for number in 0..5 {
        ledger.ok(&format!("name{number}.tur"), register(1), &[&owner(1)]);
    }
    let code = ledger.refused("name5.tur", register(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::RegistrationLimit);
    assert!(code.may_pass());
    ledger.ok("name5.tur", register(2), &[&owner(2)]);
    ledger.at = DAY - 1;
    let code = ledger.refused("name6.tur", register(1), &[&owner(1)]);
    assert_eq!(code, NamesCode::RegistrationLimit);
    ledger.at = DAY;
    ledger.ok("name6.tur", register(1), &[&owner(1)]);
    // What does not count any more is not kept.
    assert_eq!(ledger.state.registrations().count(), 1);
}

#[test]
fn nobody_else_uses_up_the_limit_of_a_key() {
    let mut ledger = Ledger::new();
    // Owner 2 names owner 1 as the second key and signs alone.
    let both = OwnerSpec::new(vec![owner(1).key(), owner(2).key()], 1).expect("1 of 2");
    for number in 0..5 {
        let action = Action::Register {
            owner: both.clone(),
            target: None,
        };
        ledger.ok(&format!("name{number}.tur"), action, &[&owner(2)]);
    }
    ledger.ok("mine.tur", register(1), &[&owner(1)]);
}

#[test]
fn an_operation_is_for_one_ledger_and_for_a_time() {
    let mut ledger = Ledger::with_name();
    let make = |ledger_id: LedgerId, valid_until: u64| {
        let operation = Operation {
            ledger: ledger_id,
            name: name(NAME),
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
    assert_eq!(ledger.record(NAME).target, Some(site(2)));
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
        Action::RemoveAdmin {
            key: owner(2).key(),
        },
        recovery(2),
        offer_to(2),
    ] {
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
    ledger.ok(NAME, admin(2, &[Permission::Target]), &[&owner(1)]);
    let key = owner(2).key();
    ledger.ok(NAME, Action::RemoveAdmin { key }, &[&owner(1)]);
    let code = ledger.refused(NAME, target(2), &[&owner(2)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    let code = ledger.refused(NAME, Action::RemoveAdmin { key }, &[&owner(1)]);
    assert_eq!(code, NamesCode::AdminUnknown);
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
    let keys: Vec<OwnerKey> = ledger.record(NAME).admins.iter().map(|one| one.key).collect();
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
    assert_eq!(record.target, Some(site(1)));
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
        (TargetChoice::Keep, Some(site(1))),
        (TargetChoice::Clear, None),
        (TargetChoice::Set(site(2)), Some(site(2))),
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
    ledger.ok(NAME, admin(3, &[Permission::Target]), &[&owner(1)]);
    ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    let child = name(CHILD);
    for (action, signer) in [
        (target(2), 1),
        (target(2), 3),
        (admin(3, &[Permission::Target]), 1),
        (
            Action::RemoveAdmin {
                key: owner(3).key(),
            },
            1,
        ),
        (recovery(4), 1),
        (offer_to(3), 1),
        (delegate(None), 1),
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
    // The next operation removes it and says so.
    ledger.ok(NAME, target(2), &[&owner(1)]);
    let record = ledger.record(NAME);
    assert_eq!(record.pending_transfer, None);
    assert_eq!(record.version, 3);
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
    let code = ledger.refused(NAME, accept(OpId::from_bytes([1; 32])), &[&owner(2)]);
    assert_eq!(code, NamesCode::TransferNone);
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
        recovery: Some(Recovery {
            by: single(3),
            delay_ms: DAY - 1,
        }),
    };
    let code = ledger.refused(NAME, short, &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryDelayTooShort);

    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    let code = ledger.refused(NAME, recover_for(4), &[&owner(1)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    let code = ledger.refused(NAME, Action::RecoveryFinish, &[&owner(3)]);
    assert_eq!(code, NamesCode::RecoveryNotPending);
    ledger.ok(NAME, recover_for(4), &[&owner(3)]);
    let code = ledger.refused(NAME, recover_for(5), &[&owner(3)]);
    assert_eq!(code, NamesCode::RecoveryPending);

    ledger.at = 1000 + DAY - 1;
    let code = ledger.refused(NAME, Action::RecoveryFinish, &[&owner(3)]);
    assert_eq!(code, NamesCode::RecoveryTooEarly);
    assert!(code.may_pass());
    ledger.at += 1;
    let code = ledger.refused(NAME, Action::RecoveryFinish, &[&owner(4)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, Action::RecoveryFinish, &[&owner(3)]);
    let record = ledger.record(NAME);
    assert_eq!((record.owner.clone(), record.epoch), (single(4), 2));
    assert_eq!(record.recovery, None);
    assert_eq!(record.pending_recovery, None);
}

#[test]
fn the_owner_stops_a_recovery() {
    let mut ledger = Ledger::with_name();
    let code = ledger.refused(NAME, Action::RecoveryCancel, &[&owner(1)]);
    assert_eq!(code, NamesCode::RecoveryNotPending);
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    ledger.ok(NAME, recover_for(4), &[&owner(3)]);
    // Neither new keys nor an offer while it is pending.
    let none = Action::SetRecovery { recovery: None };
    for action in [none.clone(), offer_to(2)] {
        let code = ledger.refused(NAME, action, &[&owner(1)]);
        assert_eq!(code, NamesCode::RecoveryPending);
    }
    let code = ledger.refused(NAME, Action::RecoveryCancel, &[&owner(3)]);
    assert_eq!(code, NamesCode::NotAuthorised);
    ledger.ok(NAME, Action::RecoveryCancel, &[&owner(1)]);
    ledger.ok(NAME, none, &[&owner(1)]);
    assert_eq!(ledger.record(NAME).owner, single(1));
}

#[test]
fn no_offer_is_accepted_during_a_recovery() {
    let mut ledger = Ledger::with_name();
    ledger.ok(NAME, recovery(3), &[&owner(1)]);
    let transfer = ledger.ok(NAME, offer_to(2), &[&owner(1)]);
    ledger.ok(NAME, recover_for(4), &[&owner(3)]);
    let code = ledger.refused(NAME, accept(transfer), &[&owner(2)]);
    assert_eq!(code, NamesCode::TransferDuringRecovery);
    ledger.at = 1000 + DAY;
    ledger.ok(NAME, Action::RecoveryFinish, &[&owner(3)]);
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
    assert_eq!((child.mode, child.epoch, child.version), (Mode::Delegated, 1, 1));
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
    for action in [offer_to(2), recovery(2), admin(2, &[Permission::Target]), below] {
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
    assert_eq!(ledger.record(CHILD).target, Some(site(3)));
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
            ledger.ok(&subject, register(number), &[&owner(number)]);
        }
        ledger.state
    };
    let state = build([1, 2, 3]);
    assert_eq!(state.hash(), build([3, 1, 2]).hash());
    assert_eq!(state.hash(), state.clone().hash());

    let records: Vec<NameRecord> = state.records().cloned().collect();
    let counts: Vec<Registrations> = state.registrations().copied().collect();
    let restored = State::restore(&genesis(4), records.clone(), Vec::new(), counts.clone())
        .expect("restored");
    assert_eq!(restored, state);
    assert_eq!(restored.hash(), state.hash());

    // Every part of a record counts.
    let changes: [fn(&mut NameRecord); 7] = [
        |record| record.epoch += 1,
        |record| record.version += 1,
        |record| record.target = None,
        |record| record.created_at += 1,
        |record| record.mode = Mode::Independent,
        |record| record.history.clear(),
        |record| record.manager = Some(record.owner.keys()[0]),
    ];
    for (number, change) in changes.iter().enumerate() {
        let mut changed = records.clone();
        change(&mut changed[0]);
        let other = State::restore(&genesis(4), changed, Vec::new(), counts.clone())
            .expect("restored");
        assert_ne!(other.hash(), state.hash(), "{number}");
    }
    // A removed name is not the same as one that exists.
    let other = State::restore(&genesis(4), Vec::new(), records, counts).expect("restored");
    assert_ne!(other.hash(), state.hash());
}

#[test]
fn a_damaged_state_is_not_restored() {
    let ledger = Ledger::with_name();
    let record = ledger.record(NAME).clone();
    let twice = vec![record.clone(), record.clone()];
    let error = State::restore(&genesis(4), twice, Vec::new(), Vec::new()).expect_err("twice");
    assert_eq!(error.code, NamesCode::StateInvalid);
    let mut renamed = record;
    renamed.name = name("other.tur");
    let error =
        State::restore(&genesis(4), vec![renamed], Vec::new(), Vec::new()).expect_err("renamed");
    assert_eq!(error.code, NamesCode::StateInvalid);
}

#[test]
fn a_counter_at_its_end_is_an_error_and_no_panic() {
    let ledger = Ledger::with_name();
    let mut record = ledger.record(NAME).clone();
    record.version = u64::MAX;
    let state =
        State::restore(&genesis(4), vec![record], Vec::new(), Vec::new()).expect("restored");
    let operation = signed(&state, NAME, target(2), &[&owner(1)]);
    let error = state.check(&operation, 1000).expect_err("the last version");
    assert_eq!(error.code, NamesCode::CounterExhausted);
}
