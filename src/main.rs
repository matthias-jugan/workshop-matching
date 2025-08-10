use std::{collections::BTreeMap, error::Error, fs::File, io::Read};

use logicng::{
    datastructures::{Assignment, Model},
    formulas::{CType, FormulaFactory},
    solver::maxsat::{Algorithm, MaxSatResult, MaxSatSolver},
};

#[derive(Debug, Clone, Eq, PartialEq, PartialOrd, Ord, Hash)]
pub struct Person(String);

#[derive(Debug, Clone, Eq, PartialEq, PartialOrd, Ord, Hash)]
pub enum TimeSlot {
    Morning,
    Afternoon,
    Day,
}

#[derive(Debug, Clone, Eq, PartialEq, PartialOrd, Ord, Hash)]
pub struct WorkshopName(String);

#[derive(Debug, Clone, Eq, PartialEq, PartialOrd, Ord, Hash)]
pub struct Workshop {
    name: WorkshopName,
    slot: TimeSlot,
    size_limit: u64,
}

#[derive(Debug, Clone, Eq, PartialEq, PartialOrd, Ord, Hash)]
pub struct PersonPerference {
    name: Person,
    friend: Person,
    workshops: Vec<(WorkshopName, u64)>,
}

const ALPHA: u64 = 10;
const BETA: u64 = 10;
const GAMMA: u64 = 1;

const PREFERENCES_PATH: &str = "./input/preferences.json";
const WORKSHOPS_PATH: &str = "./input/workshops.json";

fn main() {
    let f = FormulaFactory::new();
    let mut solver = MaxSatSolver::new(Algorithm::Oll).unwrap();

    //TODO: Read Input
    let preferences: BTreeMap<Person, PersonPerference> =
        read_prefs(PREFERENCES_PATH).expect("Failed parsing");
    let workshops: BTreeMap<WorkshopName, Workshop> =
        read_workshops(WORKSHOPS_PATH).expect("Failed parsing");

    // Variables: Person does W
    let mut person_does = BTreeMap::new();
    for workshop in workshops.values() {
        for (person, _) in &preferences {
            person_does.insert(
                (person, workshop.name.clone()),
                f.var(&format!("{}_{}", &person.0, &workshop.name.0)),
            );
        }
    }

    // P does exactly one morning/afternoon Workshop
    for (person, _) in &preferences {
        let vars_morning_workshops = workshops
            .values()
            .filter(|w| w.slot == TimeSlot::Morning || w.slot == TimeSlot::Day)
            .map(|workshop| person_does[&(person, workshop.name.clone())])
            .collect::<Vec<_>>();
        let vars_afternoon_workshops = workshops
            .values()
            .filter(|w| w.slot == TimeSlot::Afternoon || w.slot == TimeSlot::Day)
            .map(|workshop| person_does[&(person, workshop.name.clone())])
            .collect::<Vec<_>>();
        let cc1 = f.exo(vars_morning_workshops);
        let cc2 = f.exo(vars_afternoon_workshops);
        solver.add_hard_formula(cc1, &f).unwrap();
        solver.add_hard_formula(cc2, &f).unwrap();
    }

    // P workshop preferences
    for (_, preference) in &preferences {
        for (workshop, priority) in &preference.workshops {
            let pw = person_does[&(&preference.name, workshop.clone())];
            solver
                .add_soft_formula(priority * ALPHA, pw.into(), &f)
                .unwrap();
        }
    }

    // P and friend Q do same Workshop
    for (_, preference) in &preferences {
        for workshop in workshops.values() {
            let pw_v = person_does[&(&preference.name, workshop.name.clone())];
            let qw_v = person_does[&(&preference.friend, workshop.name.clone())];
            let eq = f.equivalence(pw_v.into(), qw_v.into());
            solver.add_hard_formula(eq, &f).unwrap();
            //solver.add_soft_formula(BETA, eq, &f).unwrap();
        }
    }

    // Workshop Size Limits
    for workshop in workshops.values() {
        let workshop_vars = person_does
            .iter()
            .filter(|((_, w), _)| w == &workshop.name)
            .map(|(_, &v)| v)
            .collect::<Vec<_>>();
        let cc = f.cc(CType::LE, workshop.size_limit, workshop_vars);
        solver.add_hard_formula(cc, &f).unwrap();
    }

    //Day Workshops should be preferred
    for ((_, w), &v) in &person_does {
        if workshops[w].slot == TimeSlot::Day {
            solver.add_soft_formula(GAMMA, v.into(), &f).unwrap();
        }
    }

    let res = solver.solve().unwrap();
    match res {
        MaxSatResult::Unsatisfiable => {
            println!("Constraints are unsatisfiable");
        }
        MaxSatResult::Optimum(opt) => {
            println!("Found optimum with score {opt}");
            print_result(&solver.model().unwrap(), &f);
        }
        MaxSatResult::Undef => panic!("Internal solver error"),
    }
}

pub fn print_result(model: &Model, f: &FormulaFactory) {
    for &v in model.pos() {
        println!("{}", v.name(f));
    }
    for &v in model.neg() {
        println!("~{}", v.name(f));
    }
}

pub fn read_prefs(path: &str) -> Result<BTreeMap<Person, PersonPerference>, Box<dyn Error>> {
    let mut file = File::open(path).expect("Could not open preference file");
    let mut contents = String::new();
    file.read_to_string(&mut contents)?;

    let object = json::parse(&contents).unwrap();
    assert!(object.is_array());
    let mut prefs = BTreeMap::new();
    for p in object.members() {
        assert!(p.is_object());
        let name = &p["name"];
        let friend = &p["friend"];
        let workshops = &p["workshops"];
        assert!(name.is_string());
        assert!(friend.is_string());
        assert!(workshops.is_array());
        let workshop_prefs = workshops
            .members()
            .map(|w| {
                let workshop_name = &w["name"];
                let priority = &w["priority"];
                assert!(workshop_name.is_string());
                assert!(priority.is_number());
                (
                    WorkshopName(workshop_name.as_str().unwrap().to_string()),
                    priority.as_u64().unwrap(),
                )
            })
            .collect();
        let pref = PersonPerference {
            name: Person(name.as_str().unwrap().to_string()),
            friend: Person(friend.as_str().unwrap().to_string()),
            workshops: workshop_prefs,
        };
        prefs.insert(pref.name.clone(), pref);
    }
    Ok(prefs)
}

pub fn read_workshops(path: &str) -> Result<BTreeMap<WorkshopName, Workshop>, Box<dyn Error>> {
    let mut file = File::open(path).expect("Could not open workshop file");
    let mut contents = String::new();
    file.read_to_string(&mut contents)?;

    let object = json::parse(&contents).unwrap();
    assert!(object.is_array());
    let mut workshops = BTreeMap::new();
    for w in object.members() {
        assert!(w.is_object());
        let name = &w["name"];
        let slot = &w["slot"];
        let limit = &w["limit"];
        assert!(name.is_string());
        assert!(slot.is_string());
        assert!(limit.is_number());
        let workshop = Workshop {
            name: WorkshopName(name.as_str().unwrap().to_string()),
            slot: parse_slot(slot.as_str().unwrap()),
            size_limit: limit.as_u64().unwrap(),
        };
        workshops.insert(workshop.name.clone(), workshop);
    }
    Ok(workshops)
}

pub fn parse_slot(str: &str) -> TimeSlot {
    match str {
        "N" => TimeSlot::Afternoon,
        "V" => TimeSlot::Morning,
        "G" => TimeSlot::Day,
        _ => panic!("unknown slot name {}", str),
    }
}
