// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! What the follower knows, in the words of the control protocol.

use std::collections::BTreeMap;

use tur_names::codes::NamesCode;
use tur_names::follower::{Answer, Follower, Outcome, Standing};
use tur_names::owner::{OwnerKey, OwnerSpec};
use tur_names::record::{Life, NameRecord, Transfer};
use tur_names::{Name, OpId, Pin};
use tur_network::site::SiteRecord;
use tur_network::{ContentId, SiteId};

use super::LookUp;
use crate::control_names::{
    Below, Freshness, KeyForms, MAX_BELOW, MAX_HISTORY, NameHistory, Offer, Offers, Party,
    Position, Resolved, Shown, SiteHere, Submission, states,
};
use crate::errors::{Failure, ShellCode};
use crate::gateway::Browsable;

/// How fresh an answer is.
fn freshness_of<T>(answer: &Answer<T>) -> Freshness {
    let (standing, missing_blocks) = match answer.standing {
        Standing::Current { .. } => ("current", 0),
        Standing::Behind { blocks } => ("behind", blocks),
        Standing::Unconfirmed => ("unconfirmed", 0),
    };
    Freshness {
        height: answer.height,
        at: answer.at,
        verified_as_of: answer.verified_as_of,
        standing: standing.to_owned(),
        code: answer.standing.code(),
        missing_blocks,
    }
}

/// How fresh everything the follower knows is.
pub(super) fn freshness(follower: &Follower) -> Freshness {
    let chain = follower.chain();
    freshness_of(&Answer {
        value: (),
        height: chain.final_height(),
        at: chain.final_time(),
        verified_as_of: follower.verified_as_of(),
        standing: follower.standing(),
    })
}

fn party(keys: &OwnerSpec) -> Party {
    let forms = |key: &OwnerKey| KeyForms {
        key: *key,
        fingerprint: key.fingerprint(),
        spoken: key.spoken(),
    };
    Party {
        keys: keys.keys().iter().map(forms).collect(),
        threshold: keys.threshold(),
    }
}

fn below(follower: &Follower, name: &Name) -> Below {
    let below = follower.below(name).value;
    let first = |records: &[&NameRecord]| -> Vec<Name> {
        let names = records.iter().take(MAX_BELOW);
        names.map(|record| record.name.clone()).collect()
    };
    Below {
        included: first(&below.included),
        included_count: below.included.len() as u64,
        not_included: first(&below.not_included),
        not_included_count: below.not_included.len() as u64,
    }
}

fn offer(follower: &Follower, record: &NameRecord, transfer: &Transfer) -> Offer {
    Offer {
        name: record.name.clone(),
        transfer: transfer.id,
        epoch: record.epoch,
        from: party(&record.owner),
        to: party(&transfer.to),
        keep_target: transfer.keep_target,
        target: record.target,
        note_hash: transfer.note_hash,
        expires_at: transfer.expires_at,
        below: below(follower, &record.name),
    }
}

/// What a name shows.
pub(super) fn resolve(follower: &Follower, name: Name) -> Resolved {
    let target = follower.resolve(&name);
    Resolved {
        life: follower.life(&name).value,
        epoch: follower.record(&name).value.map(|record| record.epoch),
        target: target.value,
        freshness: freshness_of(&target),
        name,
    }
}

/// Everything about a name but its history.
pub(super) fn show(follower: &Follower, sites: &Browsable, name: Name, now_ms: u64) -> Shown {
    let found = follower.record(&name);
    let state = follower.chain().final_state();
    let life = follower.life(&name).value;
    let record = found.value;
    // An offer of a name that does not count cannot be accepted.
    let open = record
        .filter(|_| life == Some(Life::Active))
        .and_then(|record| Some((record, record.open_transfer(now_ms)?)));
    Shown {
        life,
        owner: record.map(|record| party(&record.owner)),
        next: state
            .next_position(&name, now_ms)
            .map(|(epoch, version)| Position { epoch, version }),
        site_here: record
            .and_then(|record| sites.get(&record.target?.site))
            .map(|site| SiteHere {
                version: site.seq,
                record: site.record,
            }),
        offer: open.map(|(record, transfer)| offer(follower, record, transfer)),
        below: below(follower, &name),
        record: record.map(|record| {
            let mut record = record.clone();
            record.history.clear();
            Box::new(record)
        }),
        freshness: freshness_of(&found),
        name,
    }
}

