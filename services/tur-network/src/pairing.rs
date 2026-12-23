// SPDX-License-Identifier: LicenseRef-TUR-Noncommercial-1.0.0

//! Pairing: how two nodes that do not know each other come to trust each
//! other.
//!
//! One person creates an [`Invitation`] and gives its [`Ticket`] to the other
//! person by some other way: on paper, by telephone, in a message they trust.
//! The other person's node connects and proves that it has the ticket; the
//! inviting node proves the same in its answer. What each proof covers:
//!
//! * the request: the invitation secret, the inviter and the joiner, so it is
//!   good for these two nodes only;
//! * the acceptance: the same, in the other order and under another name, so
//!   the request cannot be sent back as the acceptance.
//!
//! The transport has already authenticated both nodes when this begins. It
//! tells each side who the other is.
//!
//! Both sides then show the same six digits. People who compare them know
//! that they paired with each other.
//!
//! # What a stranger can spoil
//!
//! While an invitation is open, any node that can reach this one may present
//! a proof, and [`MAX_ATTEMPTS`] wrong ones make the invitation void. So a
//! stranger who can reach the node can **prevent** a pairing, as often as
//! they like. They can never bring about a wrong one, and they learn nothing.
//!
//! The trade is deliberate. An invitation that stayed open whatever happened
//! would have to rely on its secret alone for as long as it is open; with the
//! limit, guessing ends after three attempts, however fast they come and
//! however many identities make them. The person sees that it happened and
//! creates another invitation, if need be when the node cannot be reached by
//! strangers.

use std::fmt;

use ring::hmac;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

use crate::SCHEMA_VERSION;
use crate::codes::{NetworkCode, NetworkError};
use crate::encoding::{base32_decode, base32_encode, hex_decode_array, hex_encode};
use crate::files::{check_header, from_document, to_document};
use crate::identity::NodeId;
use crate::record::{Ability, AddrHint, validate_hints};
use crate::trust::{Role, TrustEntry, clean_label, validate_label};

/// The version of the pairing messages and of the ticket.
pub const PAIR_VERSION: u32 = 1;

/// What every ticket begins with.
pub const TICKET_PREFIX: &str = "tur-pair:";

/// The longest ticket, in bytes. The most addresses a ticket may hold fit.
pub const MAX_TICKET: usize = 32 * 1024;

/// How many wrong proofs make an invitation void.
pub const MAX_ATTEMPTS: u32 = 3;

/// The `kind` of the file that holds the open invitations.
pub const INVITATIONS_KIND: &str = "tur-network-invitations";

/// How long an invitation is remembered after its expiry, in seconds, to be
/// able to say why an attempt failed.
const REMEMBER_EXPIRED: u64 = 60 * 60;

const REQUEST_CONTEXT: &[u8] = b"tur-network/pair/1/request\0";
const ACCEPT_CONTEXT: &[u8] = b"tur-network/pair/1/accept\0";
const SAS_CONTEXT: &[u8] = b"tur-network/pair/1/sas\0";

/// The secret of an invitation: 16 random bytes. Whoever has it can pair.
///
/// Its debug form shows nothing, and it is cleared from memory on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct PairSecret([u8; 16]);

impl PairSecret {
    /// The secret with these bytes. They must come from the random generator
    /// of the operating system.
    pub fn from_bytes(bytes: [u8; 16]) -> PairSecret {
        PairSecret(bytes)
    }

    fn to_hex(&self) -> String {
        hex_encode(&self.0)
    }

    fn from_hex(text: &str) -> Option<PairSecret> {
        hex_decode_array(text).map(PairSecret)
    }

    fn key(&self) -> hmac::Key {
        hmac::Key::new(hmac::HMAC_SHA256, &self.0)
    }

    fn proof(&self, context: &[u8], first: &NodeId, second: &NodeId) -> String {
        let tag = hmac::sign(&self.key(), &proof_input(context, first, second));
        hex_encode(tag.as_ref())
    }

    /// Whether `proof` is the proof for these nodes. Compared in constant
    /// time.
    fn proves(&self, context: &[u8], first: &NodeId, second: &NodeId, proof: &str) -> bool {
        let Some(tag) = hex_decode_array::<32>(proof) else {
            return false;
        };
        hmac::verify(&self.key(), &proof_input(context, first, second), &tag).is_ok()
    }

