use crate::banking::{credit_score, Bank, Borrower, Collateral, Loan, Resolution};
use crate::business::{Business, BusinessKind, FinancialStatement, SEED_FIRMS};
use crate::citizen::{Citizen, Controller, Household, Property, PropertyUse};
use crate::contracts::*;
use crate::ledger::{Ledger, LedgerError, TxReason, BANK, EXTERNAL, MUNICIPALITY};
use crate::market::{adjust, Market, MarketConditions, BASIS_POINTS};
use rand::{Rng, SeedableRng};
use rand_chacha::ChaCha8Rng;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

const STARTUP: Money = 45_000;
const MAX_WAGE: Money = 50_000;
const MAX_PRICE: Money = 1_000_000;
const GROCERY_BASKET: u32 = 3;
const HOUSEHOLD_BILLS: Money = 1_500;
const WEEKLY_BENEFIT: Money = 1_400;

#[derive(Serialize)]
pub struct EconomyWorld {
    tick: Tick,
    rng: ChaCha8Rng,
    ledger: Ledger,
    citizens: Vec<Citizen>,
    households: Vec<Household>,
    businesses: Vec<Business>,
    properties: Vec<Property>,
    events: Vec<WorldEvent>,
    bank: Bank,
    market: Market,
    tax_basis_points: u32,
    accounting_cursor: usize,
}

impl EconomyWorld {
    pub fn seed_nahrabad(seed: u64) -> Self {
        Self::seed_with_population(seed, 40)
    }

    pub fn seed_with_population(seed: u64, population: u32) -> Self {
        let mut world = Self {
            tick: Tick(0),
            rng: ChaCha8Rng::seed_from_u64(seed),
            ledger: Ledger::default(),
            citizens: Vec::new(),
            households: Vec::new(),
            businesses: Vec::new(),
            properties: Vec::new(),
            events: Vec::new(),
            bank: Bank::default(),
            market: Market::default(),
            tax_basis_points: 850,
            accounting_cursor: 0,
        };
        world
            .post(EXTERNAL, MUNICIPALITY, 2_000_000, TxReason::OpeningBalance)
            .expect("seed treasury");
        for index in 0..population {
            let account = world
                .add_resident(Issuer::System, Controller::Ai, 40_000)
                .expect("seed resident");
            if index % 8 == 0 {
                let h = &mut world.households[account.0 as usize];
                h.owns_home = true;
                let property =
                    &mut world.properties[h.property.expect("seed residence").0 as usize];
                property.owner = h.account;
                property.tenant = None;
            }
        }
        for (index, firm) in SEED_FIRMS.iter().enumerate() {
            if population == 0 {
                break;
            }
            let account = if firm.kind == BusinessKind::FinancialInstitution {
                BANK
            } else {
                world.ledger.open_account().expect("seed business account")
            };
            let manager = CitizenId(index as u32 % population);
            let mut business = Business::new(firm.name.to_owned(), firm.kind, manager, account);
            business.ownership = firm.ownership;
            business.premises = Some(world.add_property(
                PropertyUse::Commercial,
                firm.district,
                Some(account),
                4_500,
            ));
            business.inventory = if firm.kind.sells_groceries() { 120 } else { 8 };
            business.hourly_wage += world.rng.gen_range(0..70);
            world
                .post(EXTERNAL, account, 160_000, TxReason::OpeningBalance)
                .expect("seed business cash");
            world.businesses.push(business);
            let business = BusinessId(index as u32);
            for employee in [index as u32, index as u32 + 10, index as u32 + 20] {
                if employee < population {
                    world
                        .hire(business, CitizenId(employee))
                        .expect("seed hire");
                }
            }
        }
        for _ in 0..8 {
            world.add_property(PropertyUse::Commercial, "district_reedwall", None, 4_500);
        }
        world
    }

    fn add_property(
        &mut self,
        usage: PropertyUse,
        district: &'static str,
        tenant: Option<AccountId>,
        monthly_rent: Money,
    ) -> PropertyId {
        let id = PropertyId(
            self.properties
                .len()
                .try_into()
                .expect("property id exhausted"),
        );
        self.properties.push(Property {
            usage,
            district,
            owner: MUNICIPALITY,
            tenant,
            monthly_rent,
        });
        id
    }

    pub fn add_resident(
        &mut self,
        issuer: Issuer,
        controller: Controller,
        starting_cash: Money,
    ) -> Result<CitizenId, CommandError> {
        Self::require_system(issuer)?;
        if starting_cash < 0 {
            return Err(CommandError::InvalidAmount);
        }
        let id = CitizenId(
            self.citizens
                .len()
                .try_into()
                .map_err(|_| LedgerError::Overflow)?,
        );
        let household = HouseholdId(
            self.households
                .len()
                .try_into()
                .map_err(|_| LedgerError::Overflow)?,
        );
        let account = self.next_funded_account(starting_cash)?;
        let property = self.add_property(
            PropertyUse::Residential,
            "district_reedwall",
            Some(account),
            6_000,
        );
        self.households.push(Household {
            members: vec![id],
            account,
            pantry: 3,
            meals_eaten: 0,
            meals_missed: 0,
            property: Some(property),
            owns_home: false,
            rent_arrears: 0,
            bill_arrears: 0,
            missed_rent: 0,
            evicted: false,
        });
        self.citizens.push(Citizen {
            controller,
            household,
            employer: None,
            last_meal: None,
            last_work: None,
        });
        Ok(id)
    }

    fn next_funded_account(&mut self, amount: Money) -> Result<AccountId, LedgerError> {
        if amount > 0 {
            self.ledger
                .balance(EXTERNAL)
                .expect("External account")
                .checked_sub(amount)
                .ok_or(LedgerError::Overflow)?;
        }
        let account = self.ledger.open_account()?;
        if amount > 0 {
            self.post(EXTERNAL, account, amount, TxReason::OpeningBalance)
                .expect("prevalidated opening transfer");
        }
        Ok(account)
    }

    pub fn set_market_conditions(
        &mut self,
        issuer: Issuer,
        conditions: MarketConditions,
    ) -> Result<(), CommandError> {
        Self::require_system(issuer)?;
        if conditions.trade_demand_basis_points > 2 * BASIS_POINTS
            || conditions.resource_supply_basis_points > 2 * BASIS_POINTS
        {
            return Err(CommandError::InvalidAmount);
        }
        self.market.conditions = conditions;
        Ok(())
    }

