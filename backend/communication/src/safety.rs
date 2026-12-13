use crate::{CharacterId, Communication, Error, Interaction};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct CaseId(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReportReason {
    Harassment,
    Impersonation,
    ContactSharing,
    InappropriateContent,
    Emergency,
    Other,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Decision {
    NoAction,
    Warning,
    RestrictCommunication,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CaseStatus {
    Submitted,
    InReview,
    Resolved(Decision),
    Appealed(Decision),
    AppealResolved(Decision),
}

impl CaseStatus {
    pub(super) fn restricts(self) -> bool {
        matches!(
            self,
            Self::Resolved(Decision::RestrictCommunication)
                | Self::Appealed(Decision::RestrictCommunication)
                | Self::AppealResolved(Decision::RestrictCommunication)
        )
    }
}

/// Staff-only case data. Does not store chat, free-form evidence, or account identities.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ModerationCase {
    pub id: CaseId,
    pub reporter: CharacterId,
    pub subject: Option<CharacterId>,
    pub reason: ReportReason,
    pub status: CaseStatus,
}

#[derive(Clone, Copy)]
pub(super) enum Consent {
    RequestedBy(CharacterId),
    Granted,
}

impl Communication {
    pub(super) fn blocked(&self, first: CharacterId, second: CharacterId) -> bool {
        self.blocks.contains(&(first, second)) || self.blocks.contains(&(second, first))
    }

    pub(super) fn restricted(&self, id: CharacterId) -> bool {
        self.cases
            .values()
            .any(|case| case.subject == Some(id) && case.status.restricts())
    }

    pub fn set_blocked(
        &mut self,
        by: CharacterId,
        other: CharacterId,
        blocked: bool,
    ) -> Result<(), Error> {
        self.validate_pair(by, other)?;
        if blocked {
            self.blocks.insert((by, other));
            self.follows.remove(&(by, other));
            self.follows.remove(&(other, by));
            let (first, second) = ordered(by, other);
            self.consents
                .retain(|&(a, b, _), _| (a, b) != (first, second));
        } else {
            self.blocks.remove(&(by, other));
        }
        Ok(())
    }

    pub fn set_muted(
        &mut self,
        by: CharacterId,
        other: CharacterId,
        muted: bool,
    ) -> Result<(), Error> {
        self.validate_pair(by, other)?;
        if muted {
            self.mutes.insert((by, other));
        } else {
            self.mutes.remove(&(by, other));
        }
        Ok(())
    }

    pub fn request_consent(
        &mut self,
        by: CharacterId,
        other: CharacterId,
        interaction: Interaction,
    ) -> Result<(), Error> {
        self.validate_pair(by, other)?;
        if self.blocked(by, other)
            || self.mutes.contains(&(other, by))
            || self.restricted(by)
            || self.restricted(other)
        {
            return Err(Error::NotAvailable);
        }
        self.consents
            .entry(consent_key(by, other, interaction))
            .or_insert(Consent::RequestedBy(by));
        Ok(())
    }

    pub fn grant_consent(
        &mut self,
        by: CharacterId,
        other: CharacterId,
        interaction: Interaction,
    ) -> Result<(), Error> {
        self.validate_pair(by, other)?;
        if self.blocked(by, other) || self.restricted(by) || self.restricted(other) {
            return Err(Error::NotAvailable);
        }
        let entry = self
            .consents
            .get_mut(&consent_key(by, other, interaction))
            .ok_or(Error::NoConsentRequest)?;
        match *entry {
            Consent::RequestedBy(requester) if requester == other => {
                *entry = Consent::Granted;
                Ok(())
            }
            _ => Err(Error::NoConsentRequest),
        }
    }

    pub fn has_consent_request(
        &self,
        recipient: CharacterId,
        requester: CharacterId,
        interaction: Interaction,
    ) -> bool {
        !self.blocked(recipient, requester)
            && !self.mutes.contains(&(recipient, requester))
            && !self.restricted(recipient)
            && !self.restricted(requester)
            && matches!(
                self.consents.get(&consent_key(recipient, requester, interaction)),
                Some(Consent::RequestedBy(by)) if *by == requester
            )
    }

    pub fn withdraw_consent(
        &mut self,
        by: CharacterId,
        other: CharacterId,
        interaction: Interaction,
    ) -> Result<(), Error> {
        self.validate_pair(by, other)?;
        self.consents.remove(&consent_key(by, other, interaction));
        Ok(())
    }

    pub fn has_consent(
        &self,
        first: CharacterId,
        second: CharacterId,
        interaction: Interaction,
    ) -> bool {
        !self.blocked(first, second)
            && (interaction == Interaction::Telephone
                || (!self.restricted(first) && !self.restricted(second)))
            && matches!(
                self.consents.get(&consent_key(first, second, interaction)),
                Some(Consent::Granted)
            )
    }

    /// Out-of-character safety entry point; deliberately independent of chat policies.
    pub fn report(
        &mut self,
        reporter: CharacterId,
        subject: Option<CharacterId>,
        reason: ReportReason,
    ) -> Result<CaseId, Error> {
        self.character(reporter)?;
        if let Some(subject) = subject {
            self.character(subject)?;
        }
        let id = CaseId(self.next_case);
        self.next_case += 1;
        self.cases.insert(
            id,
            ModerationCase {
                id,
                reporter,
                subject,
                reason,
                status: CaseStatus::Submitted,
            },
        );
        Ok(id)
    }

    /// Staff-only lookup. Do not forward the entire record to a player.
    pub fn moderation_case(&self, id: CaseId) -> Result<&ModerationCase, Error> {
        self.cases.get(&id).ok_or(Error::UnknownCase)
    }

    /// Staff-only: emergency cases first, then other new reports and appeals in ID order.
    pub fn review_queue(&self) -> impl Iterator<Item = &ModerationCase> {
        [true, false].into_iter().flat_map(move |emergency| {
            self.cases.values().filter(move |case| {
                matches!(case.status, CaseStatus::Submitted | CaseStatus::Appealed(_))
                    && (case.reason == ReportReason::Emergency) == emergency
            })
        })
    }

    pub fn report_status(&self, by: CharacterId, id: CaseId) -> Result<CaseStatus, Error> {
        let case = self.moderation_case(id)?;
        if case.reporter == by || case.subject == Some(by) {
            Ok(case.status)
        } else {
            Err(Error::UnknownCase)
        }
    }

    /// Staff-only: claim a submitted report for review.
    pub fn begin_review(&mut self, id: CaseId) -> Result<(), Error> {
        self.transition(id, |case| {
            (case.status == CaseStatus::Submitted).then_some(CaseStatus::InReview)
        })
    }

    /// Staff-only: resolve a case or decide an appeal.
    pub fn decide(&mut self, id: CaseId, decision: Decision) -> Result<(), Error> {
        self.transition(id, |case| {
            if case.subject.is_none() && decision != Decision::NoAction {
                return None;
            }
            match case.status {
                CaseStatus::InReview => Some(CaseStatus::Resolved(decision)),
                CaseStatus::Appealed(_) => Some(CaseStatus::AppealResolved(decision)),
                _ => None,
            }
        })
    }

    pub fn appeal(&mut self, by: CharacterId, id: CaseId) -> Result<(), Error> {
        if self.moderation_case(id)?.subject != Some(by) {
            return Err(Error::UnknownCase);
        }
        self.transition(id, |case| match case.status {
            CaseStatus::Resolved(
                decision @ (Decision::Warning | Decision::RestrictCommunication),
            ) => Some(CaseStatus::Appealed(decision)),
            _ => None,
        })
    }

    fn transition(
        &mut self,
        id: CaseId,
        change: impl FnOnce(&ModerationCase) -> Option<CaseStatus>,
    ) -> Result<(), Error> {
        let case = self.cases.get_mut(&id).ok_or(Error::UnknownCase)?;
        case.status = change(case).ok_or(Error::InvalidCaseTransition)?;
        Ok(())
    }

    pub(super) fn validate_pair(
        &self,
        first: CharacterId,
        second: CharacterId,
    ) -> Result<(), Error> {
        self.character(first)?;
        self.character(second)?;
        if first == second {
            return Err(Error::NotAvailable);
        }
        Ok(())
    }
}

fn ordered(first: CharacterId, second: CharacterId) -> (CharacterId, CharacterId) {
    (first.min(second), first.max(second))
}

fn consent_key(
    first: CharacterId,
    second: CharacterId,
    interaction: Interaction,
) -> (CharacterId, CharacterId, Interaction) {
    let (first, second) = ordered(first, second);
    (first, second, interaction)
}
