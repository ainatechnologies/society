use super::*;
use crate::citizens::{Ambition, Controller, Fidelity, Opinion, Sex};
use crate::commands::{Command, Issuer};
use crate::economy::housing::PropertyKind;
use crate::generator;
use crate::persistence::{load_str, save_string, state_hash};
use crate::time::Tick;
use crate::{sikka, SimConfig};
use std::time::Instant;

fn world(population: u32) -> World {
    generator::generate(SimConfig::new(42, population))
}

fn vacancies(w: &mut World, id: CitizenId, count: usize) -> Vec<BusinessId> {
    let jobs: Vec<_> = w
        .businesses
        .iter()
        .filter(|b| labor::qualifies(w, id, b.id))
        .take(count)
        .map(|b| b.id)
        .collect();
    assert_eq!(jobs.len(), count);
    for b in &mut w.businesses {
        b.openings = u32::from(jobs.contains(&b.id));
        b.applicants.clear();
    }
    jobs
}

#[test]
fn persistent_citizen_considers_a_better_vacancy_beyond_the_first_four() {
    let mut w = world(300);
    let id = w
        .citizens
        .iter()
        .find(|c| c.is_working_age(w.tick) && c.employment.is_none())
        .unwrap()
        .id;
    w.citizens[id.idx()].seeks_work = true;
    w.citizens[id.idx()].fidelity = Fidelity::Persistent;
    w.citizens[id.idx()].skills.0.fill(0.0);
    w.tick = Tick(10 + u64::from(id.0 % 2));
    let jobs = vacancies(&mut w, id, 5);
    for &job in &jobs[..4] {
        w.businesses[job.idx()].hourly_wage = 100;
    }
    let best = jobs[4];
    w.businesses[best.idx()].hourly_wage = 2_400;
    assert!(choices::deliberate(&mut w, id, None));
    assert_eq!(w.businesses[best.idx()].applicants, [id]);
}

#[test]
fn persistent_citizen_shortlists_a_better_fit_despite_lower_wage() {
    let mut w = world(300);
    let id = w
        .citizens
        .iter()
        .find(|c| c.is_working_age(w.tick) && c.employment.is_none())
        .unwrap()
        .id;
    let c = &mut w.citizens[id.idx()];
    c.seeks_work = true;
    c.fidelity = Fidelity::Persistent;
    c.skills.0.fill(0.0);
    c.skills.add(crate::citizens::Skill::Craft, 100.0);
    w.tick = Tick(10 + u64::from(id.0 % 2));
    let jobs = vacancies(&mut w, id, 5);
    for &job in &jobs[..4] {
        let b = &mut w.businesses[job.idx()];
        b.kind = BusinessKind::Farm;
        b.hourly_wage = 2_000;
    }
    let best_fit = &mut w.businesses[jobs[4].idx()];
    best_fit.kind = BusinessKind::Workshop;
    best_fit.hourly_wage = 1_900;
    assert!(choices::deliberate(&mut w, id, None));
    assert_eq!(w.businesses[jobs[4].idx()].applicants, [id]);
}

fn add_player(w: &mut World) -> CitizenId {
    let Outcome::CharacterCreated { citizen, .. } = commands::apply(
        w,
        &Issuer::System,
        Command::CreateCharacter {
            player_id: "day-demo".into(),
            given_name: "Rida".into(),
            family_name: "Veyruni".into(),
            sex: Sex::Female,
            age_years: 31,
            ambition: Ambition::Expertise,
        },
    )
    .unwrap() else {
        panic!("expected player character")
    };
    citizen
}

#[test]
fn active_player_and_known_event_raise_fidelity_then_expire() {
    let mut w = world(100);
    let child = w.citizens.iter().find(|c| !c.is_adult(w.tick)).unwrap().id;
    let player = add_player(&mut w);
    w.social
        .add_tie_pair(child, player, Tie::Friend, Tie::Friend, w.tick);
    fidelity::refresh(&mut w);
    assert_eq!(w.citizen(child).fidelity, Fidelity::Important);
    assert_eq!(w.citizen(player).fidelity, Fidelity::Human);
    commands::apply(
        &mut w,
        &Issuer::System,
        Command::SetPresence {
            citizen: player,
            online: false,
        },
    )
    .unwrap();
    fidelity::refresh(&mut w);
    assert_eq!(w.citizen(child).fidelity, Fidelity::Ambient);

    let event = w.record_event(
        EventKind::Gift {
            from: player,
            to: child,
            amount: sikka(10),
        },
        Visibility::Participants,
        0.9,
    );
    let stranger = w
        .citizens
        .iter()
        .find(|c| c.id != child && !c.is_adult(w.tick))
        .unwrap()
        .id;
    fidelity::refresh(&mut w);
    assert_eq!(w.citizen(child).fidelity, Fidelity::Important);
    assert_eq!(w.citizen(stranger).fidelity, Fidelity::Ambient);
    assert!(choices::deliberate(&mut w, child, None));
    assert_eq!(w.citizen(child).stats.life.opinions[0].event, event);
    assert_eq!(
        w.citizen(child).stats.life.opinions[0].stance,
        Opinion::Supportive
    );
    assert!(w.citizen(stranger).stats.life.opinions.is_empty());
    w.tick = Tick(24);
    fidelity::refresh(&mut w);
    assert_eq!(w.citizen(child).fidelity, Fidelity::Ambient);
}