    pub fn import_municipal_funds(
        &mut self,
        issuer: Issuer,
        amount: Money,
    ) -> Result<TxId, CommandError> {
        Self::require_system(issuer)?;
        Ok(self.post(EXTERNAL, MUNICIPALITY, amount, TxReason::MunicipalTransfer)?)
    }

    pub fn ledger(&self) -> &Ledger {
        &self.ledger
    }
    pub fn events(&self) -> &[WorldEvent] {
        &self.events
    }
    pub fn loans(&self) -> &[Loan] {
        &self.bank.loans
    }
    pub fn resolution(&self) -> Option<&Resolution> {
        self.bank.resolution.as_ref()
    }
    pub fn tick(&self) -> Tick {
        self.tick
    }

    pub fn summary(&self) -> EconomySummary {
        let (money_entered, money_left) = self.ledger.external_flows();
        let operating_businesses = self.businesses.iter().filter(|b| b.open).count();
        EconomySummary {
            tick: self.tick,
            population: self.citizens.len(),
            employed: self
                .citizens
                .iter()
                .filter(|c| c.employer.is_some())
                .count(),
            operating_businesses,
            closed_businesses: self.businesses.len() - operating_businesses,
            grocery_price: self.grocery_price(),
            cpi_basis_points: self.market.cpi,
            inflation_basis_points: self.market.inflation,
            gdp: self.market.gdp,
            shortage_units: self.market.shortages,
            money_entered,
            money_left,
            money_supply: money_entered - money_left,
            tax_rate_basis_points: self.tax_basis_points,
            bank_in_resolution: self.bank.resolution.is_some(),
        }
    }

    pub fn business_view(&self, id: BusinessId) -> Option<BusinessView> {
        let b = self.businesses.get(id.0 as usize)?;
        Some(BusinessView {
            id,
            name: b.name.clone(),
            kind: b.kind,
            ownership: b.ownership,
            manager: b.manager,
            premises: b.premises,
            employees: b.employees.iter().copied().collect(),
            applicants: b.applicants.iter().copied().collect(),
            hourly_wage: b.hourly_wage,
            price: b.price,
            inventory: b.inventory,
            open: b.open,
            cash: self.cash(b.account),
            debt: self.bank.debt(Borrower::Business(id)),
            wage_arrears: b.wages_due.values().sum(),
            lease_arrears: b.lease_arrears,
            tax_arrears: b.tax_arrears,
            latest_statement: b.statements.last().cloned(),
        })
    }

    pub fn financial_statements(&self, id: BusinessId) -> Option<&[FinancialStatement]> {
        Some(&self.businesses.get(id.0 as usize)?.statements)
    }

    pub fn household_view(&self, id: HouseholdId) -> Option<HouseholdEconomyView> {
        let h = self.households.get(id.0 as usize)?;
        let checking = self.cash(h.account);
        let savings = self.bank.savings(id);
        Some(HouseholdEconomyView {
            id,
            members: h.members.clone(),
            checking,
            savings,
            debt: self.bank.debt(Borrower::Household(id)),
            pantry: h.pantry,
            meals_eaten: h.meals_eaten,
            meals_missed: h.meals_missed,
            property: h.property,
            owns_home: h.owns_home,
            rent_arrears: h.rent_arrears,
            bill_arrears: h.bill_arrears,
            evicted: h.evicted,
            standard_of_living: h.living_index(checking, savings),
        })
    }

