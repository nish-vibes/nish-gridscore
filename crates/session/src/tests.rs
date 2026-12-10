use super::*;
use score_model::examples::canvas_sketch;

fn field(reply: &str, key: &str) -> Value {
    parse(reply).unwrap().get(key).cloned().unwrap()
}

fn select(reply: &str) -> Vec<i64> {
    field(reply, "select").as_array().unwrap().iter().map(|v| v.as_i64().unwrap()).collect()
}

fn treble(s: &Session) -> Vec<Id> {
    s.project.staff(2).unwrap().notes.iter().map(|n| n.id).collect()
}

#[test]
fn reply_has_everything_the_ui_needs() {
    let s = Session::new(canvas_sketch());
    let r = s.reply(&[4], None);
    let v = parse(&r).unwrap();
    assert!(v.get("view").unwrap().get("staves").is_some());
    assert_eq!(select(&r), [4]);
    assert_eq!(v.get("step"), Some(&Value::Null));
    assert_eq!(v.get("undo"), Some(&Value::Null));
    assert_eq!(v.get("dirty"), Some(&Value::Bool(false)));
}

#[test]
fn execute_selects_what_it_touched() {
    let mut s = Session::new(canvas_sketch());
    let t = treble(&s);
    let r = s.execute(&format!(r#"{{"cmd":"moveRows","ids":[{}],"rows":1}}"#, t[0]), &[t[0]]);
    assert_eq!(select(&r), [t[0] as i64]);
    assert_eq!(field(&r, "undo").as_str(), Some("Move notes"));
    assert_eq!(field(&r, "dirty"), Value::Bool(true));

    let next = s.project.next_id;
    let r = s.execute(r#"{"cmd":"addNote","staff":2,"start":0,"len":960,"pitch":"C5"}"#, &[]);
    assert_eq!(select(&r), [next as i64]);

    let r = s.execute(&format!(r#"{{"cmd":"deleteNotes","ids":[{next}]}}"#), &[next]);
    assert!(select(&r).is_empty());
}

#[test]
fn errors_come_back_as_messages_and_change_nothing() {
    let mut s = Session::new(canvas_sketch());
    let before = s.project.clone();
    let r = s.execute(r#"{"cmd":"moveRows","ids":[999],"rows":1}"#, &[]);
    assert!(field(&r, "message").as_str().unwrap().contains("999"));
    let r = s.execute("not json", &[]);
    assert!(field(&r, "message").as_str().is_some());
    assert_eq!(s.project, before);
}

#[test]
fn text_commands_use_the_bar_of_the_tick() {
    let mut s = Session::new(canvas_sketch());
    s.text("key Eb", &[], 2 * 3840 + 100);
    assert!(s.project.key_map.iter().any(|k| k.measure == 2 && k.key.fifths == -3));
    let r = s.text("velocity 300", &[4], 0);
    assert!(field(&r, "message").as_str().unwrap().contains("1 to 127"));
}

#[test]
fn undo_and_redo_say_what_they_did() {
    let mut s = Session::new(canvas_sketch());
    let t = treble(&s);
    s.execute(&format!(r#"{{"cmd":"respell","ids":[{}]}}"#, t[5]), &[]);
    let r = s.undo();
    assert_eq!(field(&r, "message").as_str(), Some("Undid respell"));
    assert_eq!(field(&r, "dirty"), Value::Bool(false));
    let r = s.redo();
    assert_eq!(field(&r, "message").as_str(), Some("Redid respell"));
    let r = s.redo();
    assert_eq!(field(&r, "message").as_str(), Some("Nothing to redo"));
}

#[test]
fn step_input_round_trip() {
    let mut s = Session::new(score_model::Project::new_piano(""));
    let r = s.step_key("C");
    assert!(field(&r, "message").as_str().unwrap().contains("press N"));
    let r = s.step_start(2, 1000);
    assert_eq!(field(&r, "step").get("caret").unwrap().as_i64(), Some(960));
    let r = s.step_key("C");
    assert_eq!(select(&r).len(), 1);
    assert_eq!(field(&r, "step").get("caret").unwrap().as_i64(), Some(1920));
    let r = s.step_key("dur:4");
    assert_eq!(field(&r, "step").get("len").unwrap().as_i64(), Some(480));
    let r = s.step_key("nonsense");
    assert!(field(&r, "message").as_str().is_some());
    // The duration carries over when step input starts again.
    s.step_stop();
    let r = s.step_start(3, 0);
    assert_eq!(field(&r, "step").get("len").unwrap().as_i64(), Some(480));
    assert!(s.step_start(99, 0).contains("no staff"));
}

#[test]
fn inspect_explains_the_note() {
    let s = Session::new(canvas_sketch());
    let t = treble(&s);
    let v = parse(&s.inspect(t[7])).unwrap();
    assert_eq!(v.get("written").unwrap().as_str(), Some("D5"));
    assert_eq!(v.get("sounding").unwrap().as_str(), Some("D#5"));
    assert_eq!(v.get("midi").unwrap().as_i64(), Some(75));
    assert_eq!(v.get("bar").unwrap().as_i64(), Some(2));
    assert_eq!(v.get("beat").unwrap().as_f64(), Some(4.0));
    assert!(v.get("why").unwrap().as_str().unwrap().starts_with("Sharp from the accidental earlier"));
    assert_eq!(v.get("respell").unwrap().as_str(), Some("Eb5"));
    assert_eq!(s.inspect(9999), "null\n");
}

#[test]
fn save_and_open() {
    let mut s = Session::new(canvas_sketch());
    let t = treble(&s);
    s.execute(&format!(r#"{{"cmd":"setVelocity","ids":[{}],"velocity":101}}"#, t[0]), &[]);
    assert!(s.dirty());
    let text = s.save();
    assert!(!s.dirty());
    let mut other = Session::new(score_model::Project::new_piano(""));
    other.open(&text).unwrap();
    assert_eq!(other.project, s.project);
    assert!(other.open("{}").is_err());
}

#[test]
fn playback_plan_from_a_point_and_looping() {
    let s = Session::new(canvas_sketch());
    // The sketch is at 96 bpm: a quarter is 0.625 s.
    let plan = s.playback_plan(4 * 960, None, false);
    assert!((plan.from_seconds - 2.5).abs() < 1e-9);
    assert_eq!(plan.notes.len(), 42);
    assert!(plan.notes.iter().any(|n| n.1 == 75 && n.2 > 0), "the carried D#5 sounds");
    assert_eq!(plan.clicks.len(), 16);
    // Looping bar 2: a start outside the loop jumps to the loop start.
    let plan = s.playback_plan(0, Some((3840, 7680)), false);
    assert_eq!(plan.loop_seconds, Some((2.5, 5.0)));
    assert_eq!(plan.from_seconds, 2.5);
    assert!((s.tick_at_seconds(2.5) - 3840.0).abs() < 1e-6);
}
