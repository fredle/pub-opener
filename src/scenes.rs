//! Made-up publications for the Store screenshots: a garden club
//! newsletter drawn as page SVG, so the screenshots show the real viewer
//! with believable pages and no third-party content.

use std::fmt::Write as _;

use crate::pubdoc::{Document, Notes, Page};

const W: f32 = 612.0;
const H: f32 = 792.0;
const GREEN: &str = "#2f6b4f";
const INK: &str = "#24282b";

fn text(out: &mut String, x: f32, y: f32, size: f32, font: &str, color: &str, extra: &str, lines: &[&str], leading: f32) {
    for (i, line) in lines.iter().enumerate() {
        let _ = writeln!(
            out,
            "<text x=\"{x}\" y=\"{}\" font-family=\"{font}\" font-size=\"{size}\" fill=\"{color}\" {extra}>{}</text>",
            y + i as f32 * leading,
            crate::pubdoc::esc(line)
        );
    }
}

fn body(out: &mut String, x: f32, y: f32, lines: &[&str]) {
    text(out, x, y, 10.5, "Segoe UI", INK, "", lines, 15.0);
}

fn heading(out: &mut String, x: f32, y: f32, s: &str) {
    text(out, x, y, 19.0, "Georgia", GREEN, "font-weight=\"bold\"", &[s], 0.0);
}

/// A drawn picture of flowers in a pot, inside `(x, y, w, h)`.
fn flowers(out: &mut String, x: f32, y: f32, w: f32, h: f32) {
    let _ = writeln!(out, "<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" fill=\"#e7f1e8\"/>");
    let _ = writeln!(out, "<rect x=\"{x}\" y=\"{}\" width=\"{w}\" height=\"{}\" fill=\"#cfe3d1\"/>", y + h * 0.72, h * 0.28);
    let pot_x = x + w / 2.0;
    let pot_y = y + h * 0.62;
    let _ = writeln!(
        out,
        "<path d=\"M{} {} L{} {} L{} {} L{} {} Z\" fill=\"#c8714a\"/>",
        pot_x - 34.0,
        pot_y,
        pot_x + 34.0,
        pot_y,
        pot_x + 26.0,
        pot_y + 46.0,
        pot_x - 26.0,
        pot_y + 46.0
    );
    let blooms = [(-30.0, -70.0, "#e86a92"), (0.0, -96.0, "#f2b33d"), (28.0, -64.0, "#b05fc4"), (-8.0, -50.0, "#e86a92"), (40.0, -98.0, "#f08a5d")];
    for (dx, dy, color) in blooms {
        let (cx, cy) = (pot_x + dx, pot_y + dy);
        let _ = writeln!(out, "<path d=\"M{pot_x} {pot_y} Q{} {} {cx} {cy}\" stroke=\"#3f7f4f\" stroke-width=\"3\" fill=\"none\"/>", pot_x + dx * 0.2, pot_y + dy * 0.5);
        for k in 0..6 {
            let a = k as f32 * std::f32::consts::PI / 3.0;
            let _ = writeln!(out, "<circle cx=\"{}\" cy=\"{}\" r=\"8\" fill=\"{color}\"/>", cx + a.cos() * 9.0, cy + a.sin() * 9.0);
        }
        let _ = writeln!(out, "<circle cx=\"{cx}\" cy=\"{cy}\" r=\"6\" fill=\"#fff3c4\"/>");
    }
    let leaves = [(-22.0, -24.0), (20.0, -30.0)];
    for (dx, dy) in leaves {
        let _ = writeln!(out, "<ellipse cx=\"{}\" cy=\"{}\" rx=\"14\" ry=\"6\" fill=\"#5c9b62\" transform=\"rotate({} {} {})\"/>", pot_x + dx, pot_y + dy, if dx < 0.0 { 25 } else { -25 }, pot_x + dx, pot_y + dy);
    }
}

fn page(svg_body: String, text_content: &str) -> Page {
    Page {
        width: W,
        height: H,
        svg: format!(
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{W}\" height=\"{H}\" viewBox=\"0 0 {W} {H}\">\n<rect width=\"{W}\" height=\"{H}\" fill=\"#ffffff\"/>\n{svg_body}</svg>\n"
        ),
        text: text_content.to_owned(),
        notes: Notes::default(),
    }
}

fn band(out: &mut String, title: &str, sub: &str) {
    let _ = writeln!(out, "<rect width=\"{W}\" height=\"112\" fill=\"{GREEN}\"/>");
    let _ = writeln!(out, "<rect y=\"112\" width=\"{W}\" height=\"6\" fill=\"#f2b33d\"/>");
    text(out, 40.0, 64.0, 34.0, "Georgia", "#ffffff", "font-weight=\"bold\"", &[title], 0.0);
    text(out, 42.0, 92.0, 13.0, "Segoe UI", "#d9ecdf", "", &[sub], 0.0);
}

