use super::plugins::{LABAPI_BRIDGE, take_apart};
use super::*;

const MS: u64 = 1_000_000;

fn cost(plugin: &str, operation: &str, calls: u64, total_ns: u64, max_ns: u64) -> Cost {
    Cost {
        plugin: plugin.to_owned(),
        operation: operation.to_owned(),
        calls,
        total_ns,
        max_ns,
    }
}

fn game(ns: u64) -> Pieces {
    [ns, 0, 0, 0, 0, 0, 0]
}

/// A tick every 20 ms from `start`, so 50 TPS.
fn run(rspark: &mut Rspark, start: Instant, ticks: u64, busy: impl Fn(u64) -> u64, costs: &[Cost]) {
    for tick in 1..=ticks {
        let now = start + Duration::from_millis(tick * 20);
        rspark.pass(game(busy(tick)));
        rspark.tick(now, costs.to_vec());
        if rspark.is_second_over(now) {
            rspark.second(now, Health::default());
        }
    }
}

#[test]
fn a_tick_has_the_time_of_every_pass_since_the_last_one() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 60);
    rspark.pass([MS, 2 * MS, 0, 0, 0, 0, 0]);
    rspark.pass([0, 0, 3 * MS, 0, 0, 0, 0]);
    rspark.tick(start + Duration::from_millis(16), Vec::new());
    rspark.tick(start + Duration::from_millis(32), Vec::new());
    let busy: Vec<u64> = rspark.ticks.iter().map(|tick| tick.busy_ns).collect();
    assert_eq!(busy, [6 * MS, 0]);
}

#[test]
fn tps_and_tick_times_are_those_of_the_window() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    // A minute of 2 ms ticks, but 9 ms in the last ten seconds and once 40 ms.
    let busy = |tick| match tick {
        1000 => 40 * MS,
        2501.. => 9 * MS,
        _ => 2 * MS,
    };
    run(&mut rspark, start, 3000, busy, &[]);
    let text = rspark.tps_text(start + Duration::from_secs(60), false);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[1],
        "- last 10 s: 50.0 TPS, a tick takes 9.00 ms (95% below 9.00 ms, slowest 9.00 ms)"
    );
    assert_eq!(
        lines[2],
        "- last 1 min: 50.0 TPS, a tick takes 2.00 ms (95% below 9.00 ms, slowest 40.00 ms)"
    );
    // The server is not up for five minutes yet.
    assert_eq!(lines[3], "A tick may take 20.00 ms.");
}

#[test]
fn labapi_plugins_are_apart_from_the_bridge_that_runs_them() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    let costs = [
        cost(LABAPI_BRIDGE, "owner_work", 1, 5 * MS, 5 * MS),
        cost("LabAPI/BetterCoin", "PlayerFlippedCoin", 2, 3 * MS, 2 * MS),
        cost("LabAPI/BetterCoin", "Loop", 1, MS, MS),
        cost("admintools", "tick", 1, 2 * MS, 2 * MS),
    ];
    run(&mut rspark, start, 100, |_| 10 * MS, &costs);
    assert_eq!(
        rspark.plugins_text(),
        "Plugins in the last minute, per tick:\n\
         - BetterCoin: 4.00 ms (20.0%), longest 2.00 ms in PlayerFlippedCoin\n\
         - admintools: 2.00 ms (10.0%), longest 2.00 ms in tick\n\
         - LabAPI bridge: 1.00 ms (5.0%), longest 1.00 ms in timers\n\
         100% is the 20.00 ms a tick may take."
    );
}

#[test]
fn plugins_of_more_than_a_minute_ago_are_forgotten() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    run(
        &mut rspark,
        start,
        50,
        |_| MS,
        &[cost("old", "tick", 1, MS, MS)],
    );
    assert!(rspark.plugins_text().contains("- old:"));
    let later = start + Duration::from_secs(1);
    run(&mut rspark, later, 50 * 61, |_| MS, &[]);
    assert_eq!(
        rspark.plugins_text(),
        "No plugin did anything in the last minute."
    );
    assert_eq!(rspark.seconds.len(), PLUGIN_SECONDS + 1);
}

#[test]
fn a_recording_ends_by_itself_and_only_one_runs() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    assert_eq!(
        rspark.start(start, Some(Duration::from_secs(2))),
        Ok(Duration::from_secs(2))
    );
    assert!(rspark.start(start, None).is_err());
    run(&mut rspark, start, 99, |_| MS, &[]);
    assert!(rspark.is_recording() && rspark.take_report().is_none());
    run(
        &mut rspark,
        start + Duration::from_millis(1980),
        1,
        |_| MS,
        &[],
    );
    assert!(!rspark.is_recording());
    let report = rspark.take_report().expect("the recording is over");
    assert_eq!(report.recording.ticks.len(), 100);
    assert_eq!(report.lasted, Duration::from_secs(2));

    let long = Duration::from_secs(1 << 40);
    assert_eq!(rspark.start(start, Some(long)), Ok(LONGEST_RECORDING));
    assert!(rspark.cancel() && !rspark.stop(start) && rspark.take_report().is_none());
}

