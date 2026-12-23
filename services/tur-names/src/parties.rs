// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Whose signatures an operation needs, and which of them it has.
//!
//! This is help for people who pass an operation around until everybody has
//! signed it. What counts is what [`crate::state`] decides when the operation
//! is applied; a name can have another owner by then.

use serde::Serialize;

use crate::op::{Action, Permission, SubnameMode, VerifiedOperation};
use crate::owner::{OwnerKey, OwnerSpec};
use crate::record::NameRecord;

/// Somebody whose signatures an operation needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Party {
    /// Who, in words.
    pub who: &'static str,
    /// Their keys. `None` if only the record of the name tells, and it is not
    /// known.
    pub keys: Option<OwnerSpec>,
    /// Those of the keys that have signed.
    pub signed: Vec<OwnerKey>,
    /// Those of the keys that have not.
    pub open: Vec<OwnerKey>,
    /// How many more of them have to sign. Without the keys, `None`.
    pub missing: Option<usize>,
}

impl Party {
    fn new(who: &'static str, keys: Option<&OwnerSpec>, signers: &[OwnerKey]) -> Party {
        let all = keys.map(OwnerSpec::keys).unwrap_or_default();
        let (signed, open): (Vec<OwnerKey>, Vec<OwnerKey>) =
            all.iter().copied().partition(|key| signers.contains(key));
        let missing = keys.map(|keys| usize::from(keys.threshold()).saturating_sub(signed.len()));
        Party {
            who,
            keys: keys.cloned(),
            signed,
            open,
            missing,
        }
    }

    /// The party in words, one statement each.
    pub fn describe(&self) -> Vec<String> {
        let Some(missing) = self.missing else {
            return vec![format!(
                "{}: has to sign. Which keys that are, a saved state tells (--state)",
                self.who
            )];
        };
        let mut lines = vec![match missing {
            0 => format!("{}: has signed", self.who),
            1 => format!("{}: ONE MORE SIGNATURE IS NEEDED, by any of", self.who),
            more => format!("{}: {more} MORE SIGNATURES ARE NEEDED, by any of", self.who),
        }];
        if missing > 0 {
            for key in &self.open {
                lines.push(format!("  {}", key.describe()));
            }
        }
        lines
    }
}