fn footer(out: &mut String, n: usize) {
    let _ = writeln!(out, "<rect x=\"40\" y=\"748\" width=\"532\" height=\"1\" fill=\"#c9d6cc\"/>");
    text(out, 40.0, 766.0, 9.0, "Segoe UI", "#5b6b60", "", &["Riverside Garden Club  ·  Spring newsletter"], 0.0);
    text(out, 560.0, 766.0, 9.0, "Segoe UI", "#5b6b60", "", &[&n.to_string()], 0.0);
}

fn page_one() -> Page {
    let mut o = String::new();
    band(&mut o, "Riverside Garden Club", "Spring newsletter  ·  April  ·  Issue 42");
    heading(&mut o, 40.0, 158.0, "Seed swap on 12 April");
    body(&mut o, 40.0, 182.0, &[
        "Bring your spare seeds, cuttings and seedlings",
        "to the church hall from 10 until 12. Label what",
        "you bring with the variety and the year it was",
        "saved. Tea, coffee and Margaret's lemon cake",
        "will be on the table by the door.",
        "",
        "Last year we swapped more than 300 packets,",
        "and the tomato table ran out before eleven.",
        "This year there will be two tables for tomatoes",
        "and a new one for herbs.",
    ]);
    heading(&mut o, 40.0, 352.0, "Pond clearing day");
    body(&mut o, 40.0, 376.0, &[
        "The wildlife pond needs its spring tidy. We will",
        "start at 9 on Saturday 26 April. Wear boots and",
        "bring gloves; nets and buckets are provided.",
        "Frogspawn will be moved to the holding tank",
        "first, so please do not start early.",
    ]);
    flowers(&mut o, 322.0, 146.0, 250.0, 200.0);
    text(&mut o, 322.0, 362.0, 9.5, "Georgia", "#4b5a50", "font-style=\"italic\"", &["Tulips and wallflowers in the front border, March"], 0.0);
    let _ = writeln!(o, "<rect x=\"322\" y=\"386\" width=\"250\" height=\"190\" rx=\"6\" fill=\"#f6f1e4\"/>");
    text(&mut o, 338.0, 414.0, 14.0, "Georgia", GREEN, "font-weight=\"bold\"", &["Dates for your diary"], 0.0);
    let dates = [("12 Apr", "Seed swap, church hall"), ("26 Apr", "Pond clearing day"), ("3 May", "Plant sale on the green"), ("17 May", "Coach trip to Wisley"), ("7 Jun", "Open gardens weekend")];
    for (i, (d, what)) in dates.iter().enumerate() {
        let y = 442.0 + i as f32 * 24.0;
        text(&mut o, 338.0, y, 10.5, "Segoe UI", GREEN, "font-weight=\"bold\"", &[d], 0.0);
        text(&mut o, 392.0, y, 10.5, "Segoe UI", INK, "", &[what], 0.0);
    }
    heading(&mut o, 40.0, 488.0, "From the chair");
    body(&mut o, 40.0, 512.0, &[
        "What a winter. The allotments flooded twice,",
        "the shed roof finally gave up, and yet the",
        "snowdrops by the gate came up as if nothing",
        "had happened. Thank you to everyone who came",
        "to the January work party and to the Parish",
        "Council for the grant towards the new roof.",
        "",
        "This spring we welcome eleven new members.",
        "If you see an unfamiliar face at the seed",
        "swap, please say hello.",
    ]);
    text(&mut o, 190.0, 680.0, 10.5, "Georgia", GREEN, "font-style=\"italic\"", &["Ann Holloway, chair"], 0.0);
    let _ = writeln!(o, "<rect x=\"322\" y=\"596\" width=\"250\" height=\"132\" fill=\"none\" stroke=\"{GREEN}\" stroke-width=\"1.5\"/>");
    text(&mut o, 338.0, 622.0, 13.0, "Georgia", GREEN, "font-weight=\"bold\"", &["Inside this issue"], 0.0);
    body(&mut o, 338.0, 646.0, &["Volunteer rota for May  ·  2", "Growing sweet peas  ·  3", "Recipe: rhubarb crumble  ·  3", "Membership renewal  ·  4"]);
    footer(&mut o, 1);
    page(o, "Riverside Garden Club\nSpring newsletter\nSeed swap on 12 April\n")
}

