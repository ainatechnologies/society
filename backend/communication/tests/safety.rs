use society_communication::{
    AgeBand, CaseStatus, Channel, CharacterId, Communication, Decision, Error, Interaction,
    Presentation, Rating, ReportReason, Role, SendOutcome,
};

const ELINA: CharacterId = CharacterId(1);
const FARID: CharacterId = CharacterId(2);
const GOL: CharacterId = CharacterId(3);

fn registry() -> Communication {
    let mut service = Communication::default();
    for (id, name) in [
        (ELINA, "Elina Afra"),
        (FARID, "Farid Borna"),
        (GOL, "Gol Chenar"),
    ] {
        service
            .register(id, name, AgeBand::Adult, Role::Resident)
            .unwrap();
    }
    service
}

fn message(
    service: &mut Communication,
    from: CharacterId,
    to: CharacterId,
) -> Result<SendOutcome, Error> {
    service.send(from, Channel::MessagingApp(to), Rating::General, "Hello")
}

#[test]
fn mute_is_directional_and_block_is_bilateral() {
    let mut service = registry();
    service.set_muted(ELINA, FARID, true).unwrap();
    assert_eq!(
        message(&mut service, FARID, ELINA),
        Err(Error::NotAvailable)
    );
    assert!(message(&mut service, ELINA, FARID).is_ok());
    assert!(message(&mut service, FARID, GOL).is_ok());
    service.set_muted(ELINA, FARID, false).unwrap();
    assert!(message(&mut service, FARID, ELINA).is_ok());
    service.set_blocked(FARID, ELINA, true).unwrap();
    assert_eq!(
        message(&mut service, FARID, ELINA),
        Err(Error::NotAvailable)
    );
    assert_eq!(
        message(&mut service, ELINA, FARID),
        Err(Error::NotAvailable)
    );
    service.set_blocked(ELINA, FARID, false).unwrap();
    assert_eq!(
        message(&mut service, ELINA, FARID),
        Err(Error::NotAvailable)
    );
    service.set_blocked(FARID, ELINA, false).unwrap();
    assert!(message(&mut service, ELINA, FARID).is_ok());
}

#[test]
fn rolling_rate_limit_covers_multiple_recipients_and_channels_but_not_reporting() {
    let mut service = registry();
    for i in 0..5 {
        service.advance_to(i).unwrap();
        let channel = if i % 2 == 0 {
            Channel::MessagingApp(FARID)
        } else {
            Channel::ProfessionalEmail(GOL)
        };
        assert!(service
            .send(ELINA, channel, Rating::General, "Good morning")
            .is_ok());
    }
    service.advance_to(9).unwrap();
    assert_eq!(message(&mut service, ELINA, FARID), Err(Error::RateLimited));
    assert!(service
        .report(ELINA, Some(FARID), ReportReason::Harassment)
        .is_ok());
    assert!(message(&mut service, FARID, ELINA).is_ok());
    service.advance_to(10).unwrap();
    assert!(message(&mut service, ELINA, FARID).is_ok());
    assert_eq!(message(&mut service, ELINA, FARID), Err(Error::RateLimited));
    assert_eq!(service.advance_to(9), Err(Error::InvalidClock));
}

#[test]
fn calls_require_recipient_consent_and_withdrawal_or_block_cancels_it() {
    let mut service = registry();
    let telephone = Interaction::Telephone;
    let call = |service: &mut Communication| {
        service.send(
            ELINA,
            Channel::Telephone(FARID),
            Rating::General,
            "@contact",
        )
    };
    assert_eq!(call(&mut service), Err(Error::NotAvailable));
    service
        .request_consent(ELINA, FARID, Interaction::Interpersonal)
        .unwrap();
    service
        .grant_consent(FARID, ELINA, Interaction::Interpersonal)
        .unwrap();
    assert_eq!(call(&mut service), Err(Error::NotAvailable));
    service.request_consent(ELINA, FARID, telephone).unwrap();
    assert!(service.has_consent_request(FARID, ELINA, telephone));
    assert!(!service.has_consent_request(ELINA, FARID, telephone));
    assert_eq!(
        service.grant_consent(ELINA, FARID, telephone),
        Err(Error::NoConsentRequest)
    );
    service.grant_consent(FARID, ELINA, telephone).unwrap();
    let outcome = call(&mut service).unwrap();
    assert!(outcome.contact_redacted);
    assert_eq!(outcome.deliveries[0].message.text, "[contact removed]");
    assert_eq!(
        outcome.deliveries[0].message.presentation,
        Presentation::Transcript
    );
    service.withdraw_consent(FARID, ELINA, telephone).unwrap();
    assert_eq!(call(&mut service), Err(Error::NotAvailable));
    service.set_blocked(FARID, ELINA, true).unwrap();
    assert_eq!(
        service.request_consent(ELINA, FARID, telephone),
        Err(Error::NotAvailable)
    );
    service.set_blocked(FARID, ELINA, false).unwrap();
    assert!(!service.has_consent(ELINA, FARID, Interaction::Interpersonal));
}

