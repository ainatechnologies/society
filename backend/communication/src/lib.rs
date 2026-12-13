#![forbid(unsafe_code)]

mod privacy;
mod safety;

pub use safety::{CaseId, CaseStatus, Decision, ModerationCase, ReportReason};

use std::collections::{BTreeMap, BTreeSet, VecDeque};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct CharacterId(pub u32);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AgeBand {
    Minor,
    Adult,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Role {
    Resident,
    Press,
    Official,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Identity {
    pub character: CharacterId,
    pub name: String,
    pub role: Role,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    pub venue: u64,
    pub x_meters: i32,
    pub y_meters: i32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Channel {
    ProximityVoice,
    FaceToFaceText(CharacterId),
    Telephone(CharacterId),
    MessagingApp(CharacterId),
    ProfessionalEmail(CharacterId),
    Newspaper,
    Television,
    Radio,
    SocialNetwork,
    OfficialAnnouncement,
}

impl Channel {
    fn recipient(self) -> Option<CharacterId> {
        match self {
            Self::FaceToFaceText(id)
            | Self::Telephone(id)
            | Self::MessagingApp(id)
            | Self::ProfessionalEmail(id) => Some(id),
            _ => None,
        }
    }

    fn radius(self) -> Option<u32> {
        match self {
            Self::ProximityVoice => Some(20),
            Self::FaceToFaceText(_) => Some(3),
            _ => None,
        }
    }

    fn media(self) -> bool {
        matches!(
            self,
            Self::ProximityVoice | Self::Telephone(_) | Self::Television | Self::Radio
        )
    }

    fn allows_publisher(self, role: Role) -> bool {
        match self {
            Self::Newspaper | Self::Television | Self::Radio => role == Role::Press,
            Self::OfficialAnnouncement => role == Role::Official,
            _ => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Rating {
    General,
    AdultsOnly,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Presentation {
    Text,
    Transcript,
}

/// One dispatch per recipient; the transport should send only `message` to `recipient`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Delivery {
    pub recipient: CharacterId,
    pub message: Message,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Message {
    pub from: Identity,
    pub channel: Channel,
    pub text: String,
    pub presentation: Presentation,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SendOutcome {
    pub deliveries: Vec<Delivery>,
    pub contact_redacted: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    UnknownCharacter,
    CharacterAlreadyRegistered,
    InvalidName,
    ConfusableName,
    InvalidText,
    NotAvailable,
    RateLimited,
    InvalidClock,
    NoConsentRequest,
    UnknownCase,
    InvalidCaseTransition,
}

struct Character {
    identity: Identity,
    name_key: String,
    age: AgeBand,
    position: Option<Position>,
}

/// In-memory authority. Only trusted server code may call these methods.
#[derive(Default)]
pub struct Communication {
    characters: BTreeMap<CharacterId, Character>,
    blocks: BTreeSet<(CharacterId, CharacterId)>,
    mutes: BTreeSet<(CharacterId, CharacterId)>,
    follows: BTreeSet<(CharacterId, CharacterId)>,
    consents: BTreeMap<(CharacterId, CharacterId, Interaction), safety::Consent>,
    cases: BTreeMap<CaseId, ModerationCase>,
    next_case: u64,
    tick: u64,
    sent: BTreeMap<CharacterId, VecDeque<u64>>,
}

const MESSAGE_LIMIT: usize = 4_096;
const RATE_WINDOW: u64 = 10;
const RATE_LIMIT: usize = 5;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Interaction {
    Telephone,
    Interpersonal,
}

impl Communication {
    /// Age and role come from authoritative server state, not the player's message.
    pub fn register(
        &mut self,
        id: CharacterId,
        name: &str,
        age: AgeBand,
        role: Role,
    ) -> Result<(), Error> {
        if self.characters.contains_key(&id) {
            return Err(Error::CharacterAlreadyRegistered);
        }
        let name = name.trim();
        if !(3..=48).contains(&name.len())
            || !name.starts_with(|c: char| c.is_ascii_alphabetic())
            || !name.ends_with(|c: char| c.is_ascii_alphabetic())
            || !name
                .bytes()
                .all(|c| c.is_ascii_alphabetic() || matches!(c, b' ' | b'-' | b'\''))
        {
            return Err(Error::InvalidName);
        }
        let name_key = privacy::name_key(name);
        if name_key.len() < 3 {
            return Err(Error::InvalidName);
        }
        if self.characters.values().any(|other| {
            name_key == other.name_key
                || ((role != Role::Resident || other.identity.role != Role::Resident)
                    && privacy::similar_name(&name_key, &other.name_key))
        }) {
            return Err(Error::ConfusableName);
        }
        self.characters.insert(
            id,
            Character {
                identity: Identity {
                    character: id,
                    name: name.to_owned(),
                    role,
                },
                name_key,
                age,
                position: None,
            },
        );
        Ok(())
    }

    pub fn set_position(
        &mut self,
        id: CharacterId,
        position: Option<Position>,
    ) -> Result<(), Error> {
        self.characters
            .get_mut(&id)
            .ok_or(Error::UnknownCharacter)?
            .position = position;
        Ok(())
    }

    pub fn advance_to(&mut self, tick: u64) -> Result<(), Error> {
        if tick < self.tick {
            return Err(Error::InvalidClock);
        }
        self.tick = tick;
        Ok(())
    }

    pub fn set_following(
        &mut self,
        follower: CharacterId,
        publisher: CharacterId,
        following: bool,
    ) -> Result<(), Error> {
        self.validate_pair(follower, publisher)?;
        if following {
            if !age_allows(
                self.character(follower)?.age,
                Channel::SocialNetwork,
                Rating::General,
            ) || !age_allows(
                self.character(publisher)?.age,
                Channel::SocialNetwork,
                Rating::General,
            ) || self.blocked(follower, publisher)
            {
                return Err(Error::NotAvailable);
            }
            self.follows.insert((follower, publisher));
        } else {
            self.follows.remove(&(follower, publisher));
        }
        Ok(())
    }

    /// For media channels `text` is a transcript, never a recording or external media URL.
    /// `rating` is assigned by server policy, not accepted directly from a player.
    pub fn send(
        &mut self,
        from: CharacterId,
        channel: Channel,
        rating: Rating,
        text: &str,
    ) -> Result<SendOutcome, Error> {
        let sender = self.character(from)?;
        if self.restricted(from)
            || !channel.allows_publisher(sender.identity.role)
            || !age_allows(sender.age, channel, rating)
        {
            return Err(Error::NotAvailable);
        }
        if let Channel::Telephone(to) = channel {
            if !self.has_consent(from, to, Interaction::Telephone) {
                return Err(Error::NotAvailable);
            }
        }
        if text.trim().is_empty() || text.len() > MESSAGE_LIMIT {
            return Err(Error::InvalidText);
        }
        let recipient_available = |to, recipient: &Character| {
            from != to
                && !self.blocked(from, to)
                && !self.mutes.contains(&(to, from))
                && age_allows(recipient.age, channel, rating)
                && (channel != Channel::SocialNetwork || self.follows.contains(&(to, from)))
                && match channel.radius() {
                    Some(radius) => within_range(sender.position, recipient.position, radius),
                    None => true,
                }
        };
        let recipients: Vec<_> = if let Some(to) = channel.recipient() {
            match self.characters.get(&to) {
                Some(recipient) if recipient_available(to, recipient) => vec![to],
                _ => return Err(Error::NotAvailable),
            }
        } else {
            self.characters
                .iter()
                .filter_map(|(&to, recipient)| recipient_available(to, recipient).then_some(to))
                .collect()
        };
        let from_identity = sender.identity.clone();
        let recent = self.sent.entry(from).or_default();
        recent.retain(|&tick| self.tick - tick < RATE_WINDOW);
        if recent.len() >= RATE_LIMIT {
            return Err(Error::RateLimited);
        }
        recent.push_back(self.tick);
        let (text, contact_redacted) = privacy::redact(text);
        let message = Message {
            from: from_identity,
            channel,
            text,
            presentation: if channel.media() {
                Presentation::Transcript
            } else {
                Presentation::Text
            },
        };
        Ok(SendOutcome {
            contact_redacted,
            deliveries: recipients
                .into_iter()
                .map(|recipient| Delivery {
                    recipient,
                    message: message.clone(),
                })
                .collect(),
        })
    }

    fn character(&self, id: CharacterId) -> Result<&Character, Error> {
        self.characters.get(&id).ok_or(Error::UnknownCharacter)
    }
}

fn age_allows(age: AgeBand, channel: Channel, rating: Rating) -> bool {
    age == AgeBand::Adult || (rating == Rating::General && channel != Channel::SocialNetwork)
}

fn within_range(from: Option<Position>, to: Option<Position>, radius: u32) -> bool {
    let (Some(from), Some(to)) = (from, to) else {
        return false;
    };
    let dx = from.x_meters.abs_diff(to.x_meters);
    let dy = from.y_meters.abs_diff(to.y_meters);
    from.venue == to.venue && dx <= radius && dy <= radius && dx * dx + dy * dy <= radius * radius
}