fn report(busy: impl Fn(u64) -> u64, costs: &[Cost]) -> String {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    rspark.start(start, None).unwrap();
    run(&mut rspark, start, 500, busy, costs);
    rspark.stop(start + Duration::from_secs(10));
    rspark.take_report().unwrap().html(&Heading {
        date: "31.12.2026 04:00".to_owned(),
        version: "1.0".to_owned(),
    })
}

/// What one reads on the page, without the descriptions that wait for the pointer.
fn text_of(html: &str) -> String {
    let page = html.split_once("<body>").expect("a page").1;
    let mut out = String::new();
    for (index, piece) in page.split("<span class=\"info\">").enumerate() {
        let piece = match index {
            0 => piece,
            _ => {
                piece
                    .split_once("</span>")
                    .expect("the end of a description")
                    .1
            }
        };
        for piece in piece.split('<').filter_map(|tag| tag.split_once('>')) {
            let text = piece.1.trim();
            if !text.is_empty() {
                if !out.is_empty() {
                    out.push('|');
                }
                out.push_str(text);
            }
        }
    }
    out
}

#[test]
fn the_report_is_filled_and_names_the_slowest_ticks() {
    let html = report(
        |tick| if tick == 250 { 80 * MS } else { 2 * MS },
        &[cost("LabAPI/BetterCoin", "Events.OnDeath()", 1, MS, MS)],
    );
    assert!(!html.contains("{{") && !html.contains("}}"), "{html}");
    let text = text_of(&html);
    assert!(text.contains("TPS|50.0 of 50"), "{text}");
    assert!(text.contains("Slowest tick|80.00 ms"), "{text}");
    // It is over what a tick may take, and the bar says where that ends.
    assert!(
        text.contains("0:05|1|80.00 ms|Game|80.00 ms|Game|80.00 ms"),
        "{text}"
    );
    assert!(html.contains("<mark class=\"too-long\">80.00 ms</mark>"));
    assert!(html.contains("<u style=\"left: 25.0%\">"));
    assert_eq!(html.matches("class=\"hover\"").count(), 11);
    // The chart says at once what is under the pointer.
    assert_eq!(html.matches("class=\"tip\"").count(), 11);
    assert!(
        text.contains("0:05, 50 TPS|slowest|80.00 ms|average"),
        "{text}"
    );
    // All is closed at first.
    assert!(!html.contains(" open>"));
}

#[test]
fn names_of_plugins_cannot_bring_their_own_html() {
    let evil = "<script>alert('{{date}}')</script>";
    let html = report(|_| MS, &[cost(evil, evil, 1, MS, MS)]);
    assert!(!html.contains("<script"));
    assert!(html.contains("&lt;script&gt;alert(&#39;{{date}}&#39;)&lt;/script&gt;"));
    assert!(!html.contains("&amp;lt;"));
}

#[test]
fn a_second_without_ticks_is_in_the_chart_and_a_long_recording_fits_in_it() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 1);
    rspark.start(start, None).unwrap();
    for second in [0, 1, 5, 3599] {
        rspark.pass(game(MS));
        rspark.tick(start + Duration::from_secs(second), Vec::new());
    }
    let recording = rspark.recording.as_ref().unwrap();
    assert_eq!(recording.points.len(), 3600);
    assert_eq!(recording.points[3].ticks, 0);
    rspark.stop(start + Duration::from_secs(3600));
    let html = rspark.take_report().unwrap().html(&Heading {
        date: String::new(),
        version: String::new(),
    });
    assert_eq!(html.matches("class=\"hover\"").count(), 240);
}