    /// The six digits both people see.
    fn short_code(&self, inviter: &NodeId, joiner: &NodeId) -> String {
        let tag = hmac::sign(&self.key(), &proof_input(SAS_CONTEXT, inviter, joiner));
        let mut number: u32 = 0;
        for &byte in tag.as_ref().iter().take(4) {
            number = (number << 8) | u32::from(byte);
        }
        format!("{:06}", number % 1_000_000)
    }
}

impl Drop for PairSecret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for PairSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PairSecret(..)")
    }
}

fn proof_input(context: &[u8], first: &NodeId, second: &NodeId) -> Vec<u8> {
    let mut input: Vec<u8> = Vec::with_capacity(context.len() + 64);
    input.extend_from_slice(context);
    input.extend_from_slice(first.as_bytes());
    input.extend_from_slice(second.as_bytes());
    input
}

/// An invitation as the inviting node keeps it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    /// The node that invites.
    pub inviter: NodeId,
    /// The secret in the ticket.
    pub secret: PairSecret,
    /// When it stops being valid, in Unix seconds.
    pub expires_at: u64,
    /// What the other node will be to this one. Not in the ticket.
    pub role: Role,
    /// What the other node will be allowed here. Not in the ticket.
    pub abilities: Vec<Ability>,
    /// The name this node will use for the other one. Without it, the name
    /// the other node gives itself. Not in the ticket.
    pub label: Option<String>,
    /// Where the inviting node can be reached.
    pub hints: Vec<AddrHint>,
}

impl Invitation {
    /// The ticket to give to the other person.
    pub fn ticket(&self) -> Ticket {
        Ticket {
            inviter: self.inviter,
            secret: self.secret.clone(),
            expires_at: self.expires_at,
            hints: self.hints.clone(),
        }
    }
}

/// What the other person is given: who invites, the secret, until when, and
/// where to connect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ticket {
    /// The node that invites.
    pub inviter: NodeId,
    /// The secret of the invitation.
    pub secret: PairSecret,
    /// When the invitation stops being valid, in Unix seconds.
    pub expires_at: u64,
    /// Where the inviting node can be reached.
    pub hints: Vec<AddrHint>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct TicketBody {
    v: u32,
    inviter: NodeId,
    secret: String,
    expires_at: u64,
    hints: Vec<AddrHint>,
}

impl Ticket {
    /// The ticket as text: `tur-pair:` and base32.
    ///
    /// Whoever sees the text can pair, so it is shown once, to the person who
    /// created the invitation.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::TicketInvalid`], which no ticket causes.
    pub fn to_text(&self) -> Result<String, NetworkError> {
        let body = TicketBody {
            v: PAIR_VERSION,
            inviter: self.inviter,
            secret: self.secret.to_hex(),
            expires_at: self.expires_at,
            hints: self.hints.clone(),
        };
        let json = serde_json::to_vec(&body)
            .map_err(|_| ticket_invalid("the ticket cannot be written as JSON"))?;
        Ok(format!("{TICKET_PREFIX}{}", base32_encode(&json)))
    }

    /// Reads the text of a ticket.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::TicketInvalid`] for anything [`Ticket::to_text`] does
    /// not produce. The detail does not quote the ticket. Whether the ticket
    /// has expired is not checked here.
    pub fn parse(text: &str) -> Result<Ticket, NetworkError> {
        if text.len() > MAX_TICKET {
            return Err(ticket_invalid("the text is too long for a ticket"));
        }
        let encoded = text
            .strip_prefix(TICKET_PREFIX)
            .ok_or_else(|| ticket_invalid("a ticket begins with tur-pair:"))?;
        let json = base32_decode(encoded)
            .ok_or_else(|| ticket_invalid("the ticket has a wrong or missing character"))?;
        let body: TicketBody = serde_json::from_slice(&json)
            .map_err(|_| ticket_invalid("the ticket does not have the expected content"))?;
        if body.v != PAIR_VERSION {
            return Err(ticket_invalid("the ticket has an unknown version"));
        }
        let secret = PairSecret::from_hex(&body.secret)
            .ok_or_else(|| ticket_invalid("the secret in the ticket is not usable"))?;
        validate_hints(&body.hints)
            .map_err(|_| ticket_invalid("an address in the ticket is not usable"))?;
        Ok(Ticket {
            inviter: body.inviter,
            secret,
            expires_at: body.expires_at,
            hints: body.hints,
        })
    }
}