fn page_two() -> Page {
    let mut o = String::new();
    heading(&mut o, 40.0, 64.0, "Volunteer rota for May");
    body(&mut o, 40.0, 90.0, &["Thank you for signing up. If you cannot make your slot, swap with someone on the list and tell Peter."]);
    let rows = [("Date", "Watering", "Shop", "Tea urn"), ("3 May", "J. Patel", "S. Okafor", "M. Byrne"), ("10 May", "R. Lewis", "A. Holloway", "K. Chen"), ("17 May", "Coach trip", "Coach trip", "Coach trip"), ("24 May", "D. Evans", "P. Morgan", "L. Novak"), ("31 May", "T. Walsh", "J. Patel", "S. Okafor")];
    for (i, (a, b, c, d)) in rows.iter().enumerate() {
        let y = 116.0 + i as f32 * 28.0;
        if i == 0 {
            let _ = writeln!(o, "<rect x=\"40\" y=\"{y}\" width=\"532\" height=\"28\" fill=\"{GREEN}\"/>");
        } else if i % 2 == 0 {
            let _ = writeln!(o, "<rect x=\"40\" y=\"{y}\" width=\"532\" height=\"28\" fill=\"#eef5ef\"/>");
        }
        let color = if i == 0 { "#ffffff" } else { INK };
        let weight = if i == 0 { "font-weight=\"bold\"" } else { "" };
        for (j, cell) in [a, b, c, d].iter().enumerate() {
            text(&mut o, 52.0 + j as f32 * 133.0, y + 18.0, 10.5, "Segoe UI", color, weight, &[cell], 0.0);
        }
    }
    heading(&mut o, 40.0, 322.0, "The new shed roof");
    body(&mut o, 40.0, 346.0, &[
        "Work starts on 6 May and should take a week.",
        "The tool store will be in the green container",
        "by the compost bays until then; the code is",
        "on the noticeboard. Please put tools back",
        "clean and dry.",
    ]);
    flowers(&mut o, 322.0, 304.0, 250.0, 170.0);
    heading(&mut o, 40.0, 470.0, "Lost and found");
    body(&mut o, 40.0, 494.0, &["A pair of green gloves (left on the bench by plot 14)", "and a blue trowel with a taped handle. Ask Ken."]);
    footer(&mut o, 2);
    page(o, "Volunteer rota for May\n")
}

fn page_three() -> Page {
    let mut o = String::new();
    heading(&mut o, 40.0, 64.0, "Growing sweet peas");
    flowers(&mut o, 40.0, 84.0, 532.0, 200.0);
    body(&mut o, 40.0, 316.0, &[
        "Sow in deep pots in autumn or now, two seeds to a pot. Pinch out the tips when",
        "the plants have three pairs of leaves, and plant out after the last frost. Pick",
        "often: the more you cut, the more flowers you get.",
    ]);
    heading(&mut o, 40.0, 392.0, "Recipe: rhubarb crumble");
    body(&mut o, 40.0, 416.0, &[
        "600 g rhubarb, cut into short lengths",
        "80 g caster sugar and a little orange zest",
        "For the topping: 150 g flour, 100 g butter,",
        "75 g demerara sugar, a handful of oats",
        "",
        "Bake at 190 °C for 35 minutes until golden.",
    ]);
    footer(&mut o, 3);
    page(o, "Growing sweet peas\n")
}

fn page_four() -> Page {
    let mut o = String::new();
    band(&mut o, "Membership renewal", "2025 season  ·  £12 a household");
    body(&mut o, 40.0, 158.0, &["Fill in this form and hand it to Peter at any club event, or post it through the door of 4 Mill Lane."]);
    let fields = ["Name", "Address", "", "Telephone", "Email"];
    for (i, f) in fields.iter().enumerate() {
        let y = 196.0 + i as f32 * 40.0;
        text(&mut o, 40.0, y, 11.0, "Segoe UI", INK, "", &[f], 0.0);
        let _ = writeln!(o, "<rect x=\"130\" y=\"{}\" width=\"442\" height=\"1\" fill=\"#8a9a90\"/>", y + 4.0);
    }
    footer(&mut o, 4);
    page(o, "Membership renewal\n")
}

/// The four-page newsletter the screenshots open.
pub fn newsletter() -> Document {
    Document {
        pages: vec![page_one(), page_two(), page_three(), page_four()],
    }
}

/// Files in the made-up folder converted in the batch screenshots, and
/// the page count each gives (None: the file fails).
pub const BATCH_FILES: &[(&str, Option<usize>)] = &[
    ("Bulletins\\2019-03-03 Sunday bulletin.pub", Some(4)),
    ("Bulletins\\2019-03-10 Sunday bulletin.pub", Some(4)),
    ("Bulletins\\2019-03-17 Mothering Sunday.pub", Some(6)),
    ("Bulletins\\2019-04-21 Easter Day.pub", Some(8)),
    ("Flyers\\Harvest supper.pub", Some(1)),
    ("Flyers\\Christmas fair poster.pub", Some(1)),
    ("Flyers\\Old minutes (2009).pub", None),
    ("Newsletters\\Parish news summer 2018.pub", Some(12)),
    ("Newsletters\\Parish news autumn 2018.pub", Some(12)),
    ("Newsletters\\Parish news winter 2018.pub", Some(16)),
    ("Newsletters\\Parish news spring 2019.pub", Some(12)),
    ("Notices\\Bell ringing practice.pub", Some(1)),
    ("Notices\\Churchyard working party.pub", Some(1)),
    ("Notices\\Lent lunches 2019.pub", Some(2)),
    ("Raffle tickets.pub", Some(2)),
    ("Rota for flowers and brass.pub", Some(1)),
];