#[test]
fn the_table_goes_from_the_tick_to_the_methods_of_a_plugin() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    rspark.start(start, None).unwrap();
    for second in 1..=2 {
        rspark.pass([6 * MS, 0, 0, 0, 4 * MS, 0, 0]);
        let costs = vec![
            cost("LabAPI/BetterCoin", "Events.OnDeath()", 2, 3 * MS, 2 * MS),
            cost("LabAPI/BetterCoin", "Events.Loop()", 1, MS, MS),
        ];
        rspark.tick(start + Duration::from_secs(second), costs);
    }
    rspark.stop(start + Duration::from_secs(2));
    let html = rspark.take_report().unwrap().html(&Heading {
        date: String::new(),
        version: String::new(),
    });
    let text = text_of(&html);
    assert!(
        text.contains("10.00 ms used|10.0 ms free of 20.0|"),
        "{text}"
    );
    assert!(
        text.contains(
            "|Game|60.0%|6.00 ms\
             |Plugins|40.0%|4.00 ms\
             |LabAPI|40.0%|4.00 ms|6|1.33 ms|2.00 ms\
             |BetterCoin|40.0%|4.00 ms|6|1.33 ms|2.00 ms\
             |Events.|OnDeath()|30.0%|3.00 ms|4|1.50 ms|2.00 ms\
             |Events.|Loop()|10.0%|1.00 ms|2|1.00 ms|1.00 ms|"
        ),
        "{text}"
    );
    let bars: Vec<&str> = html
        .split("<span class=\"bar\"><span style=\"width: ")
        .skip(1)
        .map(|bar| bar.split_once('%').expect("a width").0)
        .collect();
    assert_eq!(bars, ["60.0", "40.0", "100.0", "100.0", "75.0", "25.0"]);
    assert_eq!(
        html.matches("<details").count(),
        html.matches("</details>").count()
    );
}

#[test]
fn a_tick_that_takes_too_long_still_fits_in_its_bar() {
    let html = report(
        |_| 30 * MS,
        &[cost("LabAPI/Slow", "Slow.Tick()", 1, 6 * MS, 6 * MS)],
    );
    assert!(html.contains("10.0 ms more than the 20.0 it may take"));
    assert!(html.contains("<mark class=\"too-long\">6.00 ms</mark>"));
    assert!(html.contains("title=\"Game\" style=\"width: 100.00%\">Game</span>"));
}

/// 3 ms for an event, of which its method took 2, and a bridge that runs a LabAPI plugin.
fn both_hosts() -> Vec<Cost> {
    vec![
        cost("admintools", "player_spawned", 1, 3 * MS, 3 * MS),
        cost(
            "SLForge/admintools",
            "Events.OnSpawned()",
            1,
            2 * MS,
            2 * MS,
        ),
        cost(LABAPI_BRIDGE, "owner_work", 1, 6 * MS, 6 * MS),
        cost("SLForge/slforge.labapi", "LabApiPlugin.Update()", 1, MS, MS),
        cost("LabAPI/BetterCoin", "Coin.Loop()", 1, 4 * MS, 4 * MS),
    ]
}

#[test]
fn methods_of_slforge_plugins_are_named_and_count_once() {
    let mut costs = both_hosts();
    let before: u64 = 9 * MS;
    take_apart(&mut costs);
    assert_eq!(costs.iter().map(|cost| cost.total_ns).sum::<u64>(), before);
    assert_eq!(
        costs,
        [
            cost("admintools", "other", 1, MS, MS),
            cost("admintools", "Events.OnSpawned()", 1, 2 * MS, 2 * MS),
            cost(LABAPI_BRIDGE, "other", 1, MS, MS),
            cost(LABAPI_BRIDGE, "LabApiPlugin.Update()", 1, MS, MS),
            cost("LabAPI/BetterCoin", "Coin.Loop()", 1, 4 * MS, 4 * MS),
        ]
    );
    // Without a method there is still the event.
    let mut costs = vec![cost("old", "tick", 1, MS, MS)];
    take_apart(&mut costs);
    assert_eq!(costs, [cost("old", "tick", 1, MS, MS)]);
}

#[test]
fn plugins_of_labapi_and_slforge_are_in_groups_of_their_own() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    rspark.start(start, None).unwrap();
    for second in 1..=2 {
        rspark.pass([MS, 0, 0, 0, 9 * MS, 0, 0]);
        rspark.tick(start + Duration::from_secs(second), both_hosts());
    }
    rspark.stop(start + Duration::from_secs(2));
    let html = rspark.take_report().unwrap().html(&Heading {
        date: String::new(),
        version: String::new(),
    });
    let text = text_of(&html);
    assert!(
        text.contains(
            "|LabAPI|60.0%|6.00 ms|4|3.00 ms|4.00 ms\
             |BetterCoin|40.0%|4.00 ms|2|4.00 ms|4.00 ms\
             |Coin.|Loop()|40.0%|4.00 ms|2|4.00 ms|4.00 ms\
             |LabAPI bridge|20.0%|2.00 ms|2|2.00 ms|1.00 ms|"
        ),
        "{text}"
    );
    // The event and its method are one call.
    assert!(
        text.contains(
            "|SLForge|30.0%|3.00 ms|2|3.00 ms|2.00 ms\
             |admintools|30.0%|3.00 ms|2|3.00 ms|2.00 ms\
             |Events.|OnSpawned()|20.0%|2.00 ms|2|2.00 ms|2.00 ms\
             |other|10.0%|1.00 ms|2|1.00 ms|1.00 ms|"
        ),
        "{text}"
    );
    assert!(html.contains("class=\"slow labapi\""));
    assert!(text.contains("|BetterCoin|Coin.|Loop()|4.00 ms|"), "{text}");

    // A host without plugins is not there.
    let html = report(|_| 2 * MS, &[cost("LabAPI/BetterCoin", "A.B()", 1, MS, MS)]);
    assert!(html.contains("group labapi") && !html.contains("group slforge"));
}

