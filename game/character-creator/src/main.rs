use serde::{Deserialize, Serialize};
use society_character_creation::{
    create_character, create_live_character, suggest_origin, CharacterPlan, CharacterRequest,
    CreatedCharacter, CreationError, LiveCharacterRequest, OriginSuggestion, WorldSnapshot,
};
use society_sim::{commands::CommandError, persistence};
use std::env;
use std::io;
use std::path::Path;
use std::process::ExitCode;

#[derive(Deserialize)]
#[serde(tag = "operation", rename_all = "snake_case", deny_unknown_fields)]
enum Input {
    Preview {
        draft: CharacterRequest,
        world: WorldSnapshot,
    },
    Suggest {
        description: String,
        draft: CharacterRequest,
        world: WorldSnapshot,
    },
}

#[derive(Serialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
enum Output {
    Plan(Box<CharacterPlan>),
    Suggestion(Box<OriginSuggestion>),
    Rejected(CreationError),
    Created(Box<CreatedCharacter>),
    EngineRejected(CommandError),
}

fn run() -> Result<(), serde_json::Error> {
    let output = match serde_json::from_reader(io::stdin().lock())? {
        Input::Preview { draft, world } => {
            create_character(draft, &world).map(|plan| Output::Plan(Box::new(plan)))
        }
        Input::Suggest {
            description,
            draft,
            world,
        } => suggest_origin(&description, draft, &world)
            .map(|suggestion| Output::Suggestion(Box::new(suggestion))),
    }
    .unwrap_or_else(Output::Rejected);
    serde_json::to_writer(io::stdout().lock(), &output)
}

fn main() -> ExitCode {
    let args: Vec<_> = env::args_os().skip(1).collect();
    if let [operation, input_save, output_save, player] = args.as_slice() {
        if operation == "create" {
            if let Some(player) = player.to_str() {
                return match run_live(Path::new(input_save), Path::new(output_save), player) {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(error) => {
                        eprintln!("Local character creation failed: {error}");
                        ExitCode::FAILURE
                    }
                };
            }
        }
    }
    if !args.is_empty() {
        eprintln!(
            "Usage: society-character-creation [create <input-save> <output-save> <player-id>]"
        );
        return ExitCode::FAILURE;
    }
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!(
                "Invalid origin JSON or I/O failure (line {}, column {})",
                error.line(),
                error.column()
            );
            ExitCode::FAILURE
        }
    }
}

fn run_live(
    input_save: &Path,
    output_save: &Path,
    player_id: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let request: LiveCharacterRequest = serde_json::from_reader(io::stdin().lock())?;
    let mut world = persistence::load(input_save)?;
    let output = match create_live_character(&mut world, player_id, request) {
        Ok(created) => {
            persistence::save(&world, output_save)?;
            Output::Created(Box::new(created))
        }
        Err(error) => Output::EngineRejected(error),
    };
    serde_json::to_writer(io::stdout().lock(), &output)?;
    Ok(())
}
