use serde::{Deserialize, Serialize};
use society_character_creation::{
    create_character, suggest_origin, CharacterPlan, CharacterRequest, CreationError,
    OriginSuggestion, WorldSnapshot,
};
use std::io;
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
