//! Name pools for the Republic of Daryastan (South Asian-inspired, fictional country).

use crate::citizens::Sex;
use crate::economy::BusinessKind;
use crate::ids::CitizenId;
use crate::world::World;
use rand::seq::SliceRandom;
use rand::Rng;

pub const FEMALE: &[&str] = &[
    "Ayesha", "Fatima", "Zainab", "Mehreen", "Sana", "Hina", "Rabia", "Nadia", "Saira", "Amna",
    "Kiran", "Farah", "Shazia", "Noor", "Iqra", "Maryam", "Rukhsana", "Samina", "Bushra", "Tahira",
    "Asma", "Lubna", "Parveen", "Nasreen", "Zoya", "Anum", "Mahnoor", "Sadia", "Uzma", "Rimsha",
    "Ghazala", "Shabnam",
];
pub const MALE: &[&str] = &[
    "Ali", "Hamza", "Bilal", "Usman", "Imran", "Kamran", "Faisal", "Tariq", "Asad", "Junaid",
    "Omar", "Saad", "Zubair", "Adeel", "Rizwan", "Waqar", "Shahid", "Naveed", "Arif", "Danish",
    "Farhan", "Haris", "Jawad", "Kashif", "Nadeem", "Qasim", "Rehan", "Salman", "Talha", "Yasir",
    "Zeeshan", "Babar",
];
pub const FAMILY: &[&str] = &[
    "Qureshi", "Siddiqui", "Malik", "Chaudhry", "Butt", "Mirza", "Sheikh", "Awan", "Rana",
    "Bhatti", "Khokhar", "Gill", "Hashmi", "Rizvi", "Abbasi", "Baig", "Durrani", "Farooqi",
    "Gilani", "Jafri", "Kazmi", "Lodhi", "Memon", "Niazi", "Paracha", "Rathore", "Soomro", "Tarar",
    "Usmani", "Warraich", "Zaidi", "Ansari", "Daryai", "Nahri",
];
pub const STREETS: &[&str] = &[
    "Purana Pul Road",
    "Chowk Bazaar",
    "Kacha Mohalla",
    "Nahr Kinara",
    "Masjid Gali",
    "Railway Colony",
    "Sabzi Mandi Lane",
    "Darzi Gali",
    "Chai Wali Gali",
    "Shahi Bagh",
    "Pul Paar",
    "Ghanta Ghar Road",
];

pub fn given_name(rng: &mut impl Rng, sex: Sex) -> String {
    let pool = if sex == Sex::Female { FEMALE } else { MALE };
    pool.choose(rng).unwrap().to_string()
}

pub fn family_name(rng: &mut impl Rng) -> String {
    FAMILY.choose(rng).unwrap().to_string()
}

pub fn address(rng: &mut impl Rng, n: usize) -> String {
    format!("{} {}, {}", n, STREETS.choose(rng).unwrap(), "Purana Pul")
}

pub fn business_name(w: &mut World, owner: CitizenId, kind: BusinessKind) -> String {
    let c = &w.citizens[owner.idx()];
    let (given, family) = (c.given_name.clone(), c.family_name.clone());
    let variant = w.rng.gen_range(0..3);
    match (kind, variant) {
        (BusinessKind::Farm, 0) => format!("{family} Farms"),
        (BusinessKind::Farm, 1) => format!("{given}'s Fields"),
        (BusinessKind::Farm, _) => format!("Nahr Kinara Farm ({family})"),
        (BusinessKind::Grocer, 0) => format!("{family} Kiryana Store"),
        (BusinessKind::Grocer, 1) => format!("{given} General Store"),
        (BusinessKind::Grocer, _) => format!("{family} & Sons Provisions"),
        (BusinessKind::Cafe, 0) => format!("{given} Chai Khana"),
        (BusinessKind::Cafe, 1) => format!("{family} Tea House"),
        (BusinessKind::Cafe, _) => format!("Pul Paar Cafe ({given})"),
        (BusinessKind::Workshop, 0) => format!("{family} Karkhana"),
        (BusinessKind::Workshop, 1) => format!("{given} Metal & Wood Works"),
        (BusinessKind::Workshop, _) => format!("{family} Crafts"),
        (BusinessKind::MunicipalOffice, _) => "Purana Pul Municipal Office".to_string(),
        (BusinessKind::School, _) => "Government School Purana Pul".to_string(),
    }
}
