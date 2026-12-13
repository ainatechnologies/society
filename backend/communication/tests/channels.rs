use society_communication::{
    AgeBand, Channel, CharacterId, Communication, Error, Position, Presentation, Rating, Role,
};

const ADA: CharacterId = CharacterId(1);
const BASHIR: CharacterId = CharacterId(2);
const CYRA: CharacterId = CharacterId(3);
const DARA: CharacterId = CharacterId(4);

fn registry() -> Communication {
    let mut service = Communication::default();
    for (id, name, age, role) in [
        (ADA, "Ada Navid", AgeBand::Adult, Role::Resident),
        (BASHIR, "Bashir Noor", AgeBand::Adult, Role::Press),
        (CYRA, "Cyra Mehr", AgeBand::Minor, Role::Resident),
        (DARA, "Dara Shir", AgeBand::Adult, Role::Official),
    ] {
        service.register(id, name, age, role).unwrap();
    }
    service
}

#[test]
fn local_channels_check_range_venue_and_authoritative_character() {
    let mut service = registry();
    for (id, venue, x_meters, y_meters) in [
        (ADA, 1, 0, 0),
        (BASHIR, 1, 12, 16),
        (CYRA, 2, 0, 0),
        (DARA, 1, 20, 1),
    ] {
        service
            .set_position(
                id,
                Some(Position {
                    venue,
                    x_meters,
                    y_meters,
                }),
            )
            .unwrap();
    }
    let speech = service
        .send(ADA, Channel::ProximityVoice, Rating::General, "Welcome!")
        .unwrap();
    assert_eq!(speech.deliveries.len(), 1);
    let delivery = &speech.deliveries[0];
    assert_eq!(delivery.recipient, BASHIR);
    assert_eq!(delivery.message.presentation, Presentation::Transcript);
    assert_eq!(delivery.message.from.character, ADA);
    assert_eq!(delivery.message.from.name, "Ada Navid");
    assert_eq!(delivery.message.from.role, Role::Resident);
    assert_eq!(
        service.send(
            ADA,
            Channel::FaceToFaceText(BASHIR),
            Rating::General,
            "Welcome!"
        ),
        Err(Error::NotAvailable)
    );
    service
        .set_position(
            BASHIR,
            Some(Position {
                venue: 1,
                x_meters: 3,
                y_meters: 0,
            }),
        )
        .unwrap();
    let text = service
        .send(ADA, Channel::FaceToFaceText(BASHIR), Rating::General, "Hi")
        .unwrap();
    assert_eq!(text.deliveries[0].message.presentation, Presentation::Text);
}

#[test]
fn direct_channels_redact_contacts_without_changing_ordinary_text() {
    let mut service = registry();
    for channel in [
        Channel::MessagingApp(BASHIR),
        Channel::ProfessionalEmail(BASHIR),
    ] {
        let result = service
            .send(
                ADA,
                channel,
                Rating::General,
                "Find me: ada@example.test, +1 (555) 010-1234, https://example.test/path, @ada, www.example.test or example.org/map",
            )
            .unwrap();
        assert!(result.contact_redacted);
        assert_eq!(result.deliveries.len(), 1);
        assert_eq!(result.deliveries[0].recipient, BASHIR);
        assert_eq!(
            result.deliveries[0].message.text,
            "Find me: [contact removed] [contact removed], [contact removed] [contact removed] [contact removed] or [contact removed]"
        );
    }
    let result = service
        .send(
            ADA,
            Channel::MessagingApp(BASHIR),
            Rating::General,
            "See you\nat 17:30, on bus 12.",
        )
        .unwrap();
    assert!(!result.contact_redacted);
    assert_eq!(
        result.deliveries[0].message.text,
        "See you\nat 17:30, on bus 12."
    );
}

#[test]
fn publications_have_authoritative_publishers_and_accessible_transcripts() {
    let mut service = registry();
    for (channel, presentation) in [
        (Channel::Newspaper, Presentation::Text),
        (Channel::Television, Presentation::Transcript),
        (Channel::Radio, Presentation::Transcript),
        (Channel::OfficialAnnouncement, Presentation::Text),
    ] {
        assert_eq!(
            service.send(ADA, channel, Rating::General, "News"),
            Err(Error::NotAvailable)
        );
        let publisher = if channel == Channel::OfficialAnnouncement {
            DARA
        } else {
            BASHIR
        };
        let entry = service
            .send(publisher, channel, Rating::General, "News")
            .unwrap();
        assert_eq!(entry.deliveries.len(), 3);
        assert!(entry.deliveries.iter().all(|delivery| {
            delivery.message.presentation == presentation
                && delivery.message.from.character == publisher
                && delivery.recipient != publisher
        }));
        assert_eq!(
            service.send(publisher, channel, Rating::General, "   "),
            Err(Error::InvalidText)
        );
    }
}

#[test]
fn ratings_apply_both_ways_and_social_posts_are_not_global_chat() {
    let mut service = registry();
    assert_eq!(
        service.set_following(CYRA, ADA, true),
        Err(Error::NotAvailable)
    );
    assert_eq!(
        service.send(CYRA, Channel::SocialNetwork, Rating::General, "Hello"),
        Err(Error::NotAvailable)
    );
    assert_eq!(
        service.send(
            CYRA,
            Channel::MessagingApp(ADA),
            Rating::AdultsOnly,
            "Hello"
        ),
        Err(Error::NotAvailable)
    );
    assert_eq!(
        service.send(
            ADA,
            Channel::MessagingApp(CYRA),
            Rating::AdultsOnly,
            "Hello"
        ),
        Err(Error::NotAvailable)
    );
    let article = service
        .send(BASHIR, Channel::Newspaper, Rating::AdultsOnly, "Article")
        .unwrap();
    assert_eq!(
        article
            .deliveries
            .iter()
            .map(|d| d.recipient)
            .collect::<Vec<_>>(),
        vec![ADA, DARA]
    );

    service.set_following(BASHIR, ADA, true).unwrap();
    let post = service
        .send(ADA, Channel::SocialNetwork, Rating::General, "Hello")
        .unwrap();
    assert_eq!(
        post.deliveries
            .iter()
            .map(|d| d.recipient)
            .collect::<Vec<_>>(),
        vec![BASHIR]
    );
    service.set_blocked(BASHIR, ADA, true).unwrap();
    service.set_blocked(BASHIR, ADA, false).unwrap();
    let post = service
        .send(ADA, Channel::SocialNetwork, Rating::General, "Hello")
        .unwrap();
    assert!(post.deliveries.is_empty());
}

#[test]
fn character_name_registry_rejects_confusables_and_contact_syntax() {
    let mut service = registry();
    let other = CharacterId(5);
    for name in ["DARA-SHIR", "Dara Shri", "Bashir Noo", "ada-navId"] {
        assert_eq!(
            service.register(other, name, AgeBand::Adult, Role::Resident),
            Err(Error::ConfusableName)
        );
    }
    for name in ["Dara@example.test", "Dara Sh1r", "Dаra Shir"] {
        assert_eq!(
            service.register(other, name, AgeBand::Adult, Role::Resident),
            Err(Error::InvalidName)
        );
    }
    assert_eq!(
        service.register(ADA, "Another Person", AgeBand::Adult, Role::Official),
        Err(Error::CharacterAlreadyRegistered)
    );
}