/// Everybody whose signatures an operation needs. `record` is the record of its
/// name, if it is known.
///
/// An announcement needs nobody in particular, and what an administrator or a
/// manager may do alone and has signed needs nobody else.
pub fn parties(operation: &VerifiedOperation, record: Option<&NameRecord>) -> Vec<Party> {
    let signers = operation.signers();
    let party = |who: &'static str, keys: Option<&OwnerSpec>| Party::new(who, keys, signers);
    let owner = || party("the owner", record.map(|record| &record.owner));
    let by_helper = |permission: Permission| {
        let ([signer], Some(record)) = (signers, record) else {
            return false;
        };
        let admin = record.admin(signer);
        record.manager == Some(*signer)
            || admin.is_some_and(|admin| admin.permissions.contains(&permission))
    };
    let recovery = || {
        let keys = record.and_then(|record| record.recovery.as_ref());
        party("the recovery keys", keys.map(|recovery| &recovery.by))
    };
    match &operation.operation().action {
        Action::RegisterCommit { .. } => Vec::new(),
        Action::Register { owner, .. } => vec![party("the owner", Some(owner))],
        Action::SetTarget { .. } if by_helper(Permission::Target) => Vec::new(),
        Action::SubnameCreate {
            mode: SubnameMode::Delegated { .. },
            ..
        } if by_helper(Permission::Subnames) => Vec::new(),
        Action::SetTarget { .. }
        | Action::Renew
        | Action::SubnameCreate { .. }
        | Action::SubnameRemove { .. }
        | Action::SubnameRelease { .. }
        | Action::SetAdmin { .. }
        | Action::RemoveAdmin { .. }
        | Action::SetRecovery { .. }
        | Action::TransferStart { .. }
        | Action::TransferCancel { .. }
        | Action::GuardFinish { .. } => vec![owner()],
        Action::RecoveryCancel { .. } => {
            let settings = record.and_then(|record| record.recovery.as_ref());
            if settings.is_some_and(|settings| !settings.owner_can_cancel) {
                vec![owner(), recovery()]
            } else {
                vec![owner()]
            }
        }
        // Either of the two is enough.
        Action::GuardVeto { .. } => {
            let by_owner = record.is_some_and(|record| {
                let is_owner = |key: &OwnerKey| record.owner.contains(key);
                signers.iter().any(is_owner)
            });
            vec![if by_owner { owner() } else { recovery() }]
        }
        Action::RotateOwner { new_owner } => {
            vec![owner(), party("the new keys", Some(new_owner))]
        }
        Action::TransferAccept { .. } | Action::TransferDecline { .. } => {
            let offer = record.and_then(|record| record.pending_transfer.as_ref());
            vec![party("the recipient", offer.map(|offer| &offer.to))]
        }
        Action::RecoveryStart { new_owner } => {
            vec![recovery(), party("the new owner", Some(new_owner))]
        }
        Action::RecoveryFinish { .. } => vec![recovery()],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::OpId;
    use crate::op::Recovery;
    use crate::state::State;
    use crate::testing::{announce, genesis, name, owner, register, sign};

    const NAME: &str = "example.tur";

    fn ledger() -> State {
        let mut state = State::new(&genesis(4));
        let action = announce(&state, NAME, 1);
        for (action, at) in [(action, 0), (register(1), 1000)] {
            let operation = sign(&state, NAME, action, &[&owner(1)]);
            let operation = operation.verify().expect("good signatures");
            state.apply(&operation, at, 1).expect("applied");
        }
        state
    }

    #[test]
    fn everybody_who_has_to_sign_new_keys_is_listed() {
        let state = ledger();
        let keys = vec![owner(2).key(), owner(3).key(), owner(4).key()];
        let new_owner = OwnerSpec::new(keys, 2).expect("2 of 3");
        let action = Action::RotateOwner { new_owner };
        let signed = sign(&state, NAME, action, &[&owner(1), &owner(3)]);
        let operation = signed.verify().expect("good signatures");
        let record = state.record(&name(NAME));
        let all = parties(&operation, record);
        assert_eq!(all.len(), 2);
        assert_eq!((all[0].who, all[0].missing), ("the owner", Some(0)));
        assert_eq!((all[1].who, all[1].missing), ("the new keys", Some(1)));
        assert_eq!(all[1].signed, [owner(3).key()]);
        assert_eq!(all[1].open.len(), 2);
        let text = all[1].describe().join("\n");
        assert!(text.contains("ONE MORE"), "{text}");
        assert!(text.contains(&owner(2).key().to_string()), "{text}");
        assert!(!text.contains(&owner(3).key().to_string()), "{text}");

        // Without the record, the keys of the present owner are not known.
        let all = parties(&operation, None);
        assert_eq!((all[0].keys.as_ref(), all[0].missing), (None, None));
        assert_eq!(all[1].missing, Some(1));
        assert!(all[0].describe().concat().contains("--state"));
    }

    #[test]
    fn an_announcement_needs_nobody_in_particular() {
        let state = ledger();
        let action = announce(&state, "other.tur", 2);
        let operation = sign(&state, "", action, &[&owner(3)]);
        let operation = operation.verify().expect("good signatures");
        assert!(parties(&operation, None).is_empty());
    }

    #[test]
    fn a_cancellation_needs_the_recovery_keys_if_the_owner_said_so() {
        let mut state = ledger();
        for (owner_can_cancel, expected) in [(true, 1), (false, 2)] {
            let recovery = Some(Recovery {
                owner_can_cancel,
                ..Recovery::new(OwnerSpec::single(owner(3).key()), 86_400_000)
            });
            let settings = Action::SetRecovery { recovery };
            let settings = sign(&state, NAME, settings, &[&owner(1)]);
            let settings = settings.verify().expect("good signatures");
            state.apply(&settings, 2000, 2).expect("applied");
            // Who has to sign does not depend on which recovery it is.
            let recovery = OpId::from_bytes([1; 32]);
            let cancel = Action::RecoveryCancel { recovery };
            let cancel = sign(&state, NAME, cancel, &[&owner(1)]);
            let cancel = cancel.verify().expect("good signatures");
            let all = parties(&cancel, state.record(&name(NAME)));
            assert_eq!(all.len(), expected);
            assert_eq!(all[0].missing, Some(0));
        }
    }
}