#[test]
fn career_change_does_not_apply_to_a_second_lower_paying_job() {
    let mut w = world(300);
    let id = w
        .citizens
        .iter()
        .find(|c| {
            c.employment.as_ref().is_some_and(|e| e.role == Role::Staff) && c.is_working_age(w.tick)
        })
        .unwrap()
        .id;
    w.citizens[id.idx()].fidelity = Fidelity::Important;
    w.citizens[id.idx()].ambition = Ambition::Wealth;
    w.citizens[id.idx()].skills.0.fill(0.0);
    let current = w.citizen(id).employer().unwrap();
    w.businesses[current.idx()].hourly_wage = 100;
    let jobs = vacancies(&mut w, id, 2);
    let (best, lower) = (jobs[0], jobs[1]);
    w.businesses[best.idx()].hourly_wage = 2_400;
    w.businesses[lower.idx()].hourly_wage = 500;
    w.tick = Tick(10);
    assert!(choices::deliberate(&mut w, id, None));
    assert_eq!(w.businesses[best.idx()].applicants, [id]);
    w.tick = Tick(11);
    choices::deliberate(&mut w, id, None);
    labor::process_applications(&mut w);
    assert_eq!(w.citizen(id).employer(), Some(best));
}

#[test]
fn human_actions_use_the_same_rules_without_autonomous_choices() {
    let mut w = world(100);
    let player = add_player(&mut w);
    let issued = Issuer::Player {
        player_id: "day-demo".into(),
    };
    let home = w.citizen(player).location;
    assert!(commands::apply(&mut w, &Issuer::Ai, Command::EatMeal { citizen: player }).is_err());
    assert!(matches!(
        commands::apply(&mut w, &issued, Command::EatMeal { citizen: player }).unwrap(),
        Outcome::Ate { at_cafe: None }
    ));
    w.citizens[player.idx()].activity = Activity::Leisure;
    w.run_hours(24);
    let controlled = w.citizen(player);
    assert_eq!(controlled.location, home);
    assert_eq!(controlled.activity, Activity::Leisure);
    assert_eq!(controlled.stats.meals_eaten, 1);
    assert!(controlled.stats.life.opinions.is_empty());
    assert!(w.social.outgoing(player).next().is_none());
    assert!(matches!(
        controlled.controller,
        Controller::Human { online: true, .. }
    ));
}

#[test]
fn study_and_community_activity_follow_different_ambitions() {
    let mut w = world(100);
    let school = school(&w).unwrap();
    let adult = w.citizens.iter().find(|c| c.is_adult(w.tick)).unwrap().id;
    let hour = 10 + u64::from(adult.0 % 2);
    w.tick = Tick(hour);
    w.businesses[school.idx()].stats.on_shift = 1;
    let person = &mut w.citizens[adult.idx()];
    person.seeks_work = false;
    person.fidelity = Fidelity::Persistent;
    person.ambition = Ambition::Expertise;
    assert!(choices::deliberate(&mut w, adult, Some(school)));
    assert_eq!(w.citizen(adult).activity, Activity::Studying);
    assert_eq!(w.citizen(adult).stats.life.training_hours, 1);

    w.citizens[adult.idx()].ambition = Ambition::Service;
    w.tick = Tick(hour + 8);
    assert!(choices::deliberate(&mut w, adult, Some(school)));
    assert_eq!(w.citizen(adult).location, Location::Square);
    assert_eq!(w.citizen(adult).stats.life.community_visits, 1);
}

#[test]
fn an_adult_in_arrears_can_move_to_a_trusted_ai_relative() {
    let mut w = world(100);
    let mover = w
        .households
        .iter()
        .filter(|h| h.members.len() == 1)
        .map(|h| h.members[0])
        .find(|&id| w.citizen(id).is_adult(w.tick))
        .unwrap();
    let previous = w.citizen(mover).household;
    let host = w.households.iter().find(|h| h.id != previous).unwrap().id;
    let relative = w.households[host.idx()].members[0];
    let previous_home = w.households[previous.idx()].residence;
    let target_home = w.households[host.idx()].residence;
    w.properties[target_home.idx()].kind = PropertyKind::Residential {
        capacity: w.households[host.idx()].members.len() as u32 + 1,
    };
    w.properties[previous_home.idx()].monthly_rent =
        w.properties[target_home.idx()].monthly_rent + 100;
    w.households[previous.idx()].rent_arrears_months = 1;
    w.social
        .add_tie_pair(mover, relative, Tie::Family, Tie::Family, w.tick);
    w.social.bond_mut(mover, relative, w.tick).trust = 0.8;
    w.social.bond_mut(relative, mover, w.tick).trust = 0.8;
    w.citizens[mover.idx()].seeks_work = false;
    w.citizens[mover.idx()].fidelity = Fidelity::Important;
    w.citizens[mover.idx()].ambition = Ambition::Comfort;
    w.citizens[mover.idx()].needs.social = 0.0;
    w.tick = Tick(18);
    let balance = w.citizen_cash(mover) + w.household_cash(host);
    assert!(choices::deliberate(&mut w, mover, None));
    assert_eq!(w.citizen(mover).household, host);
    assert_eq!(w.household_cash(host), balance);
    assert!(w.households[previous.idx()].dissolved);
    assert_eq!(w.ledger.total(), 0);
}