/// The versions of sites here that names show, by their tree manifests.
pub(super) fn pinned(
    follower: &Follower,
    sites: &Browsable,
    now_ms: u64,
) -> BTreeMap<ContentId, SiteRecord> {
    // Each version once, however many names show it.
    let mut wanted: Vec<(SiteId, Pin)> = Vec::new();
    for record in follower.chain().final_state().records() {
        let Some(target) = record.target else {
            continue;
        };
        let Some(pin) = target.pin.filter(|_| sites.contains_key(&target.site)) else {
            continue;
        };
        // Nothing if the name has expired.
        if follower.resolve(&record.name).value.is_some() {
            wanted.push((target.site, pin));
        }
    }
    wanted.sort_unstable_by_key(|(site, pin)| (*site, pin.seq, pin.record_id));
    wanted.dedup();
    wanted
        .iter()
        .filter_map(|(site, pin)| {
            let site = sites.get(site)?;
            let record = site.signed(pin.seq, &pin.record_id, now_ms / 1_000)?;
            Some((record.root, record))
        })
        .collect()
}

/// Some of the steps in the history of a name.
pub(super) fn history(
    follower: &Follower,
    name: Name,
    skip: u64,
    limit: Option<u32>,
) -> NameHistory {
    let found = follower.history(&name);
    let limit = limit.unwrap_or(MAX_HISTORY).min(MAX_HISTORY);
    let skip = usize::try_from(skip).unwrap_or(usize::MAX);
    let entries = found.value.iter().skip(skip).take(limit as usize);
    NameHistory {
        entries: entries.cloned().collect(),
        count: found.value.len() as u64,
        freshness: freshness_of(&found),
        name,
    }
}

/// The names that are offered to somebody.
pub(super) fn offers(follower: &Follower, key: &OwnerKey, now_ms: u64) -> Offers {
    let found = follower.offers_to(key, now_ms);
    let offers = found.value.iter().filter_map(|record| {
        let transfer = record.pending_transfer.as_ref()?;
        Some(offer(follower, record, transfer))
    });
    Offers {
        offers: offers.collect(),
        freshness: freshness_of(&found),
    }
}

/// What the gateway shows for a name, if what is known here was confirmed not
/// longer ago than `max_stale_ms`.
pub(super) fn look_up(follower: &Follower, name: &Name, now_ms: u64, max_stale_ms: u64) -> LookUp {
    let answer = follower.resolve(name);
    let since = answer.verified_as_of;
    let Some(as_of) = since.filter(|as_of| now_ms.saturating_sub(*as_of) <= max_stale_ms) else {
        return LookUp::Stale { since };
    };
    let Some(record) = follower.record(name).value else {
        return LookUp::Nothing(NamesCode::NameUnknown.into());
    };
    match (follower.life(name).value, answer.value) {
        (Some(Life::Active), Some(target)) => LookUp::Shows {
            target,
            epoch: record.epoch,
            as_of,
        },
        (Some(Life::Active), None) => LookUp::Nothing(ShellCode::NamesNoSite.into()),
        _ => LookUp::Nothing(NamesCode::NameExpired.into()),
    }
}

/// An operation that is decided.
pub(super) fn decided(operation: OpId, outcome: &Outcome) -> Submission {
    let mut submission = Submission {
        operation,
        state: states::FINAL.to_owned(),
        height: None,
        code: None,
        message: None,
        witness_said: None,
        saved: true,
    };
    match outcome {
        Outcome::Final(height) => submission.height = Some(*height),
        Outcome::Refused(error) => {
            submission.state = states::REFUSED.to_owned();
            submission.code = Some(error.code);
            submission.message = Some(Failure::from(error.clone()).message);
        }
    }
    submission
}

/// An operation the follower has not seen decided, if it has it.
pub(super) fn tracked(follower: &Follower, operation: OpId, saved: bool) -> Option<Submission> {
    let tracked = follower.tracked().get(&operation)?;
    let state = if tracked.is_held() {
        states::HELD
    } else {
        states::PENDING
    };
    Some(Submission {
        operation,
        state: state.to_owned(),
        height: None,
        code: None,
        message: None,
        witness_said: tracked.witness_said,
        saved,
    })
}

/// The height of the block an operation is in, whenever it was handed in and
/// by whom. Looks through all names.
pub(super) fn recorded(follower: &Follower, operation: &OpId) -> Option<u64> {
    let state = follower.chain().final_state();
    state.spent_at(operation).or_else(|| {
        state
            .records()
            .find_map(|record| state.applied_at(&record.name, operation))
    })
}
