//! Prints all cards as Markdown.
//!
//! `cargo run -p tumblefire-core --example catalog > docs/cards.md`

use tumblefire_core::cards::{CARDS, Rarity};

fn main() {
    println!("# Cards\n");
    println!(
        "{} cards, printed by `cargo run -p tumblefire-core --example catalog > docs/cards.md`.",
        CARDS.len()
    );
    println!("Copies of a card stack, up to the number given.");
    for (rarity, name) in
        [(Rarity::Common, "Common"), (Rarity::Uncommon, "Uncommon"), (Rarity::Rare, "Rare")]
    {
        println!("\n## {name}\n");
        println!("| Card | Good | Bad | Copies |\n|---|---|---|---|");
        for card in CARDS.iter().filter(|c| c.rarity == rarity) {
            let lines = |good: bool| {
                let lines: Vec<&str> =
                    card.lines.iter().filter(|l| l.1 == good).map(|l| l.0).collect();
                lines.join("<br>")
            };
            let (name, joke, stacks) = (card.name, card.description, card.max_stacks);
            println!("| **{name}**<br>*{joke}* | {} | {} | {stacks} |", lines(true), lines(false));
        }
    }
}