#[test]
fn send_restriction_does_not_prevent_receiving_consented_calls() {
    let mut service = registry();
    service
        .request_consent(ELINA, FARID, Interaction::Telephone)
        .unwrap();
    service
        .grant_consent(FARID, ELINA, Interaction::Telephone)
        .unwrap();

    let case = service
        .report(ELINA, Some(FARID), ReportReason::Harassment)
        .unwrap();
    service.begin_review(case).unwrap();
    service
        .decide(case, Decision::RestrictCommunication)
        .unwrap();

    assert!(message(&mut service, ELINA, FARID).is_ok());
    let call = service
        .send(ELINA, Channel::Telephone(FARID), Rating::General, "Hello")
        .unwrap();
    assert_eq!(call.deliveries.len(), 1);
    assert_eq!(call.deliveries[0].recipient, FARID);
    assert_eq!(
        service.send(FARID, Channel::Telephone(ELINA), Rating::General, "Hello"),
        Err(Error::NotAvailable)
    );
}

#[test]
fn staff_review_can_restrict_and_appeals_can_restore_communication() {
    let mut service = registry();
    let case = service
        .report(FARID, Some(ELINA), ReportReason::Harassment)
        .unwrap();
    assert_eq!(service.report_status(GOL, case), Err(Error::UnknownCase));
    assert_eq!(
        service.decide(case, Decision::RestrictCommunication),
        Err(Error::InvalidCaseTransition)
    );
    service.begin_review(case).unwrap();
    assert_eq!(service.report_status(FARID, case), Ok(CaseStatus::InReview));
    service
        .decide(case, Decision::RestrictCommunication)
        .unwrap();
    assert_eq!(
        message(&mut service, ELINA, FARID),
        Err(Error::NotAvailable)
    );
    assert_eq!(service.appeal(FARID, case), Err(Error::UnknownCase));
    service.appeal(ELINA, case).unwrap();
    assert_eq!(
        service.report_status(ELINA, case),
        Ok(CaseStatus::Appealed(Decision::RestrictCommunication))
    );
    assert_eq!(
        message(&mut service, ELINA, FARID),
        Err(Error::NotAvailable)
    );
    service.decide(case, Decision::NoAction).unwrap();
    assert_eq!(
        service.report_status(ELINA, case),
        Ok(CaseStatus::AppealResolved(Decision::NoAction))
    );
    assert_eq!(
        service.appeal(ELINA, case),
        Err(Error::InvalidCaseTransition)
    );
    assert!(message(&mut service, ELINA, FARID).is_ok());
}

#[test]
fn emergency_reporting_bypasses_restrictions_and_has_priority() {
    let mut service = registry();
    let ordinary = service
        .report(ELINA, Some(GOL), ReportReason::Impersonation)
        .unwrap();
    let restriction = service
        .report(FARID, Some(ELINA), ReportReason::Harassment)
        .unwrap();
    service.begin_review(restriction).unwrap();
    service
        .decide(restriction, Decision::RestrictCommunication)
        .unwrap();
    service.set_blocked(FARID, ELINA, true).unwrap();
    service.set_muted(FARID, ELINA, true).unwrap();
    assert_eq!(
        message(&mut service, ELINA, FARID),
        Err(Error::NotAvailable)
    );
    let emergency = service
        .report(ELINA, Some(FARID), ReportReason::Emergency)
        .unwrap();
    let help = service
        .report(ELINA, None, ReportReason::Emergency)
        .unwrap();
    assert_eq!(
        service
            .review_queue()
            .map(|case| case.id)
            .collect::<Vec<_>>(),
        vec![emergency, help, ordinary]
    );
    let record = service.moderation_case(emergency).unwrap();
    assert_eq!(record.reporter, ELINA);
    assert_eq!(record.subject, Some(FARID));
    assert_eq!(record.reason, ReportReason::Emergency);
    service.begin_review(help).unwrap();
    assert_eq!(
        service.decide(help, Decision::Warning),
        Err(Error::InvalidCaseTransition)
    );
    service.decide(help, Decision::NoAction).unwrap();
}