#[test]
fn the_chart_names_what_a_tick_may_take_without_hiding_a_number_of_its_axis() {
    let label = |html: &str| {
        let before =
            html.split_once(" ms</text>\n    <line class=\"grid\" x1=\"52.0\" x2=\"52.0\"");
        let tag = before
            .expect("the label")
            .0
            .rsplit_once("<text ")
            .unwrap()
            .1;
        tag.to_owned()
    };
    // 20 ms is on the axis here and what a tick may take as well.
    let html = report(|tick| if tick == 250 { 38 * MS } else { MS }, &[]);
    assert!(html.contains(">20 ms</text>"));
    assert!(
        label(&html).starts_with("class=\"max limit-label\" x=\"852\""),
        "{}",
        label(&html)
    );
    assert!(label(&html).ends_with(">20"));
    assert!(html.contains(">too long</text>"));
}

#[test]
fn the_network_opens_to_receiving_and_sending() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    rspark.start(start, None).unwrap();
    for second in 1..=2 {
        rspark.pass([4 * MS, 0, 2 * MS, 0, 0, 0, 0]);
        rspark.pass([0, 0, MS, 3 * MS, 0, 0, 0]);
        rspark.tick(start + Duration::from_secs(second), Vec::new());
    }
    rspark.stop(start + Duration::from_secs(2));
    let html = rspark.take_report().unwrap().html(&Heading {
        date: String::new(),
        version: String::new(),
    });
    let text = text_of(&html);
    assert!(
        text.contains(
            "|Network|60.0%|6.00 ms|Receiving|30.0%|3.00 ms|Sending|30.0%|3.00 ms|Game|40.0%|4.00 ms|"
        ),
        "{text}"
    );
    // Both together are more than the game, so they are why a tick was slow.
    assert!(html.contains("class=\"slow network\""));
    // The game has nothing to open.
    assert!(html.contains("<div class=\"row part game\">"));
    // Without anything of the network it is not there.
    let html = report(|_| MS, &[]);
    assert!(!html.contains("row piece"));
}

/// Seconds with 50 passes of 0.5 ms and one tick, as an idle server makes them.
fn idle(rspark: &mut Rspark, start: Instant, passes: std::ops::Range<u64>) {
    for pass in passes {
        let now = start + Duration::from_millis((pass + 1) * 20);
        rspark.pass(game(MS / 2));
        let costs = vec![cost(LABAPI_BRIDGE, "owner_work", 1, MS / 4, MS / 4)];
        rspark.idle_pass(now, costs, pass % 50 == 49);
    }
}

#[test]
fn the_passes_of_an_idle_server_are_no_long_tick() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    rspark.start(start, None).unwrap();
    idle(&mut rspark, start, 0..500);
    let end = start + Duration::from_secs(10);
    let text = rspark.tps_text(end, true);
    assert!(text.contains("1.0 TPS, a tick takes 0.50 ms"), "{text}");
    assert!(rspark.plugins_text().contains("0.25 ms (1.2%)"));
    rspark.stop(end);
    let html = rspark.take_report().unwrap().html(&Heading {
        date: String::new(),
        version: String::new(),
    });
    assert!(html.contains("The server idled the whole time, as nobody was on."));
    assert!(html.contains("<strong>idle</strong>"));
    assert!(html.contains("<strong>0.50 ms</strong>"));
    assert!(html.contains(">0:03, idle</text>"));
    assert!(html.contains("0.50 ms used"));
    assert!(!html.contains("more than the"));
    assert!(!html.contains("<mark class=\"too-long\">0"));
}

#[test]
fn tps_leaves_out_the_time_the_server_idled() {
    let start = Instant::now();
    let mut rspark = Rspark::new(start, 50);
    rspark.start(start, None).unwrap();
    idle(&mut rspark, start, 0..249);
    for tick in 250..500 {
        rspark.pass(game(2 * MS));
        rspark.tick(start + Duration::from_millis(tick * 20 + 1), Vec::new());
    }
    rspark.stop(start + Duration::from_secs(10));
    let html = rspark.take_report().unwrap().html(&Heading {
        date: String::new(),
        version: String::new(),
    });
    assert!(html.contains("The server idled for 5 s, as nobody was on."));
    assert!(html.contains("<strong>50.0 of 50</strong>"));
    assert!(html.contains(">0:02, idle</text>") && html.contains(">0:07, 50 TPS</text>"));
    // Someone was on all the time.
    assert!(!report(|_| MS, &[]).contains("class=\"idle\""));
}
