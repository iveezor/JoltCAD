//! Compare literal recipe and native batches in independent, in-memory scenes.
use joltcad::{Scene, kits, view};
use std::path::Path;

const GATE: &str = "kit arch portal palette=dusk;fx glow gate 0 0 0 1 FF7929;lighting studio 18";

fn build(code: &str) -> Result<Scene, String> {
    let (scene, log, _) = Scene::default().batch(code, Path::new("."))?;
    assert_eq!(log, code);
    scene.ok_or_else(|| "empty batch".into())
}

fn compare(name: &str, recipe: &str) -> Result<(), String> {
    let scene = build(recipe)?;
    let mut commands = Vec::new();
    for cmd in recipe.split(';') {
        if let Some(args) = cmd.strip_prefix("kit ") {
            commands.push(kits::expand(&args.split_whitespace().collect::<Vec<_>>())?);
        } else if cmd.starts_with("fx ") {
            // The gate has one preset. Use the replayable command for every layer.
            assert!(scene.effects.animated());
            for id in scene.effects.items.keys() {
                let (_, _, layer) = scene.batch(&format!("effects {id}"), Path::new("."))?;
                commands.push(layer);
            }
        } else {
            commands.push(cmd.to_owned());
        }
    }
    let native = commands.join(";");
    let replay = build(&native)?;
    assert!(scene.glb(None)? == replay.glb(None)?, "{name}: GLB differs");
    let mut previous = None;
    for time in [0., 0.5, 1.25] {
        let render = |s: &Scene| view::render_scene(s, time, 512, 384, 25., 18.);
        let png = render(&scene)?;
        assert!(png == render(&replay)?, "{name}: PNG differs at {time}s");
        if let Some(last) = previous {
            assert_eq!(
                png != last,
                scene.effects.animated(),
                "{name}: motion at {time}s"
            );
        }
        previous = Some(png);
    }
    eprintln!(
        "{name}: {}, {} layers. GLB and 3 PNGs matched.",
        scene.stats(),
        scene.effects.items.len()
    );
    println!("{name}\t{recipe}\t{native}");
    Ok(())
}

fn main() -> Result<(), String> {
    let kits: Vec<_> = include_str!("../../examples/observatory.forge")
        .lines()
        .map(str::trim)
        .filter(|cmd| cmd.starts_with("kit "))
        .collect();
    assert_eq!(kits.len(), 3);
    compare("Observatory kits", &kits.join(";"))?;
    compare("Hall", "kit lobby hall bays=3 wear=2 theme=play palette=jade;lighting studio 20")?;
    compare("Gate + effects", GATE)
}