fn ticket_invalid(detail: &str) -> NetworkError {
    NetworkError::new(NetworkCode::TicketInvalid, detail)
}

/// The first message, from the joiner to the inviter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PairRequest {
    /// The version, [`PAIR_VERSION`].
    pub v: u32,
    /// Proves that the joiner has the ticket: 64 hexadecimal digits.
    pub proof: String,
    /// What the joiner calls itself.
    pub label: String,
}

/// The answer, from the inviter to the joiner.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case", deny_unknown_fields)]
pub enum PairReply {
    /// The joiner is trusted now.
    Accept {
        /// The version, [`PAIR_VERSION`].
        v: u32,
        /// Proves that the inviter has the secret: 64 hexadecimal digits.
        proof: String,
        /// What the inviter calls itself.
        label: String,
    },
    /// The joiner is not trusted.
    Reject {
        /// The version, [`PAIR_VERSION`].
        v: u32,
        /// Always [`NetworkCode::PairRefused`]: why is not told.
        code: String,
    },
}

/// What a completed pairing leads to on one side.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairOutcome {
    /// The entry to add to the trust list.
    pub entry: TrustEntry,
    /// Six digits, the same on both sides, for the two people to compare.
    pub short_code: String,
}

/// The inviter's answer to one request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InviterAnswer {
    /// What to send to the joiner.
    pub reply: PairReply,
    /// What to do here: the trust entry to add, or the precise reason for the
    /// refusal, which stays on this computer.
    pub outcome: Result<PairOutcome, NetworkError>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenInvitation {
    invitation: Invitation,
    failed_attempts: u32,
    used: bool,
}

impl OpenInvitation {
    fn is_open(&self, now: u64) -> bool {
        !self.used && self.failed_attempts < MAX_ATTEMPTS && now < self.invitation.expires_at
    }

