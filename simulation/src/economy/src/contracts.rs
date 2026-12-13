use crate::banking::{Borrower, Collateral};
use crate::business::{BusinessKind, FinancialStatement, Ownership};
use crate::ledger::LedgerError;
use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! id {
    ($name:ident, $repr:ty, $prefix:literal) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub $repr);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, concat!($prefix, "-{}"), self.0)
            }
        }
    };
}

id!(CitizenId, u32, "cit");
id!(HouseholdId, u32, "hh");
id!(BusinessId, u32, "biz");
id!(PropertyId, u32, "prop");
id!(AccountId, u32, "acct");
id!(EventId, u64, "evt");
id!(TxId, u64, "tx");

pub type Money = i64;
pub const HOURS_PER_DAY: u64 = 24;
pub const HOURS_PER_WEEK: u64 = 7 * HOURS_PER_DAY;
pub const HOURS_PER_MONTH: u64 = 30 * HOURS_PER_DAY;
pub const HOURS_PER_YEAR: u64 = 12 * HOURS_PER_MONTH;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Tick(pub u64);

impl Tick {
    pub fn hour(self) -> u64 {
        self.0 % HOURS_PER_DAY
    }

    pub fn is_workday(self) -> bool {
        self.0 / HOURS_PER_DAY % 7 != 6
    }
}

impl fmt::Display for Tick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Y{} M{:02} D{:02} {:02}:00",
            self.0 / HOURS_PER_YEAR + 1,
            self.0 / HOURS_PER_MONTH % 12 + 1,
            self.0 / HOURS_PER_DAY % 30 + 1,
            self.hour()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Issuer {
    Player { player_id: String },
    Ai,
    System,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Importance {
    Routine,
    Notable,
    Major,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    Participants(Vec<CitizenId>),
    Household(HouseholdId),
    Workplace(BusinessId),
    Public,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EventKind {
    Hired {
        citizen: CitizenId,
        business: BusinessId,
    },
    LaidOff {
        citizen: CitizenId,
        business: BusinessId,
    },
    Quit {
        citizen: CitizenId,
        business: BusinessId,
    },
    BusinessFounded {
        citizen: CitizenId,
        business: BusinessId,
    },
    BusinessClosed {
        business: BusinessId,
    },
    PayrollMissed {
        citizen: CitizenId,
        business: BusinessId,
    },
    RentArrears {
        household: HouseholdId,
    },
    Evicted {
        household: HouseholdId,
    },
    WentHungry {
        citizen: CitizenId,
    },
    TaxRateChanged {
        basis_points: u32,
    },
    Gift {
        from: CitizenId,
        to: CitizenId,
        amount: Money,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldEvent {
    pub id: EventId,
    pub tick: Tick,
    pub kind: EventKind,
    pub visibility: Visibility,
    pub importance: Importance,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum EconomyCommand {
    ApplyForJob {
        citizen: CitizenId,
        business: BusinessId,
    },
    QuitJob {
        citizen: CitizenId,
    },
    Hire {
        owner: CitizenId,
        business: BusinessId,
        applicant: CitizenId,
    },
    LayOff {
        owner: CitizenId,
        business: BusinessId,
        employee: CitizenId,
    },
    SetWage {
        owner: CitizenId,
        business: BusinessId,
        hourly_wage: Money,
    },
    SetPrice {
        owner: CitizenId,
        business: BusinessId,
        price: Money,
    },
    FoundBusiness {
        citizen: CitizenId,
        kind: BusinessKind,
        name: String,
    },
    BuyGroceries {
        citizen: CitizenId,
    },
    EatMeal {
        citizen: CitizenId,
    },
    WorkHour {
        citizen: CitizenId,
    },
    GiveMoney {
        from: CitizenId,
        to: CitizenId,
        amount: Money,
    },
    DepositSavings {
        citizen: CitizenId,
        amount: Money,
    },
    WithdrawSavings {
        citizen: CitizenId,
        amount: Money,
    },
    TakeLoan {
        citizen: CitizenId,
        borrower: Borrower,
        amount: Money,
        collateral: Option<Collateral>,
    },
    RepayLoan {
        citizen: CitizenId,
        loan: u32,
        amount: Money,
    },
    SetTaxRate {
        basis_points: u32,
    },
    SetPresence {
        citizen: CitizenId,
        online: bool,
    },
    SetDelegation {
        citizen: CitizenId,
        delegation: crate::citizen::Delegation,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandError {
    Unauthorized,
    UnknownCitizen,
    UnknownBusiness,
    UnknownLoan,
    InvalidAmount,
    InvalidName,
    InvalidTaxRate,
    NotEmployed,
    NotWorkingHours,
    AlreadyWorked,
    AlreadyEmployed,
    AlreadyApplied,
    NotAnApplicant,
    NoVacancy,
    NoPremises,
    BusinessClosed,
    NoGroceries,
    EmptyPantry,
    CreditDenied,
    InvalidCollateral,
    BankInResolution,
    Ledger(LedgerError),
}

impl From<LedgerError> for CommandError {
    fn from(value: LedgerError) -> Self {
        Self::Ledger(value)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Applied,
    BusinessFounded(BusinessId),
    LoanIssued(u32),
    Transferred(TxId),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EconomySummary {
    pub tick: Tick,
    pub population: usize,
    pub employed: usize,
    pub operating_businesses: usize,
    pub closed_businesses: usize,
    pub grocery_price: Option<Money>,
    pub cpi_basis_points: u64,
    pub inflation_basis_points: i128,
    pub gdp: i128,
    pub shortage_units: u64,
    pub money_entered: i128,
    pub money_left: i128,
    pub money_supply: i128,
    pub tax_rate_basis_points: u32,
    pub bank_in_resolution: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusinessView {
    pub id: BusinessId,
    pub name: String,
    pub kind: BusinessKind,
    pub ownership: Ownership,
    pub manager: CitizenId,
    pub premises: Option<PropertyId>,
    pub employees: Vec<CitizenId>,
    pub applicants: Vec<CitizenId>,
    pub hourly_wage: Money,
    pub price: Money,
    pub inventory: u32,
    pub open: bool,
    pub cash: Money,
    pub debt: i128,
    pub wage_arrears: i128,
    pub lease_arrears: i128,
    pub tax_arrears: i128,
    pub latest_statement: Option<FinancialStatement>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HouseholdEconomyView {
    pub id: HouseholdId,
    pub members: Vec<CitizenId>,
    pub checking: Money,
    pub savings: Money,
    pub debt: i128,
    pub pantry: u32,
    pub meals_eaten: u64,
    pub meals_missed: u64,
    pub property: Option<PropertyId>,
    pub owns_home: bool,
    pub rent_arrears: i128,
    pub bill_arrears: i128,
    pub evicted: bool,
    pub standard_of_living: u32,
}