#[test]
fn same_seed_and_midday_save_produce_identical_days() {
    let mut uninterrupted = world(100);
    let mut resumed = world(100);
    uninterrupted.run_hours(24);
    resumed.run_hours(12);
    resumed = load_str(&save_string(&resumed).unwrap()).unwrap();
    resumed.run_hours(12);
    assert_eq!(state_hash(&uninterrupted), state_hash(&resumed));
}

#[test]
fn capped_worker_eats_breakfast_instead_of_commuting() {
    let mut w = world(300);
    let id = w
        .citizens
        .iter()
        .find(|c| {
            c.employer()
                .is_some_and(|b| w.businesses[b.idx()].kind == BusinessKind::Grocer)
        })
        .unwrap()
        .id;
    let household = w.citizen(id).household;
    w.households[household.idx()].food = 100;
    let worker = &mut w.citizens[id.idx()];
    worker.employment.as_mut().unwrap().hours_this_week = MAX_WEEKLY_HOURS;
    worker.needs.hunger = 0.3;
    worker.needs.energy = 0.0;
    w.tick = Tick(5 * 24 + 7);
    hourly(&mut w);
    let worker = w.citizen(id);
    assert_eq!(worker.stats.life.routine, RoutinePhase::Meal);
    assert_eq!(worker.activity, Activity::Eating);
    assert_eq!(worker.stats.meals_eaten, 1);
}

#[test]
fn nahrabad_day() {
    let mut w = world(1_000);
    add_player(&mut w);
    let sample: Vec<_> = [
        BusinessKind::Workshop,
        BusinessKind::Grocer,
        BusinessKind::Cafe,
    ]
    .into_iter()
    .map(|kind| {
        w.citizens
            .iter()
            .find(|c| {
                c.employer().is_some_and(|id| {
                    w.businesses[id.idx()].kind == kind
                        && c.employment.as_ref().unwrap().role == Role::Staff
                })
            })
            .unwrap()
            .id
    })
    .collect();
    let mut previous = vec![None; sample.len()];
    let mut elapsed = std::time::Duration::ZERO;
    println!(
        "A day in {} — seed 42, {} citizens",
        w.config.settlement_name,
        w.citizens.len()
    );
    for _ in 0..24 {
        let hour = w.tick.hour();
        let start = Instant::now();
        w.step();
        elapsed += start.elapsed();
        for (index, &id) in sample.iter().enumerate() {
            let c = w.citizen(id);
            let state = (c.stats.life.routine, c.activity, c.location);
            if previous[index].replace(state) == Some(state) {
                continue;
            }
            let detail = match state.0 {
                RoutinePhase::CommuteToWork => "commuting to work",
                RoutinePhase::CommuteHome => "commuting home",
                _ => match state.1 {
                    Activity::Sleeping => "sleeping",
                    Activity::Working => "working",
                    Activity::Eating => "having a meal",
                    Activity::Socializing => "socializing",
                    Activity::Shopping => "shopping",
                    Activity::JobSeeking => "looking for work",
                    Activity::Studying => "studying",
                    Activity::Leisure => "taking time off",
                },
            };
            let place = match c.location {
                Location::Home(h) => &w.properties[w.households[h.idx()].residence.idx()].address,
                Location::Square => "the public square",
                Location::Business(b) => &w.businesses[b.idx()].name,
            };
            println!("{hour:02}:00  {} — {detail} ({place})", c.full_name());
        }
    }
    let daily = w.metrics.daily.last().unwrap();
    println!(
        "Day totals: {} employed, {} businesses, {} meals, {} conversations, {} hires.",
        daily.employed,
        daily.businesses_operating,
        w.citizens.iter().map(|c| c.stats.meals_eaten).sum::<u64>(),
        daily.conversations,
        w.events.counts.get("Hired").copied().unwrap_or(0)
    );
    println!(
        "World invariant violations: {}.",
        crate::invariants::check(&w).len()
    );
    println!("End of day state hash: {}", state_hash(&w));
    eprintln!(
        "Simulation runtime: {:.3} ms for 24 ticks",
        elapsed.as_secs_f64() * 1000.0
    );
    assert!(crate::invariants::check(&w).is_empty());
    assert!(w.citizens.iter().any(|c| c.stats.life.community_visits > 0));
    assert!(w.citizens.iter().any(|c| c.stats.life.training_hours > 0));
    assert!(sample.iter().all(|&id| w.citizen(id).stats.meals_eaten > 0));
}
