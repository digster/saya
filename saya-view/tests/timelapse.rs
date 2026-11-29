//! The timelapse held to the lab's own (wgpu renderer plan, checkpoint 12): a scripted run of
//! the viewer's timelapse.ts (circling, an event featured with a place and one without, the hand
//! holding it, a stale event and a second one refused, the end), frame by frame, and its pure
//! helpers, as `lab/viewer/scripts/timelapse-fixture.ts` ran them (`tests/fixtures/timelapse.json`).

use saya_view::timelapse::{Timelapse, TimelapseSettings, orbit_step, slerp};
use serde_json::Value;

fn number(value: &Value) -> f64 {
    value.as_f64().expect("a number")
}

fn vec3(value: &Value) -> [f64; 3] {
    let v: Vec<f64> = value
        .as_array()
        .expect("a vector")
        .iter()
        .map(number)
        .collect();
    [v[0], v[1], v[2]]
}

fn close(ours: [f64; 3], lab: [f64; 3], at: &str) {
    for (a, b) in ours.iter().zip(lab) {
        assert!(
            (a - b).abs() < 1e-12,
            "{at}: {ours:?} against the lab's {lab:?}"
        );
    }
}

fn settings(value: &Value) -> TimelapseSettings {
    let n = |key: &str| number(&value[key]);
    TimelapseSettings {
        length_sec: n("lengthSec"),
        speed: n("speed"),
        orbit_sec: n("orbitSec"),
        swing_sec: n("swingSec"),
        swing_deg: n("swingDeg"),
        swing_follow: n("swingFollow"),
        feature_sec: n("featureSec"),
        turn_sec: n("turnSec"),
        fresh_sec: n("freshSec"),
        hold_sec: n("holdSec"),
    }
}

fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/timelapse.json")).expect("the fixture reads")
}

#[test]
fn a_run_as_the_lab_plays_it() {
    let fixture = fixture();
    let settings = settings(&fixture["settings"]);
    let mut timelapse = Timelapse::new();
    timelapse.start(number(&fixture["start"]));
    let frames = fixture["frames"].as_array().expect("frames");
    for frame in frames {
        let k = frame["k"].as_u64().expect("k");
        let now = number(&frame["now"]);
        let at = format!("frame {k}");
        if let Some(offer) = frame["offer"].as_object() {
            let direction = (!offer["direction"].is_null()).then(|| vec3(&offer["direction"]));
            let taken = timelapse.offer(
                offer["index"].as_u64().expect("index"),
                number(&offer["startSec"]),
                direction,
                now,
                number(&frame["sim"]),
                &settings,
            );
            assert_eq!(Some(taken), frame["taken"].as_bool(), "{at}: offer taken");
        }
        if frame["hold"].as_bool() == Some(true) {
            timelapse.hold(now, &settings);
        }
        let ours = timelapse.update(now, vec3(&frame["camera"]), &settings);
        assert!(
            (ours.scale - number(&frame["scale"])).abs() < 1e-12,
            "{at}: scale"
        );
        assert!(
            (ours.remaining_sec - number(&frame["remaining"])).abs() < 1e-9,
            "{at}: time left"
        );
        assert_eq!(
            ours.featuring,
            frame["featuring"].as_u64(),
            "{at}: featuring"
        );
        assert_eq!(Some(ours.done), frame["done"].as_bool(), "{at}: done");
        match (ours.direction, frame["direction"].is_null()) {
            (None, true) => {}
            (Some(ours), false) => close(ours, vec3(&frame["direction"]), &at),
            (ours, _) => panic!("{at}: {ours:?} against the lab's {}", frame["direction"]),
        }
    }
    assert!(!timelapse.running(), "the run ends");
    assert!(frames.len() > 400, "the script ran through");
}

#[test]
fn slerp_and_the_orbit_as_the_lab_computes_them() {
    let fixture = fixture();
    let settings = settings(&fixture["settings"]);
    for case in fixture["helpers"]["slerp"].as_array().expect("slerps") {
        let ours = slerp(vec3(&case["a"]), vec3(&case["b"]), number(&case["t"]));
        close(ours, vec3(&case["out"]), "slerp");
    }
    for case in fixture["helpers"]["orbitStep"].as_array().expect("steps") {
        let ours = orbit_step(
            vec3(&case["from"]),
            number(&case["elapsed"]),
            number(&case["dt"]),
            &settings,
        );
        close(ours, vec3(&case["out"]), "orbit step");
    }
}

#[test]
fn idle_until_started_and_after_stopping() {
    let settings = settings(&fixture()["settings"]);
    let mut timelapse = Timelapse::new();
    let idle = timelapse.update(5.0, [0.0, 0.0, 1.0], &settings);
    assert!(!timelapse.running());
    assert_eq!(
        (idle.direction, idle.done, idle.remaining_sec),
        (None, false, 0.0)
    );
    assert!(
        !timelapse.offer(1, 0.0, None, 5.0, 1.0, &settings),
        "nothing to feature in"
    );
    timelapse.start(10.0);
    assert!(timelapse.running());
    timelapse.stop();
    assert!(!timelapse.running());
    assert_eq!(
        timelapse.update(11.0, [0.0, 0.0, 1.0], &settings).direction,
        None
    );
}