    /// Why it is not open. Only asked of one that is not.
    fn closed_code(&self) -> NetworkCode {
        if self.used {
            NetworkCode::InvitationUsed
        } else if self.failed_attempts >= MAX_ATTEMPTS {
            NetworkCode::InvitationVoid
        } else {
            NetworkCode::InvitationExpired
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct InvitationFile {
    schema_version: u32,
    kind: String,
    invitations: Vec<StoredInvitation>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredInvitation {
    inviter: NodeId,
    secret: String,
    expires_at: u64,
    role: Role,
    abilities: Vec<Ability>,
    label: Option<String>,
    hints: Vec<AddrHint>,
    failed_attempts: u32,
    used: bool,
}

/// The inviting side: the invitations of this node and what became of them.
///
/// Each invitation goes from open to one of used, void and expired, and
/// never back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Inviter {
    invitations: Vec<OpenInvitation>,
}

impl Inviter {
    /// Adds an invitation.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::LabelInvalid`] or [`NetworkCode::RecordInvalid`] if its
    /// label or an address is not usable.
    pub fn add(&mut self, invitation: Invitation) -> Result<(), NetworkError> {
        if let Some(label) = &invitation.label {
            validate_label(label)?;
        }
        validate_hints(&invitation.hints)?;
        self.invitations.push(OpenInvitation {
            invitation,
            failed_attempts: 0,
            used: false,
        });
        Ok(())
    }

    /// Whether an invitation is open: not expired, not used and not void.
    pub fn is_open(&self, now: u64) -> bool {
        self.open_count(now) > 0
    }

    /// How many invitations are open.
    pub fn open_count(&self, now: u64) -> usize {
        self.invitations
            .iter()
            .filter(|open| open.is_open(now))
            .count()
    }

    /// Forgets invitations some time after their expiry. Returns whether
    /// there was one.
    pub fn prune(&mut self, now: u64) -> bool {
        let before = self.invitations.len();
        self.invitations
            .retain(|open| now < open.invitation.expires_at.saturating_add(REMEMBER_EXPIRED));
        self.invitations.len() != before
    }

    /// Answers a request of `remote`, whose identity the transport has
    /// proved. `label` is what this node calls itself.
    ///
    /// The checks, in this order: is an invitation open; is the proof right
    /// for this node and `remote`. A wrong proof counts against every open
    /// invitation, because nothing in it says which one was meant, and the
    /// third makes an invitation void. A right one spends its invitation.
    pub fn answer(
        &mut self,
        own: &NodeId,
        remote: &NodeId,
        request: &PairRequest,
        label: &str,
        now: u64,
    ) -> InviterAnswer {
        match self.check(own, remote, request, now) {
            Ok((outcome, proof)) => InviterAnswer {
                reply: PairReply::Accept {
                    v: PAIR_VERSION,
                    proof,
                    label: clean_label(label),
                },
                outcome: Ok(outcome),
            },
            Err(error) => InviterAnswer {
                reply: PairReply::Reject {
                    v: PAIR_VERSION,
                    code: NetworkCode::PairRefused.as_str().to_owned(),
                },
                outcome: Err(error),
            },
        }
    }

    /// The outcome and the proof of acceptance, or why there is none.
    fn check(
        &mut self,
        own: &NodeId,
        remote: &NodeId,
        request: &PairRequest,
        now: u64,
    ) -> Result<(PairOutcome, String), NetworkError> {
        if request.v != PAIR_VERSION {
            return Err(NetworkError::new(
                NetworkCode::FrameInvalid,
                "the pairing request has an unknown version",
            ));
        }
        if !self.is_open(now) {
            // The one created last is the one people are talking about.
            let code = self
                .invitations
                .last()
                .map_or(NetworkCode::InvitationNone, OpenInvitation::closed_code);
            return Err(NetworkError::new(
                code,
                format!("node {remote} asked to pair and no invitation is open"),
            ));
        }
        let matching = self.invitations.iter_mut().find(|open| {
            open.is_open(now)
                && open
                    .invitation
                    .secret
                    .proves(REQUEST_CONTEXT, own, remote, &request.proof)
        });
        let Some(open) = matching else {
            for open in &mut self.invitations {
                if open.is_open(now) {
                    open.failed_attempts += 1;
                }
            }
            return Err(NetworkError::new(
                NetworkCode::ProofInvalid,
                format!("the pairing proof of node {remote} is wrong"),
            ));
        };
        open.used = true;
        let invitation = &open.invitation;
        let label = match &invitation.label {
            Some(label) => label.clone(),
            None => clean_label(&request.label),
        };
        let outcome = PairOutcome {
            entry: TrustEntry {
                node: *remote,
                label,
                role: invitation.role,
                abilities: invitation.abilities.clone(),
                added_at: now,
                revoked_at: None,
                domain: None,
            },
            short_code: invitation.secret.short_code(own, remote),
        };
        let proof = invitation.secret.proof(ACCEPT_CONTEXT, remote, own);
        Ok((outcome, proof))
    }

    /// The JSON document of the invitations. It holds their secrets.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`], which no invitation causes.
    pub fn to_json(&self) -> Result<String, NetworkError> {
        let invitations: Vec<StoredInvitation> = self
            .invitations
            .iter()
            .map(|open| StoredInvitation {
                inviter: open.invitation.inviter,
                secret: open.invitation.secret.to_hex(),
                expires_at: open.invitation.expires_at,
                role: open.invitation.role,
                abilities: open.invitation.abilities.clone(),
                label: open.invitation.label.clone(),
                hints: open.invitation.hints.clone(),
                failed_attempts: open.failed_attempts,
                used: open.used,
            })
            .collect();
        to_document(&InvitationFile {
            schema_version: SCHEMA_VERSION,
            kind: INVITATIONS_KIND.to_owned(),
            invitations,
        })
    }

    /// Reads the document of [`Inviter::to_json`].
    ///
    /// # Errors
    ///
    /// [`NetworkCode::StateInvalid`].
    pub fn from_json(text: &str) -> Result<Inviter, NetworkError> {
        let file: InvitationFile = from_document(text)?;
        check_header(file.schema_version, &file.kind, INVITATIONS_KIND)?;
        let mut invitations: Vec<OpenInvitation> = Vec::with_capacity(file.invitations.len());
        for stored in file.invitations {
            let secret = PairSecret::from_hex(&stored.secret).ok_or_else(|| {
                NetworkError::new(
                    NetworkCode::StateInvalid,
                    "the secret of an invitation is not usable",
                )
            })?;
            if let Some(label) = &stored.label {
                validate_label(label).map_err(stored_invalid)?;
            }
            validate_hints(&stored.hints).map_err(stored_invalid)?;
            invitations.push(OpenInvitation {
                invitation: Invitation {
                    inviter: stored.inviter,
                    secret,
                    expires_at: stored.expires_at,
                    role: stored.role,
                    abilities: stored.abilities,
                    label: stored.label,
                    hints: stored.hints,
                },
                failed_attempts: stored.failed_attempts,
                used: stored.used,
            });
        }
        Ok(Inviter { invitations })
    }
}

fn stored_invalid(error: NetworkError) -> NetworkError {
    NetworkError::new(NetworkCode::StateInvalid, error.detail)
}

/// The joining side: one ticket on its way to becoming trust.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Joiner {
    ticket: Ticket,
    own: NodeId,
    role: Role,
    requested: bool,
}

impl Joiner {
    /// Begins to use a ticket. `role` is what the inviting node will be to
    /// this one: [`Role::Peer`] unless the person says it is their own.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::InvitationExpired`] if the ticket has expired.
    /// [`NetworkCode::TicketInvalid`] if it is this node's own.
    pub fn new(ticket: Ticket, own: NodeId, role: Role, now: u64) -> Result<Joiner, NetworkError> {
        if ticket.inviter == own {
            return Err(ticket_invalid("the ticket was made by this node"));
        }
        if now >= ticket.expires_at {
            return Err(NetworkError::new(
                NetworkCode::InvitationExpired,
                "the ticket has expired",
            ));
        }
        Ok(Joiner {
            ticket,
            own,
            role,
            requested: false,
        })
    }

    /// The node to connect to.
    pub fn inviter(&self) -> NodeId {
        self.ticket.inviter
    }

    /// Where the inviting node can be reached, as the ticket says.
    pub fn hints(&self) -> &[AddrHint] {
        &self.ticket.hints
    }

    /// Whether the ticket has expired.
    pub fn is_expired(&self, now: u64) -> bool {
        now >= self.ticket.expires_at
    }

    /// The request to send to `remote`, whose identity the transport has
    /// proved. `label` is what this node calls itself.
    ///
    /// It may be asked for again after a connection was lost.
    ///
    /// # Errors
    ///
    /// [`NetworkCode::WrongInviter`] if `remote` is not the inviter.
    pub fn request(&mut self, remote: &NodeId, label: &str) -> Result<PairRequest, NetworkError> {
        self.check_remote(remote)?;
        self.requested = true;
        Ok(PairRequest {
            v: PAIR_VERSION,
            proof: self
                .ticket
                .secret
                .proof(REQUEST_CONTEXT, &self.ticket.inviter, &self.own),
            label: clean_label(label),
        })
    }

    /// Reads the answer of `remote`. The pairing is over either way.
    ///
    /// # Errors
    ///
    /// * [`NetworkCode::WrongInviter`]: `remote` is not the inviter.
    /// * [`NetworkCode::FrameInvalid`]: nothing was asked, or the version is
    ///   unknown.
    /// * [`NetworkCode::PairRefused`]: the inviter refused.
    /// * [`NetworkCode::AcceptInvalid`]: it accepted without the right proof.
    pub fn finish(
        self,
        remote: &NodeId,
        reply: &PairReply,
        now: u64,
    ) -> Result<PairOutcome, NetworkError> {
        self.check_remote(remote)?;
        let (version, accepted) = match reply {
            PairReply::Accept { v, proof, label } => (*v, Some((proof, label))),
            PairReply::Reject { v, .. } => (*v, None),
        };
        if !self.requested || version != PAIR_VERSION {
            return Err(NetworkError::new(
                NetworkCode::FrameInvalid,
                "the pairing reply was not asked for or has an unknown version",
            ));
        }
        let Some((proof, label)) = accepted else {
            return Err(NetworkError::new(
                NetworkCode::PairRefused,
                format!("node {remote} refused the pairing"),
            ));
        };
        let secret = &self.ticket.secret;
        if !secret.proves(ACCEPT_CONTEXT, &self.own, remote, proof) {
            return Err(NetworkError::new(
                NetworkCode::AcceptInvalid,
                format!("node {remote} accepted without a valid proof"),
            ));
        }
        Ok(PairOutcome {
            entry: TrustEntry {
                node: *remote,
                label: clean_label(label),
                role: self.role,
                abilities: vec![Ability::Connect, Ability::Message],
                added_at: now,
                revoked_at: None,
                domain: None,
            },
            short_code: secret.short_code(remote, &self.own),
        })
    }

    fn check_remote(&self, remote: &NodeId) -> Result<(), NetworkError> {
        if *remote != self.ticket.inviter {
            return Err(NetworkError::new(
                NetworkCode::WrongInviter,
                format!("node {remote} is not the inviter in the ticket"),
            ));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::secret;

    const NOW: u64 = 1_800_000_000;

    fn alice() -> NodeId {
        secret(1).node_id()
    }

    fn bob() -> NodeId {
        secret(2).node_id()
    }

    fn mallory() -> NodeId {
        secret(3).node_id()
    }

    fn invitation(number: u8) -> Invitation {
        Invitation {
            inviter: alice(),
            secret: PairSecret::from_bytes([number; 16]),
            expires_at: NOW + 600,
            role: Role::OwnNode,
            abilities: vec![Ability::Connect],
            label: None,
            hints: vec![AddrHint::Direct {
                addr: "192.0.2.7:4433".to_owned(),
            }],
        }
    }

    fn inviter() -> Inviter {
        let mut inviter = Inviter::default();
        inviter.add(invitation(9)).expect("added");
        inviter
    }

    fn joiner(own: NodeId) -> Joiner {
        Joiner::new(invitation(9).ticket(), own, Role::Peer, NOW).expect("a valid ticket")
    }

    fn wrong_request() -> PairRequest {
        PairRequest {
            v: 1,
            proof: "00".repeat(32),
            label: "mallory".to_owned(),
        }
    }

    fn code_of<T>(result: Result<T, NetworkError>) -> NetworkCode {
        match result {
            Ok(_) => panic!("accepted"),
            Err(error) => error.code,
        }
    }

    #[test]
    fn two_nodes_pair() {
        let mut inviter = inviter();
        let mut joiner = joiner(bob());
        let request = joiner.request(&alice(), "bob's laptop").expect("asked");
        let answer = inviter.answer(&alice(), &bob(), &request, "alice's desktop", NOW + 5);
        let on_alice = answer.outcome.expect("accepted");
        let on_bob = joiner
            .finish(&alice(), &answer.reply, NOW + 6)
            .expect("proved");

        assert_eq!(on_alice.entry.node, bob());
        assert_eq!(on_alice.entry.label, "bob's laptop");
        assert_eq!(on_alice.entry.role, Role::OwnNode);
        assert_eq!(on_alice.entry.abilities, vec![Ability::Connect]);
        assert_eq!(on_alice.entry.added_at, NOW + 5);
        assert_eq!(on_bob.entry.node, alice());
        assert_eq!(on_bob.entry.label, "alice's desktop");
        assert_eq!(on_bob.entry.role, Role::Peer);

        assert_eq!(on_alice.short_code, on_bob.short_code);
        assert_eq!(on_alice.short_code.len(), 6);
        assert!(on_alice.short_code.bytes().all(|b| b.is_ascii_digit()));
        assert!(!inviter.is_open(NOW + 6));
    }

    #[test]
    fn the_label_of_the_invitation_wins() {
        let mut inviter = Inviter::default();
        let mut named = invitation(9);
        named.label = Some("the laptop upstairs".to_owned());
        inviter.add(named).expect("added");
        let request = joiner(bob()).request(&alice(), "bob\n").expect("asked");
        let answer = inviter.answer(&alice(), &bob(), &request, "alice", NOW);
        let outcome = answer.outcome.expect("accepted");
        assert_eq!(outcome.entry.label, "the laptop upstairs");
    }

    #[test]
    fn an_expired_invitation_is_refused_on_both_sides() {
        let mut inviter = inviter();
        let request = joiner(bob()).request(&alice(), "bob").expect("asked");
        let answer = inviter.answer(&alice(), &bob(), &request, "alice", NOW + 600);
        assert_eq!(code_of(answer.outcome), NetworkCode::InvitationExpired);
        let late = Joiner::new(invitation(9).ticket(), bob(), Role::Peer, NOW + 600);
        assert_eq!(code_of(late), NetworkCode::InvitationExpired);

        assert!(!inviter.prune(NOW + 600));
        assert!(inviter.prune(NOW + 600 + REMEMBER_EXPIRED));
        let answer = inviter.answer(&alice(), &bob(), &request, "alice", NOW);
        assert_eq!(code_of(answer.outcome), NetworkCode::InvitationNone);
    }

    #[test]
    fn an_invitation_is_good_for_one_node() {
        let mut inviter = inviter();
        let request = joiner(bob()).request(&alice(), "bob").expect("asked");
        let first = inviter.answer(&alice(), &bob(), &request, "alice", NOW);
        assert!(first.outcome.is_ok());
        let second = joiner(mallory()).request(&alice(), "m").expect("asked");
        for (node, request) in [(bob(), request), (mallory(), second)] {
            let answer = inviter.answer(&alice(), &node, &request, "alice", NOW);
            assert_eq!(code_of(answer.outcome), NetworkCode::InvitationUsed);
        }
    }

    #[test]
    fn three_wrong_proofs_make_an_invitation_void() {
        let mut inviter = inviter();
        for _ in 0..MAX_ATTEMPTS {
            assert!(inviter.is_open(NOW));
            let answer = inviter.answer(&alice(), &mallory(), &wrong_request(), "alice", NOW);
            assert_eq!(code_of(answer.outcome), NetworkCode::ProofInvalid);
        }
        assert!(!inviter.is_open(NOW));
        // Now even the right proof is too late.
        let request = joiner(bob()).request(&alice(), "bob").expect("asked");
        let answer = inviter.answer(&alice(), &bob(), &request, "alice", NOW);
        assert_eq!(code_of(answer.outcome), NetworkCode::InvitationVoid);
    }

    #[test]
    fn two_wrong_proofs_leave_the_invitation_open() {
        let mut inviter = inviter();
        for _ in 0..2 {
            let answer = inviter.answer(&alice(), &mallory(), &wrong_request(), "alice", NOW);
            assert!(answer.outcome.is_err());
        }
        let request = joiner(bob()).request(&alice(), "bob").expect("asked");
        let answer = inviter.answer(&alice(), &bob(), &request, "alice", NOW);
        assert!(answer.outcome.is_ok());
    }

    #[test]
    fn a_request_is_good_for_the_node_that_made_it() {
        let mut inviter = inviter();
        // Mallory passes on what Bob sent.
        let request = joiner(bob()).request(&alice(), "bob").expect("asked");
        let answer = inviter.answer(&alice(), &mallory(), &request, "alice", NOW);
        assert_eq!(code_of(answer.outcome), NetworkCode::ProofInvalid);
    }

    #[test]
    fn two_invitations_can_be_open_together() {
        let mut inviter = inviter();
        inviter.add(invitation(8)).expect("added");
        assert_eq!(inviter.open_count(NOW), 2);
        for (number, node) in [(8, bob()), (9, mallory())] {
            let ticket = invitation(number).ticket();
            let mut joiner = Joiner::new(ticket, node, Role::Peer, NOW).expect("valid");
            let request = joiner.request(&alice(), "x").expect("asked");
            let answer = inviter.answer(&alice(), &node, &request, "alice", NOW);
            assert!(answer.outcome.is_ok());
        }
        assert_eq!(inviter.open_count(NOW), 0);
    }

    #[test]
    fn a_refusal_reveals_nothing() {
        let request = joiner(bob()).request(&alice(), "bob").expect("asked");
        let mut used = inviter();
        let first = used.answer(&alice(), &bob(), &request, "alice", NOW);
        assert!(first.outcome.is_ok());
        let replies = [
            Inviter::default().answer(&alice(), &bob(), &request, "alice", NOW),
            inviter().answer(&alice(), &bob(), &request, "alice", NOW + 9999),
            inviter().answer(&alice(), &bob(), &wrong_request(), "alice", NOW),
            used.answer(&alice(), &bob(), &request, "alice", NOW),
        ];
        let mut codes: Vec<NetworkCode> = Vec::new();
        for answer in replies {
            let expected = PairReply::Reject {
                v: 1,
                code: "TUR-NETWORK-PAIR-007".to_owned(),
            };
            assert_eq!(answer.reply, expected);
            codes.push(code_of(answer.outcome));
        }
        assert_eq!(
            codes,
            vec![
                NetworkCode::InvitationNone,
                NetworkCode::InvitationExpired,
                NetworkCode::ProofInvalid,
                NetworkCode::InvitationUsed,
            ]
        );
    }

    #[test]
    fn a_forged_acceptance_is_refused() {
        let mut asked = joiner(bob());
        let request = asked.request(&alice(), "bob").expect("asked");
        let accept = |proof: String| PairReply::Accept {
            v: 1,
            proof,
            label: "alice".to_owned(),
        };
        // Without the secret; and with the joiner's own proof sent back.
        for proof in ["00".repeat(32), request.proof, "short".to_owned()] {
            let result = asked.clone().finish(&alice(), &accept(proof), NOW);
            assert_eq!(code_of(result), NetworkCode::AcceptInvalid);
        }
    }

    #[test]
    fn only_the_inviter_is_asked_and_heard() {
        let mut inviter = inviter();
        let mut asked = joiner(bob());
        let elsewhere = asked.request(&mallory(), "bob");
        assert_eq!(code_of(elsewhere), NetworkCode::WrongInviter);
        let request = asked.request(&alice(), "bob").expect("asked");
        let reply = inviter
            .answer(&alice(), &bob(), &request, "alice", NOW)
            .reply;
        let result = asked.clone().finish(&mallory(), &reply, NOW);
        assert_eq!(code_of(result), NetworkCode::WrongInviter);
        // An answer to a question that was never asked.
        let result = joiner(bob()).finish(&alice(), &reply, NOW);
        assert_eq!(code_of(result), NetworkCode::FrameInvalid);
        assert!(asked.finish(&alice(), &reply, NOW).is_ok());

        let own = Joiner::new(invitation(9).ticket(), alice(), Role::Peer, NOW);
        assert_eq!(code_of(own), NetworkCode::TicketInvalid);
    }

    #[test]
    fn a_ticket_survives_being_text() {
        let ticket = invitation(9).ticket();
        let text = ticket.to_text().expect("written");
        assert!(text.starts_with(TICKET_PREFIX));
        assert_eq!(Ticket::parse(&text), Ok(ticket.clone()));
        // Neither the role nor the abilities are in it.
        let json = base32_decode(&text[TICKET_PREFIX.len()..]).expect("base32");
        let json = String::from_utf8(json).expect("text");
        assert!(!json.contains("own-node") && !json.contains("abilities"));
        assert!(!format!("{ticket:?}").contains("9, 9"));
    }

    #[test]
    fn a_ticket_is_read_strictly() {
        let text = invitation(9).ticket().to_text().expect("written");
        let encoded = &text[TICKET_PREFIX.len()..];
        let json = base32_decode(encoded).expect("base32");
        let json = String::from_utf8(json).expect("text");
        let encode = |json: &str| format!("{TICKET_PREFIX}{}", base32_encode(json.as_bytes()));
        assert_eq!(encode(&json), text);
        let secret_text = "09".repeat(16);
        assert!(json.contains(&secret_text));
        let cases = [
            String::new(),
            TICKET_PREFIX.to_owned(),
            encoded.to_owned(),
            format!(" {text}"),
            format!("{text}\n"),
            text.to_uppercase(),
            encode(&json.replace("\"v\":1", "\"v\":2")),
            encode(&json.replace("\"v\":1", "\"v\":1,\"role\":\"own-node\"")),
            encode(&json.replace(&secret_text, "0909")),
            encode(&json.replace("192.0.2.7:4433", "example.org:80")),
            "x".repeat(MAX_TICKET + 1),
        ];
        for wrong in cases {
            assert_ne!(wrong, text);
            let error = Ticket::parse(&wrong).expect_err("refused");
            assert_eq!(error.code, NetworkCode::TicketInvalid);
            assert!(!error.detail.contains("0909"), "{}", error.detail);
        }
    }

    #[test]
    fn invitations_survive_a_restart() {
        let mut before = inviter();
        let mut named = invitation(8);
        named.label = Some("laptop".to_owned());
        before.add(named).expect("added");
        let answer = before.answer(&alice(), &mallory(), &wrong_request(), "alice", NOW);
        assert!(answer.outcome.is_err());
        let text = before.to_json().expect("written");
        assert_eq!(Inviter::from_json(&text), Ok(before));

        for wrong in [
            text.replace("\"schema_version\": 1", "\"schema_version\": 2"),
            text.replace("\"used\"", "\"more\""),
            text.replace("0808", "08"),
        ] {
            assert_ne!(wrong, text);
            let error = Inviter::from_json(&wrong).expect_err("refused");
            assert_eq!(error.code, NetworkCode::StateInvalid);
        }
    }
}
