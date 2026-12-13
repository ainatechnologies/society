#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Motive {
    Employment {
        seeking: bool,
        wage: crate::Money,
        aptitude: u8,
    },
    Friendship {
        sociability: u8,
        hours_since_contact: u64,
    },
    Education {
        curiosity: u8,
    },
    Civic {
        interest: u8,
        institutional_role: bool,
    },
    Relocation {
        stress: u8,
    },
    Opinion {
        interest: u8,
        significant: bool,
    },
}

impl Motive {
    pub(super) fn utility(self) -> i32 {
        match self {
            Self::Employment {
                seeking,
                wage,
                aptitude,
            } => {
                (if seeking { 90 } else { 48 })
                    + (wage / 100).clamp(0, 24) as i32
                    + i32::from(aptitude)
            }
            Self::Friendship {
                sociability,
                hours_since_contact,
            } => 22 + i32::from(sociability) / 3 + hours_since_contact.min(48) as i32 / 2,
            Self::Education { curiosity } => 48 + i32::from(curiosity) / 3,
            Self::Civic {
                interest,
                institutional_role,
            } => 15 + i32::from(interest) / 3 + i32::from(institutional_role) * 15,
            Self::Relocation { stress } => 46 + i32::from(stress) / 4,
            Self::Opinion {
                interest,
                significant,
            } => 42 + i32::from(interest) / 3 + i32::from(significant) * 12,
        }
    }
}

pub(super) fn rank<T>(choices: Vec<(Motive, T)>, mut randomness: impl FnMut() -> i32) -> Vec<T> {
    let mut scored: Vec<_> = choices
        .into_iter()
        .map(|(motive, action)| (motive.utility() + randomness().clamp(0, 8), action))
        .collect();
    scored.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    scored.into_iter().map(|(_, action)| action).collect()
}

#[cfg(test)]
mod tests {
    use super::{rank, Motive};

    #[test]
    fn unemployment_outweighs_training_even_with_noise() {
        let choices = vec![
            (Motive::Education { curiosity: 100 }, "study"),
            (
                Motive::Employment {
                    seeking: true,
                    wage: 0,
                    aptitude: 0,
                },
                "find a job",
            ),
        ];
        let mut draws = [8, 0].into_iter();
        assert_eq!(
            rank(choices, || draws.next().unwrap()),
            ["find a job", "study"]
        );
    }
}