    pub fn state_hash(&self) -> u64 {
        let canonical = serde_json::to_vec(self).expect("serializable economy state");
        canonical.iter().fold(0xcbf29ce484222325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
        })
    }

    fn post(
        &mut self,
        from: AccountId,
        to: AccountId,
        amount: Money,
        reason: TxReason,
    ) -> Result<TxId, LedgerError> {
        self.ledger
            .transfer(self.tick, from, to, amount, reason, None)
    }

    fn cash(&self, account: AccountId) -> Money {
        self.ledger.balance(account).expect("registered account")
    }

    fn emit(&mut self, kind: EventKind, visibility: Visibility, importance: Importance) {
        self.events.push(WorldEvent {
            id: EventId(self.events.len() as u64),
            tick: self.tick,
            kind,
            visibility,
            importance,
        });
    }

    fn require_system(issuer: Issuer) -> Result<(), CommandError> {
        if issuer == Issuer::System {
            Ok(())
        } else {
            Err(CommandError::Unauthorized)
        }
    }

    fn citizen(&self, id: CitizenId) -> Result<&Citizen, CommandError> {
        self.citizens
            .get(id.0 as usize)
            .ok_or(CommandError::UnknownCitizen)
    }

    fn authorize(&self, issuer: &Issuer, id: CitizenId) -> Result<(), CommandError> {
        match (issuer, &self.citizen(id)?.controller) {
            (Issuer::System, _) | (Issuer::Ai, Controller::Ai) => Ok(()),
            (
                Issuer::Player { player_id },
                Controller::Human {
                    player_id: owner, ..
                },
            ) if player_id == owner => Ok(()),
            _ => Err(CommandError::Unauthorized),
        }
    }

    fn business(&self, id: BusinessId) -> Result<&Business, CommandError> {
        self.businesses
            .get(id.0 as usize)
            .ok_or(CommandError::UnknownBusiness)
    }

    fn open_business(&self, id: BusinessId) -> Result<&Business, CommandError> {
        let b = self.business(id)?;
        if b.open {
            Ok(b)
        } else {
            Err(CommandError::BusinessClosed)
        }
    }

    fn authorize_owner(
        &self,
        issuer: &Issuer,
        owner: CitizenId,
        id: BusinessId,
    ) -> Result<(), CommandError> {
        self.authorize(issuer, owner)?;
        if self.business(id)?.manager == owner {
            Ok(())
        } else {
            Err(CommandError::Unauthorized)
        }
    }

    fn hire(&mut self, id: BusinessId, applicant: CitizenId) -> Result<(), CommandError> {
        if self.citizen(applicant)?.employer.is_some() {
            return Err(CommandError::AlreadyEmployed);
        }
        let b = self.open_business(id)?;
        if b.employees.len() >= b.capacity {
            return Err(CommandError::NoVacancy);
        }
        for business in &mut self.businesses {
            business.applicants.remove(&applicant);
        }
        self.businesses[id.0 as usize].employees.insert(applicant);
        self.citizens[applicant.0 as usize].employer = Some(id);
        self.emit(
            EventKind::Hired {
                citizen: applicant,
                business: id,
            },
            Visibility::Workplace(id),
            Importance::Routine,
        );
        Ok(())
    }

    fn end_employment(&mut self, business: BusinessId, citizen: CitizenId, quit: bool) {
        self.businesses[business.0 as usize]
            .employees
            .remove(&citizen);
        self.citizens[citizen.0 as usize].employer = None;
        let kind = if quit {
            EventKind::Quit { citizen, business }
        } else {
            EventKind::LaidOff { citizen, business }
        };
        self.emit(kind, Visibility::Workplace(business), Importance::Notable);
    }

    pub fn apply_command(
        &mut self,
        issuer: Issuer,
        command: EconomyCommand,
    ) -> Result<Outcome, CommandError> {
        use EconomyCommand::*;
        match command {
            ApplyForJob { citizen, business } => {
                self.authorize(&issuer, citizen)?;
                if self.citizen(citizen)?.employer.is_some() {
                    return Err(CommandError::AlreadyEmployed);
                }
                if self.open_business(business)?.applicants.contains(&citizen) {
                    return Err(CommandError::AlreadyApplied);
                }
                self.businesses[business.0 as usize]
                    .applicants
                    .insert(citizen);
            }
            QuitJob { citizen } => {
                self.authorize(&issuer, citizen)?;
                let business = self
                    .citizen(citizen)?
                    .employer
                    .ok_or(CommandError::NotEmployed)?;
                self.end_employment(business, citizen, true);
            }
            Hire {
                owner,
                business,
                applicant,
            } => {
                self.authorize_owner(&issuer, owner, business)?;
                self.citizen(applicant)?;
                if !self
                    .open_business(business)?
                    .applicants
                    .contains(&applicant)
                {
                    return Err(CommandError::NotAnApplicant);
                }
                self.hire(business, applicant)?;
            }
            LayOff {
                owner,
                business,
                employee,
            } => {
                self.authorize_owner(&issuer, owner, business)?;
                if self.citizen(employee)?.employer != Some(business) {
                    return Err(CommandError::NotEmployed);
                }
                self.end_employment(business, employee, false);
            }
            SetWage {
                owner,
                business,
                hourly_wage,
            } => {
                self.authorize_owner(&issuer, owner, business)?;
                self.open_business(business)?;
                if !(1..=MAX_WAGE).contains(&hourly_wage) {
                    return Err(CommandError::InvalidAmount);
                }
                self.businesses[business.0 as usize].hourly_wage = hourly_wage;
            }
            SetPrice {
                owner,
                business,
                price,
            } => {
                self.authorize_owner(&issuer, owner, business)?;
                self.open_business(business)?;
                if !(1..=MAX_PRICE).contains(&price) {
                    return Err(CommandError::InvalidAmount);
                }
                self.businesses[business.0 as usize].price = price;
                self.refresh_cpi();
            }
            FoundBusiness {
                citizen,
                kind,
                name,
            } => {
                self.authorize(&issuer, citizen)?;
                return self
                    .found_business(citizen, kind, name)
                    .map(Outcome::BusinessFounded);
            }
            BuyGroceries { citizen } => {
                self.authorize(&issuer, citizen)?;
                return self.buy_groceries(citizen).map(Outcome::Transferred);
            }
            EatMeal { citizen } => {
                self.authorize(&issuer, citizen)?;
                self.eat_meal(citizen)?;
            }
            WorkHour { citizen } => {
                self.authorize(&issuer, citizen)?;
                self.work_hour(citizen)?;
            }
            GiveMoney { from, to, amount } => {
                self.authorize(&issuer, from)?;
                let source = self.households[self.citizen(from)?.household.0 as usize].account;
                let target = self.households[self.citizen(to)?.household.0 as usize].account;
                let tx = self.post(source, target, amount, TxReason::Gift)?;
                self.emit(
                    EventKind::Gift { from, to, amount },
                    Visibility::Participants(vec![from, to]),
                    Importance::Routine,
                );
                return Ok(Outcome::Transferred(tx));
            }
            DepositSavings { citizen, amount } | WithdrawSavings { citizen, amount } => {
                self.authorize(&issuer, citizen)?;
                return self
                    .move_savings(citizen, amount, matches!(command, DepositSavings { .. }))
                    .map(Outcome::Transferred);
            }
            TakeLoan {
                citizen,
                borrower,
                amount,
                collateral,
            } => {
                self.authorize(&issuer, citizen)?;
                return self
                    .take_loan(citizen, borrower, amount, collateral)
                    .map(Outcome::LoanIssued);
            }
            RepayLoan {
                citizen,
                loan,
                amount,
            } => {
                self.authorize(&issuer, citizen)?;
                let borrower = self
                    .bank
                    .loans
                    .get(loan as usize)
                    .ok_or(CommandError::UnknownLoan)?
                    .borrower;
                self.borrower_account(citizen, borrower)?;
                return self
                    .repay_loan(loan as usize, amount)
                    .map(Outcome::Transferred);
            }
            SetTaxRate { basis_points } => {
                Self::require_system(issuer)?;
                if basis_points > BASIS_POINTS {
                    return Err(CommandError::InvalidTaxRate);
                }
                self.tax_basis_points = basis_points;
                self.emit(
                    EventKind::TaxRateChanged { basis_points },
                    Visibility::Public,
                    Importance::Notable,
                );
            }
            SetPresence { citizen, online } => {
                self.authorize(&issuer, citizen)?;
                let Controller::Human {
                    online: current, ..
                } = &mut self.citizens[citizen.0 as usize].controller
                else {
                    return Err(CommandError::Unauthorized);
                };
                *current = online;
            }
            SetDelegation {
                citizen,
                delegation,
            } => {
                self.authorize(&issuer, citizen)?;
                let Controller::Human {
                    delegation: current,
                    ..
                } = &mut self.citizens[citizen.0 as usize].controller
                else {
                    return Err(CommandError::Unauthorized);
                };
                *current = delegation;
            }
        }
        Ok(Outcome::Applied)
    }

    fn found_business(
        &mut self,
        citizen: CitizenId,
        kind: BusinessKind,
        name: String,
    ) -> Result<BusinessId, CommandError> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err(CommandError::InvalidName);
        }
        let premises = self
            .properties
            .iter()
            .position(|p| p.usage == PropertyUse::Commercial && p.tenant.is_none())
            .ok_or(CommandError::NoPremises)?;
        let id = BusinessId(
            self.businesses
                .len()
                .try_into()
                .map_err(|_| LedgerError::Overflow)?,
        );
        let h = self.citizen(citizen)?.household;
        let account = self.households[h.0 as usize].account;
        let from_checking = self.cash(account).min(STARTUP);
        let from_savings = STARTUP - from_checking;
        if self.bank.savings(h) < from_savings {
            return Err(LedgerError::InsufficientFunds.into());
        }
        if from_savings > 0 && (self.bank.resolution.is_some() || self.cash(BANK) < from_savings) {
            return Err(CommandError::BankInResolution);
        }
        let new_account = self.ledger.open_account()?;
        if from_savings > 0 {
            self.post(BANK, new_account, from_savings, TxReason::BusinessCapital)
                .expect("validated founder savings");
            self.bank
                .savings
                .insert(h, self.bank.savings(h) - from_savings);
        }
        if from_checking > 0 {
            self.post(
                account,
                new_account,
                from_checking,
                TxReason::BusinessCapital,
            )
            .expect("validated founder cash");
        }
        self.properties[premises].tenant = Some(new_account);
        let mut business = Business::new(name.to_owned(), kind, citizen, new_account);
        business.premises = Some(PropertyId(premises as u32));
        self.businesses.push(business);
        self.emit(
            EventKind::BusinessFounded {
                citizen,
                business: id,
            },
            Visibility::Public,
            Importance::Notable,
        );
        Ok(id)
    }

    fn grocery_price(&self) -> Option<Money> {
        self.businesses
            .iter()
            .filter(|b| b.open && b.kind.sells_groceries())
            .map(|b| b.price)
            .min()
    }

    fn refresh_cpi(&mut self) {
        self.market.update_cpi(self.grocery_price());
    }

    fn buy_groceries(&mut self, citizen: CitizenId) -> Result<TxId, CommandError> {
        let household = self.citizen(citizen)?.household.0 as usize;
        let h = &self.households[household];
        let pantry = h
            .pantry
            .checked_add(GROCERY_BASKET)
            .ok_or(LedgerError::Overflow)?;
        let index = self
            .businesses
            .iter()
            .enumerate()
            .filter(|(_, b)| b.open && b.kind.sells_groceries() && b.inventory >= GROCERY_BASKET)
            .min_by_key(|(i, b)| (b.price, *i))
            .map(|(i, _)| i)
            .ok_or(CommandError::NoGroceries)?;
        let b = &self.businesses[index];
        let amount = b.price * Money::from(GROCERY_BASKET);
        let tx = self.post(h.account, b.account, amount, TxReason::GrocerySale)?;
        self.households[household].pantry = pantry;
        self.businesses[index].inventory -= GROCERY_BASKET;
        self.businesses[index].week_sales += u64::from(GROCERY_BASKET);
        self.market.gdp += i128::from(amount);
        Ok(tx)
    }

    fn eat_meal(&mut self, citizen: CitizenId) -> Result<(), CommandError> {
        let h = &mut self.households[self.citizens[citizen.0 as usize].household.0 as usize];
        if h.pantry == 0 {
            return Err(CommandError::EmptyPantry);
        }
        h.pantry -= 1;
        if !Self::ate_today(&self.citizens[citizen.0 as usize], self.tick) {
            h.meals_eaten = h.meals_eaten.saturating_add(1);
        }
        self.citizens[citizen.0 as usize].last_meal = Some(self.tick);
        Ok(())
    }

    fn ate_today(citizen: &Citizen, tick: Tick) -> bool {
        citizen
            .last_meal
            .is_some_and(|last| last.0 / HOURS_PER_DAY == tick.0 / HOURS_PER_DAY)
    }

    fn working_hour(&self) -> bool {
        self.tick.is_workday() && (8..16).contains(&self.tick.hour())
    }

    fn work_hour(&mut self, citizen: CitizenId) -> Result<(), CommandError> {
        if !self.working_hour() {
            return Err(CommandError::NotWorkingHours);
        }
        let c = &mut self.citizens[citizen.0 as usize];
        let employer = c.employer.ok_or(CommandError::NotEmployed)?;
        if c.last_work == Some(self.tick) {
            return Err(CommandError::AlreadyWorked);
        }
        let business = &mut self.businesses[employer.0 as usize];
        *business.wages_due.entry(citizen).or_default() += i128::from(business.hourly_wage);
        c.last_work = Some(self.tick);
        Ok(())
    }

    fn move_savings(
        &mut self,
        citizen: CitizenId,
        amount: Money,
        deposit: bool,
    ) -> Result<TxId, CommandError> {
        if amount <= 0 {
            return Err(CommandError::InvalidAmount);
        }
        if self.bank.resolution.is_some() {
            return Err(CommandError::BankInResolution);
        }
        if deposit
            && !self
                .businesses
                .iter()
                .any(|business| business.account == BANK && business.open)
        {
            return Err(CommandError::BusinessClosed);
        }
        let household = self.citizen(citizen)?.household;
        let account = self.households[household.0 as usize].account;
        let savings = self.bank.savings(household);
        let (from, to, next, reason) = if deposit {
            (
                account,
                BANK,
                savings.checked_add(amount).ok_or(LedgerError::Overflow)?,
                TxReason::Deposit,
            )
        } else {
            if savings < amount {
                return Err(LedgerError::InsufficientFunds.into());
            }
            (BANK, account, savings - amount, TxReason::Withdrawal)
        };
        let tx = self.post(from, to, amount, reason)?;
        self.bank.savings.insert(household, next);
        Ok(tx)
    }

    fn borrower_account(
        &self,
        citizen: CitizenId,
        borrower: Borrower,
    ) -> Result<AccountId, CommandError> {
        match borrower {
            Borrower::Household(h) if self.citizen(citizen)?.household == h => {
                Ok(self.households[h.0 as usize].account)
            }
            Borrower::Business(b)
                if self.business(b)?.manager == citizen && self.business(b)?.account != BANK =>
            {
                Ok(self.business(b)?.account)
            }
            _ => Err(CommandError::Unauthorized),
        }
    }

    fn account_for(&self, borrower: Borrower) -> AccountId {
        match borrower {
            Borrower::Household(h) => self.households[h.0 as usize].account,
            Borrower::Business(b) => self.businesses[b.0 as usize].account,
        }
    }

    fn take_loan(
        &mut self,
        citizen: CitizenId,
        borrower: Borrower,
        amount: Money,
        collateral: Option<Collateral>,
    ) -> Result<u32, CommandError> {
        if amount <= 0 {
            return Err(CommandError::InvalidAmount);
        }
        let account = self.borrower_account(citizen, borrower)?;
        if self.bank.resolution.is_some() {
            return Err(CommandError::BankInResolution);
        }
        let reliable_income = match borrower {
            Borrower::Household(h) => self.households[h.0 as usize]
                .members
                .iter()
                .any(|id| self.citizens[id.0 as usize].employer.is_some()),
            Borrower::Business(b) => !self.open_business(b)?.employees.is_empty(),
        };
        if let Some(asset) = collateral {
            let owned = match (borrower, asset) {
                (Borrower::Household(h), Collateral::Property(p)) => {
                    let household = &self.households[h.0 as usize];
                    household.owns_home && household.property == Some(p)
                }
                (Borrower::Business(b), Collateral::Equipment(owner)) => b == owner,
                _ => false,
            };
            if !owned
                || self
                    .bank
                    .loans
                    .iter()
                    .any(|l| l.collateral == Some(asset) && l.outstanding() > 0)
            {
                return Err(CommandError::InvalidCollateral);
            }
        }
        let score = credit_score(
            self.cash(account),
            self.bank.debt(borrower),
            reliable_income,
            collateral.is_some(),
        );
        let liquid_after_loan = i128::from(self.cash(BANK)) - i128::from(amount);
        if score < 55
            || i128::from(amount) > i128::from(score) * 1_000
            || liquid_after_loan < self.bank.claims() / 4
        {
            return Err(CommandError::CreditDenied);
        }
        let id = u32::try_from(self.bank.loans.len()).map_err(|_| LedgerError::Overflow)?;
        self.post(BANK, account, amount, TxReason::LoanDisbursement)?;
        self.bank.loans.push(Loan {
            id,
            borrower,
            principal: amount,
            accrued_interest: 0,
            annual_rate_basis_points: if collateral.is_some() { 800 } else { 1_200 },
            monthly_installment: (amount / 12).max(1),
            paid_this_month: 0,
            collateral,
            delinquent_months: 0,
        });
        Ok(id)
    }

    fn repay_loan(&mut self, index: usize, amount: Money) -> Result<TxId, CommandError> {
        let loan = &self.bank.loans[index];
        if amount <= 0 || i128::from(amount) > loan.outstanding() {
            return Err(CommandError::InvalidAmount);
        }
        let tx = self.post(
            self.account_for(loan.borrower),
            BANK,
            amount,
            TxReason::LoanRepayment,
        )?;
        let loan = &mut self.bank.loans[index];
        loan.apply_payment(amount);
        loan.paid_this_month = loan
            .paid_this_month
            .saturating_add(amount)
            .min(loan.monthly_installment);
        if loan.outstanding() == 0 {
            loan.delinquent_months = 0;
        }
        Ok(tx)
    }

    pub fn step_hour(&mut self) {
        if self.working_hour() {
            for index in 0..self.citizens.len() {
                if self.citizens[index].works() && self.citizens[index].employer.is_some() {
                    let _ = self.work_hour(CitizenId(index as u32));
                }
            }
        }
        if self.tick.hour() == 18 {
            self.essentials();
        }
        self.tick.0 = self.tick.0.checked_add(1).expect("economy clock exhausted");
        if self.tick.0 % HOURS_PER_DAY == 0 {
            self.close_day();
        }
        if self.tick.0 % HOURS_PER_WEEK == 0 {
            self.close_week();
        }
        if self.tick.0 % HOURS_PER_MONTH == 0 {
            self.close_month();
        }
    }

    pub fn run_ticks(&mut self, n: u64) {
        for _ in 0..n {
            self.step_hour();
        }
    }

    fn essentials(&mut self) {
        for index in 0..self.citizens.len() {
            let c = &self.citizens[index];
            if !c.delegates_essentials() || Self::ate_today(c, self.tick) {
                continue;
            }
            let citizen = CitizenId(index as u32);
            let h = c.household;
            if self.households[h.0 as usize].pantry == 0
                && self.buy_groceries(citizen) == Err(CommandError::NoGroceries)
            {
                self.market.shortages = self
                    .market
                    .shortages
                    .saturating_add(u64::from(GROCERY_BASKET));
                if let Some(b) = self
                    .businesses
                    .iter_mut()
                    .filter(|b| b.open && b.kind.sells_groceries())
                    .min_by_key(|b| b.price)
                {
                    b.week_unfilled += u64::from(GROCERY_BASKET);
                }
            }
            let _ = self.eat_meal(citizen);
        }
    }

    fn close_day(&mut self) {
        for index in 0..self.citizens.len() {
            let c = &self.citizens[index];
            if !Self::ate_today(c, Tick(self.tick.0 - 1)) {
                let h = &mut self.households[c.household.0 as usize];
                h.meals_missed = h.meals_missed.saturating_add(1);
                self.emit(
                    EventKind::WentHungry {
                        citizen: CitizenId(index as u32),
                    },
                    Visibility::Household(c.household),
                    Importance::Notable,
                );
            }
        }
        for index in 0..self.businesses.len() {
            if !self.businesses[index].open {
                continue;
            }
            let id = BusinessId(index as u32);
            self.restock_and_trade(index);
            let b = &self.businesses[index];
            if !matches!(
                self.citizens[b.manager.0 as usize].controller,
                Controller::Ai
            ) {
                continue;
            }
            if let Some(applicant) = b.applicants.first().copied() {
                let _ = self.hire(id, applicant);
            }
        }
    }

    fn restock_and_trade(&mut self, index: usize) {
        let b = &self.businesses[index];
        let groceries = b.kind.sells_groceries();
        let account = b.account;
        let active_workers = b.employees.len() as u32;
        let daily_supply = if groceries {
            24 + 12 * active_workers
        } else {
            2 + active_workers
        };
        let supply =
            daily_supply * self.market.conditions.resource_supply_basis_points / BASIS_POINTS;
        let capacity: u32 = if groceries { 180 } else { 22 };
        let unit_cost: Money = if groceries { 85 } else { 1_200 };
        let affordable = (self.cash(account) / unit_cost).min(i64::from(capacity)) as u32;
        let order = supply
            .min(capacity.saturating_sub(b.inventory))
            .min(affordable);
        if order > 0
            && self
                .post(
                    account,
                    EXTERNAL,
                    unit_cost * Money::from(order),
                    TxReason::Restocking,
                )
                .is_ok()
        {
            self.businesses[index].inventory += order;
        }
        let b = &self.businesses[index];
        let base_demand = if groceries { 15 } else { 2 };
        let jitter = self.rng.gen_range(0..=2_u32);
        let normal_price = if groceries { 240 } else { 7_000 };
        let demand = (base_demand + jitter) * self.market.conditions.trade_demand_basis_points
            / BASIS_POINTS;
        let demand = (Money::from(demand) * normal_price / b.price.max(normal_price / 2)) as u32;
        let available = if groceries {
            b.inventory
                .saturating_sub((self.households.len().min(120) as u32).div_ceil(GROCERY_BASKET))
        } else {
            b.inventory
        };
        let units = demand.min(available);
        let amount = Money::from(units) * b.price;
        if units > 0
            && self
                .post(EXTERNAL, account, amount, TxReason::ExternalTrade)
                .is_ok()
        {
            self.businesses[index].inventory -= units;
            self.businesses[index].week_sales += u64::from(units);
            self.market.gdp += i128::from(amount);
        }
        let shortage = u64::from(demand - units);
        self.businesses[index].week_unfilled += shortage;
        self.market.shortages = self.market.shortages.saturating_add(shortage);
    }

    fn settle(&mut self, from: AccountId, to: AccountId, due: i128, reason: TxReason) -> i128 {
        if from == BANK
            && self.bank.resolution.is_some()
            && reason != TxReason::ReserveResolution
            && !(reason == TxReason::Payroll && self.bank.claims() == 0)
        {
            return 0;
        }
        let headroom = if to == EXTERNAL {
            Money::MAX
        } else {
            Money::MAX - self.cash(to)
        };
        let amount = due.min(i128::from(self.cash(from).min(headroom))) as Money;
        if amount > 0 && self.post(from, to, amount, reason).is_ok() {
            i128::from(amount)
        } else {
            0
        }
    }

    fn payroll(&mut self, index: usize) {
        let id = BusinessId(index as u32);
        let account = self.businesses[index].account;
        let dues = std::mem::take(&mut self.businesses[index].wages_due);
        for (citizen, due) in dues {
            let h = self.citizens[citizen.0 as usize].household;
            let paid = self.settle(
                account,
                self.households[h.0 as usize].account,
                due,
                TxReason::Payroll,
            );
            if paid < due {
                self.businesses[index].wages_due.insert(citizen, due - paid);
                self.emit(
                    EventKind::PayrollMissed {
                        citizen,
                        business: id,
                    },
                    Visibility::Participants(vec![citizen, self.businesses[index].manager]),
                    Importance::Notable,
                );
            }
        }
    }

    fn close_week(&mut self) {
        for index in 0..self.businesses.len() {
            self.payroll(index);
            let b = &mut self.businesses[index];
            if !b.open {
                continue;
            }
            let delta = if b.week_unfilled > 0 {
                300
            } else if b.inventory > if b.kind.sells_groceries() { 90 } else { 12 } {
                -250
            } else {
                0
            };
            b.price = adjust(b.price, delta, 1, MAX_PRICE);
            let wage_delta = if b.employees.len() < b.capacity
                && b.week_unfilled > b.week_sales / 2
                && b.applicants.is_empty()
            {
                200
            } else if !b.wages_due.is_empty() || (b.week_sales == 0 && b.week_unfilled == 0) {
                -200
            } else {
                0
            };
            b.hourly_wage = adjust(b.hourly_wage, wage_delta, 1, MAX_WAGE);
            b.week_sales = 0;
            b.week_unfilled = 0;
        }
        for index in 0..self.households.len() {
            let h = &self.households[index];
            if h.members
                .iter()
                .all(|id| self.citizens[id.0 as usize].employer.is_none())
            {
                self.settle(
                    MUNICIPALITY,
                    h.account,
                    i128::from(WEEKLY_BENEFIT),
                    TxReason::Benefits,
                );
            }
        }
        self.refresh_cpi();
    }

    fn close_month(&mut self) {
        self.collect_household_costs();
        self.service_bank();
        for index in 0..self.businesses.len() {
            self.payroll(index);
        }
        let mut account_index = BTreeMap::new();
        let mut statements = vec![FinancialStatement::default(); self.businesses.len()];
        for (i, b) in self.businesses.iter().enumerate() {
            account_index.insert(b.account, i);
        }
        for tx in &self.ledger.transactions()[self.accounting_cursor..] {
            let value = i128::from(tx.amount);
            if let Some(&i) = account_index.get(&tx.to) {
                if matches!(tx.reason, TxReason::ExternalTrade | TxReason::GrocerySale) {
                    statements[i].revenue += value;
                }
            }
            if let Some(&i) = account_index.get(&tx.from) {
                match tx.reason {
                    TxReason::Restocking => statements[i].supplies += value,
                    TxReason::Payroll => statements[i].payroll += value,
                    _ => {}
                }
            }
        }
        for (i, mut statement) in statements.into_iter().enumerate() {
            let (account, premises, prior_tax) = {
                let b = &self.businesses[i];
                (b.account, b.premises, b.tax_arrears)
            };
            if let Some(p) = premises {
                let (owner, rent) = (
                    self.properties[p.0 as usize].owner,
                    self.properties[p.0 as usize].monthly_rent,
                );
                let due = self.businesses[i].lease_arrears + i128::from(rent);
                statement.rent = self.settle(account, owner, due, TxReason::Rent);
                self.businesses[i].lease_arrears = due - statement.rent;
            } else if self.businesses[i].lease_arrears > 0 {
                let due = self.businesses[i].lease_arrears;
                statement.rent = self.settle(account, MUNICIPALITY, due, TxReason::Rent);
                self.businesses[i].lease_arrears = due - statement.rent;
            }
            let taxable =
                (statement.revenue - statement.supplies - statement.payroll - statement.rent)
                    .max(0);
            let tax_due =
                prior_tax + taxable * i128::from(self.tax_basis_points) / i128::from(BASIS_POINTS);
            statement.taxes = self.settle(account, MUNICIPALITY, tax_due, TxReason::Tax);
            self.businesses[i].tax_arrears = tax_due - statement.taxes;
            let b = &self.businesses[i];
            statement.through = self.tick;
            statement.closing_cash = self.cash(account);
            statement.operating_arrears =
                b.lease_arrears + b.tax_arrears + b.wages_due.values().sum::<i128>();
            statement.debt = self.bank.debt(Borrower::Business(BusinessId(i as u32)));
            statement.net_operating_cash_flow = statement.revenue
                - statement.supplies
                - statement.payroll
                - statement.rent
                - statement.taxes;
            let cannot_settle = b.lease_arrears > 0
                || b.tax_arrears > 0
                || !b.wages_due.is_empty()
                || self.bank.loans.iter().any(|loan| {
                    loan.borrower == Borrower::Business(BusinessId(i as u32))
                        && loan.delinquent_months >= 3
                });
            let b = &mut self.businesses[i];
            b.statements.push(statement);
            b.missed_settlements = if cannot_settle {
                b.missed_settlements.saturating_add(1)
            } else {
                0
            };
            if b.open && b.missed_settlements >= 2 {
                self.close_business(i);
            }
        }
        self.accounting_cursor = self.ledger.transactions().len();
        self.check_resolution();
        self.refresh_cpi();
        self.market.close_month();
    }

    fn collect_household_costs(&mut self) {
        for i in 0..self.households.len() {
            let id = HouseholdId(i as u32);
            let (account, property, owns_home) = {
                let h = &self.households[i];
                (h.account, h.property, h.owns_home)
            };
            if let Some(p) = property.filter(|_| !owns_home) {
                let lease = &self.properties[p.0 as usize];
                let due = self.households[i].rent_arrears + i128::from(lease.monthly_rent);
                let paid = self.settle(account, lease.owner, due, TxReason::Rent);
                self.households[i].rent_arrears = due - paid;
                if paid < due {
                    self.households[i].missed_rent += 1;
                    self.emit(
                        EventKind::RentArrears { household: id },
                        Visibility::Household(id),
                        Importance::Notable,
                    );
                    if self.households[i].missed_rent >= 2 {
                        self.properties[p.0 as usize].tenant = None;
                        self.households[i].evicted = true;
                        self.households[i].property = None;
                        self.emit(
                            EventKind::Evicted { household: id },
                            Visibility::Household(id),
                            Importance::Major,
                        );
                    }
                } else {
                    self.households[i].missed_rent = 0;
                }
            } else if self.households[i].rent_arrears > 0 {
                let due = self.households[i].rent_arrears;
                self.households[i].rent_arrears -=
                    self.settle(account, MUNICIPALITY, due, TxReason::Rent);
            }
            let bills = self.households[i].bill_arrears
                + if property.is_some() {
                    i128::from(HOUSEHOLD_BILLS)
                } else {
                    0
                };
            let paid = self.settle(account, EXTERNAL, bills, TxReason::Utilities);
            self.households[i].bill_arrears = bills - paid;
        }
    }

    fn close_business(&mut self, i: usize) {
        let id = BusinessId(i as u32);
        let b = &mut self.businesses[i];
        b.open = false;
        b.applicants.clear();
        if let Some(p) = b.premises.take() {
            self.properties[p.0 as usize].tenant = None;
        }
        let employees: Vec<_> = b.employees.iter().copied().collect();
        for employee in employees {
            self.end_employment(id, employee, false);
        }
        self.emit(
            EventKind::BusinessClosed { business: id },
            Visibility::Public,
            Importance::Major,
        );
    }

    fn service_bank(&mut self) {
        if self.bank.resolution.is_none() {
            for claim in self.bank.savings.values_mut() {
                *claim = claim.saturating_add(*claim / 600); // 2% nominal annual interest
            }
        }
        for i in 0..self.bank.loans.len() {
            let loan = &mut self.bank.loans[i];
            let installment_remaining =
                loan.monthly_installment - std::mem::take(&mut loan.paid_this_month);
            if loan.outstanding() == 0 {
                continue;
            }
            loan.accrue();
            let due = i128::from(installment_remaining).min(loan.outstanding());
            let borrower = loan.borrower;
            let paid = self.settle(
                self.account_for(borrower),
                BANK,
                due,
                TxReason::LoanRepayment,
            );
            let loan = &mut self.bank.loans[i];
            loan.apply_payment(paid as Money);
            loan.delinquent_months = if paid < due {
                loan.delinquent_months.saturating_add(1)
            } else {
                0
            };
        }
        self.check_resolution();
        if self.bank.resolution.is_some() {
            self.reconcile_deposits();
        }
    }

    fn check_resolution(&mut self) {
        let claims = self.bank.claims();
        let cash = self.cash(BANK);
        if self.bank.resolution.is_none()
            && (i128::from(cash) + self.bank.loan_assets() < claims
                || i128::from(cash) < claims / 10)
        {
            self.bank.resolution = Some(Resolution {
                opened: self.tick,
                initial_claims: claims,
                initial_cash: cash,
                recovered: 0,
            });
            if let Some(i) = self
                .businesses
                .iter()
                .position(|b| b.account == BANK && b.open)
            {
                self.close_business(i);
            }
        }
    }

    fn reconcile_deposits(&mut self) {
        let claims = self.bank.claims();
        if claims == 0 {
            return;
        }
        let budget = i128::from(self.cash(BANK)).min(claims);
        let deposits: Vec<_> = self
            .bank
            .savings
            .iter()
            .map(|(&h, &claim)| (h, claim))
            .collect();
        let mut prefix = 0_i128;
        for (h, claim) in deposits {
            let before = prefix * budget / claims;
            prefix += i128::from(claim);
            let share = prefix * budget / claims - before;
            let account = self.households[h.0 as usize].account;
            let paid = self.settle(BANK, account, share, TxReason::ReserveResolution);
            self.bank.savings.insert(h, claim - paid as Money);
            self.bank
                .resolution
                .as_mut()
                .expect("open resolution")
                .recovered += paid;
        }
    }

    pub fn verify_invariants(&self) -> Result<(), &'static str> {
        self.ledger.verify_invariants()?;
        let mut accounts = BTreeSet::new();
        for (i, household) in self.households.iter().enumerate() {
            if !accounts.insert(household.account)
                || self.ledger.balance(household.account).is_none()
                || household.rent_arrears < 0
                || household.bill_arrears < 0
            {
                return Err("invalid household account or liabilities");
            }
            for member in &household.members {
                if self.citizens.get(member.0 as usize).map(|c| c.household)
                    != Some(HouseholdId(i as u32))
                {
                    return Err("household member mismatch");
                }
            }
            if let Some(p) = household.property {
                let p = &self.properties[p.0 as usize];
                if p.usage != PropertyUse::Residential
                    || (household.owns_home && p.owner != household.account)
                    || (!household.owns_home && p.tenant != Some(household.account))
                {
                    return Err("household property mismatch");
                }
            }
        }
        for (i, citizen) in self.citizens.iter().enumerate() {
            let id = CitizenId(i as u32);
            if !self.households[citizen.household.0 as usize]
                .members
                .contains(&id)
            {
                return Err("citizen is missing from household");
            }
            if let Some(business) = citizen.employer {
                let employer = &self.businesses[business.0 as usize];
                if !employer.open || !employer.employees.contains(&id) {
                    return Err("citizen is missing from employer");
                }
            }
        }
        for (i, b) in self.businesses.iter().enumerate() {
            let id = BusinessId(i as u32);
            if !accounts.insert(b.account)
                || self.ledger.balance(b.account).is_none()
                || b.employees.len() > b.capacity
                || b.lease_arrears < 0
                || b.tax_arrears < 0
                || b.wages_due.values().any(|&due| due <= 0)
                || b.open != b.premises.is_some()
            {
                return Err("invalid business account, staffing, liabilities or premises");
            }
            if let Some(p) = b.premises {
                let p = &self.properties[p.0 as usize];
                if p.usage != PropertyUse::Commercial || p.tenant != Some(b.account) {
                    return Err("business property mismatch");
                }
            }
            if b.employees
                .iter()
                .any(|c| self.citizens[c.0 as usize].employer != Some(id))
                || b.applicants
                    .iter()
                    .any(|c| self.citizens[c.0 as usize].employer.is_some())
            {
                return Err("business staffing mismatch");
            }
        }
        if self
            .bank
            .savings
            .iter()
            .any(|(h, &claim)| h.0 as usize >= self.households.len() || claim < 0)
            || self.bank.loans.iter().enumerate().any(|(i, loan)| {
                loan.id as usize != i
                    || loan.principal < 0
                    || loan.accrued_interest < 0
                    || !accounts.contains(&self.account_for(loan.borrower))
            })
        {
            return Err("invalid bank claim or loan");
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_deposits_only_block_startup_capital_if_checking_falls_short() {
        let mut world = EconomyWorld::seed_nahrabad(17);
        let citizen = world
            .add_resident(Issuer::System, Controller::Ai, 70_000)
            .unwrap();
        let household = world.citizens[citizen.0 as usize].household;
        world.move_savings(citizen, 20_000, true).unwrap();
        world
            .post(BANK, EXTERNAL, world.cash(BANK), TxReason::Restocking)
            .unwrap();
        world.check_resolution();
        assert!(world.resolution().is_some());
        let business = world
            .found_business(citizen, BusinessKind::RetailStore, "Cash funded".into())
            .unwrap();
        assert_eq!(world.business_view(business).unwrap().cash, STARTUP);
        let view = world.household_view(household).unwrap();
        assert_eq!((view.checking, view.savings), (5_000, 20_000));

        world
            .apply_command(
                Issuer::System,
                EconomyCommand::GiveMoney {
                    from: CitizenId(0),
                    to: citizen,
                    amount: 30_000,
                },
            )
            .unwrap();
        let before = world.state_hash();
        assert_eq!(
            world.found_business(citizen, BusinessKind::RetailStore, "Needs savings".into()),
            Err(CommandError::BankInResolution)
        );
        assert_eq!(world.state_hash(), before);
    }

    #[test]
    fn monthly_settlement_pays_wages_and_reports_them_in_the_statement() {
        let mut world = EconomyWorld::seed_nahrabad(16);
        world.businesses[0].wages_due.insert(CitizenId(0), 3_000);
        world.tick = Tick(HOURS_PER_MONTH);
        world.close_month();
        let view = world.business_view(BusinessId(0)).unwrap();
        assert_eq!(view.wage_arrears, 0);
        assert_eq!(view.latest_statement.unwrap().payroll, 3_000);
        assert!(view.open);
    }

    #[test]
    fn recurring_unpaid_wages_trigger_insolvency_even_with_cash() {
        let mut world = EconomyWorld::seed_with_population(16, 0);
        world
            .post(
                MUNICIPALITY,
                EXTERNAL,
                world.cash(MUNICIPALITY),
                TxReason::MunicipalTransfer,
            )
            .unwrap();
        let employee = world
            .add_resident(Issuer::System, Controller::Ai, Money::MAX)
            .unwrap();
        let h = &mut world.households[0];
        world.properties[h.property.take().unwrap().0 as usize].tenant = None;
        let account = world.next_funded_account(1).unwrap();
        let premises = world.add_property(
            PropertyUse::Commercial,
            "district_reedwall",
            Some(account),
            0,
        );
        let mut business = Business::new(
            "Test employer".into(),
            BusinessKind::RetailStore,
            employee,
            account,
        );
        business.premises = Some(premises);
        business.wages_due.insert(employee, 1);
        world.businesses.push(business);

        for month in 1..=2 {
            world.tick = Tick(month * HOURS_PER_MONTH);
            world.close_month();
            let view = world.business_view(BusinessId(0)).unwrap();
            assert_eq!(view.cash, 1);
            assert_eq!(view.wage_arrears, 1);
            assert_eq!(view.open, month == 1);
        }
        world.verify_invariants().unwrap();
    }

    #[test]
    fn payroll_has_access_to_recovered_cash_only_after_depositors_are_paid() {
        let mut world = EconomyWorld::seed_nahrabad(15);
        let bank_business = 6;
        let employee = CitizenId(6);
        let depositor = CitizenId(0);
        world.move_savings(depositor, 5_000, true).unwrap();
        let borrower = Borrower::Household(HouseholdId(0));
        let loan = world.take_loan(depositor, borrower, 30_000, None).unwrap();
        world.businesses[bank_business]
            .wages_due
            .insert(employee, 1_000);
        world
            .post(BANK, EXTERNAL, world.cash(BANK) - 100, TxReason::Restocking)
            .unwrap();
        world.check_resolution();
        assert!(world.resolution().is_some());
        world.payroll(bank_business);
        assert_eq!(world.cash(BANK), 100);
        assert_eq!(world.businesses[bank_business].wages_due[&employee], 1_000);

        world.repay_loan(loan as usize, 6_000).unwrap();
        world.reconcile_deposits();
        assert_eq!(world.bank.claims(), 0);
        assert!(world.resolution().is_some());
        world.payroll(bank_business);
        assert!(world.businesses[bank_business].wages_due.is_empty());
        let tx = world.ledger.transactions().last().unwrap();
        assert_eq!(
            (tx.from, tx.reason, tx.amount),
            (BANK, TxReason::Payroll, 1_000)
        );
    }
}
