#![allow(dead_code)]
use society_sim::{config, generator, World};

pub fn world(seed: u64, citizens: u32) -> World {
    generator::generate(config::scenario("baseline", seed, citizens).unwrap())
}
