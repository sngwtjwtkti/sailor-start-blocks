//! Every game that ships loads without errors and the autoplayer wins it. In a process of its own, because open worlds and the sea are settings of the whole process.
use engine_core::{game::Project, gamerules, stage};

#[test]
fn every_shipped_game_is_won_by_the_autoplayer() {
    let mut names: Vec<_> = std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/games")).unwrap().flatten().map(|f| f.path()).filter(|f| f.extension().is_some_and(|x| x == "json")).collect(); names.sort(); assert!(names.len() >= 9);
    for f in names {
        let (p, _) = Project::from_json(&std::fs::read_to_string(&f).unwrap()).unwrap_or_else(|e| panic!("{}: {e:?}", f.display())); stage::open_world(&p);
        let r = gamerules::playtest(&p, 240.0); println!("{}: {} in {:.1} s with {:.0} health", f.file_name().unwrap().to_string_lossy(), r.outcome, r.seconds, r.health); assert_eq!(r.outcome, "won", "{}", f.display());
    }
}
