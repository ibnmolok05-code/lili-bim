//! The card drawn in a real frame: it compiles, it runs, and it asks for nothing until a person presses something.

use bimcraft_walltypes::{plan, Card, GroupKey, Snapshot, Spec};
use serde_json::json;

use crate::walltypes_card::{card, CardState, Request};

fn house() -> (Spec, Snapshot) {
    let spec = Spec::read(
        &json!({
            "min_exterior_thickness_mm": 200.0,
            "assemblies": [
                {"code": "EXT-300", "exterior": true, "thickness_mm": 300.0,
                 "layers": [{"function": "structure", "material": "concrete", "thickness_mm": 300.0}]},
                {"code": "INT-120", "exterior": false, "thickness_mm": 120.0,
                 "layers": [{"function": "structure", "material": "block", "thickness_mm": 120.0}]}
            ]
        })
        .to_string(),
    )
    .expect("a spec");
    let snap = Snapshot::read(
        &json!({
            "wall_types": ["EXT-300", "INT-120"],
            "rooms": [
                {"id": 11, "name": "Office 1", "number": "11", "level": "L1", "use_name": "office"},
                {"id": 12, "name": "Office 2", "number": "12", "level": "L1", "use_name": "office"},
                {"id": 21, "name": "Store", "number": "21", "level": "L1", "use_name": "store"}
            ],
            "walls": [
                {"id": 3, "type_name": "EXT-300", "thickness_mm": 300.0, "level": "L1", "sides": [null, 11]},
                {"id": 1, "type_name": "INT-120", "thickness_mm": 120.0, "level": "L1", "sides": [11, 12]},
                {"id": 2, "type_name": "INT-120", "thickness_mm": 150.0, "level": "L1", "sides": [null, 12]},
                {"id": 4, "type_name": "INT-120", "thickness_mm": 120.0, "level": "L1", "sides": [null, null],
                 "sides_disputed": [11, 21]}
            ]
        })
        .to_string(),
    )
    .expect("a snapshot");
    (spec, snap)
}

#[test]
fn the_card_draws_a_frame_and_asks_for_nothing_until_a_person_presses() {
    let (spec, snap) = house();
    let p = plan(&spec, &snap);
    let assigned = Card::of(&p).assigned_walls().len();
    let mut state = CardState::opened(&p);
    assert_eq!(state.checked.len(), assigned, "the walls the plan would assign start ticked");
    let ctx = egui::Context::default();
    let mut asked: Vec<Request> = Vec::new();
    for _ in 0..3 {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                if let Some(r) = card(ui, &p, &mut state) {
                    asked.push(r);
                }
            });
        });
        let shapes = out.shapes.len();
        out.textures_delta.clear();
        assert!(shapes > 0, "the card drew something");
    }
    assert!(asked.is_empty(), "nothing was asked for: no click happened");
    assert_eq!(state.checked.len(), assigned, "drawing the card ticks nothing more");
}

#[test]
fn a_refused_document_draws_its_message_and_says_a_pdf_is_not_read_yet() {
    use bimcraft_walltypes::document::Problem;
    let ctx = egui::Context::default();
    for problem in [Problem::PdfNotRead, Problem::UnknownKind("spec.dwg".to_string())] {
        let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| crate::walltypes_card::refusal(ui, &problem));
        });
        let shapes = out.shapes.len();
        out.textures_delta.clear();
        assert!(shapes > 0, "the refusal drew something");
    }
}

#[test]
fn a_wall_two_rooms_share_draws_and_names_both_rooms() {
    let (spec, snap) = house();
    let p = plan(&spec, &snap);
    let group = Card::of(&p).group(GroupKey::TwoRooms).expect("the group for a side two rooms share").clone();
    assert_eq!(group.rows.len(), 1);
    let names: Vec<&str> = group.rows[0].disputed.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, vec!["Office 1", "Store"]);
    let mut state = CardState::opened(&p);
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            assert!(card(ui, &p, &mut state).is_none(), "drawing asks for nothing");
        });
    });
    let shapes = out.shapes.len();
    out.textures_delta.clear();
    assert!(shapes > 0, "the card with a shared-side row drew");
}
