// SPDX-License-Identifier: GPL-3.0-or-later
//! Made-up repos and measurements, for tests and pictures. No brand, model or curve in here is real.

use percent_encoding::percent_decode_str;
use squig_repo::http::{Request, Response, Transport, TransportError};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use url::Url;

/// A link to the sample repo with a target and a headphone.
pub const LINK: &str = "https://sample.squig.link/?share=Studio_Target,Aurora_One_Leather";

const CONFIG: &str = r#"
const init_phones = ["Studio Target", "Aurora One Leather"],
      DIR = "data/",
      default_channels = ["L", "R"],
      default_normalization = "dB",
      default_norm_db = 60,
      default_y_scale = "40db",
      default_DF_name = "Diffuse Field",
      default_tilt = -0.8,
      default_bass_shelf = 4,
      dfBaseline = true,
      tiltableTargets = ["Diffuse Field", "Living Room"],
      compTargets = ["Coupler Difference"],
      allowSquigDownload = true,
      preference_bounds_name = "Preference Bounds",
      preference_bounds_dir = "data/pref_bounds/";
const targets = [
    { type: "Neutral", files: ["Studio", "Living Room", "Diffuse Field"] },
    { type: "Preference", files: ["Warm Evening", "Bright Morning"] }
];
"#;

const PHONE_BOOK: &str = r#"[
  {"name": "Aurora", "phones": [
    {"name": "One", "file": ["Aurora One Leather", "Aurora One Velour"], "suffix": ["(Leather Pads)", "(Velour Pads)"],
     "reviewScore": "4", "price": "$249", "reviewLink": "https://example.org/aurora-one", "shopLink": "https://example.org/shop"},
    {"name": "Two Pro", "file": "Aurora Two Pro", "reviewScore": "5", "price": "$499"},
    "Mini"
  ]},
  {"name": "Birchwood", "phones": ["B-20", "B-40 Closed", "Studio 7", {"name": "Traveller", "file": "Birchwood Traveller", "price": "$89"}]},
  {"name": "Cobalt Audio", "suffix": "", "phones": ["Deep Field", "Horizon", "Horizon Max", "Tide"]},
  {"name": "Fjord", "phones": ["Nord", "Sund", "Vik II"]},
  {"name": "Hinterland", "phones": ["Fern", "Moss", "Moss Wireless", "Pine Open"]},
  {"name": "Meridian Lab", "phones": ["Reference 1", "Reference 2"]},
  {"name": "Östra", "phones": ["Ljus", "Mörk"]},
  {"name": "Paper Crane", "phones": ["Origami", "Origami SE", "Vellum"]},
  {"name": "Tanuki", "phones": ["DX", "Forest", "Teapot"]}
]"#;

const SITES: &str = r#"[
  {"username": "sample", "name": "Sample Lab", "urlType": "subdomain", "dbs": [{"type": "Headphones", "folder": "/"}]},
  {"username": "earlobe", "name": "Earlobe Archive", "urlType": "subdomain",
   "dbs": [{"type": "IEMs", "folder": "/"}, {"type": "Earbuds", "folder": "/buds/"}]},
  {"username": "quietroom", "name": "Quiet Room", "urlType": "subdomain", "dbs": [{"type": "IEMs", "folder": "/"}]},
  {"username": "closed", "name": "Closed Doors", "urlType": "subdomain", "dbs": [{"type": "IEMs", "folder": "/"}]},
  {"username": "northbench", "name": "North Bench", "urlType": "subdomain", "dbs": [{"type": "5128", "folder": "/5128/"}]}
]"#;

/// Answers requests from memory.
#[derive(Debug, Clone, Copy)]
pub struct SampleSite;

impl Transport for SampleSite {
    fn fetch(&self, request: &Request) -> Result<Response, TransportError> {
        let unknown = || TransportError::Unreachable("sample data".to_owned());
        let url = Url::parse(&request.url).map_err(|_| unknown())?;
        let host = url.host_str().unwrap_or_default();
        let body = match (host, url.path()) {
            ("closed.squig.link", _) => return Ok(answer(request, 403, String::new())),
            (_, "/squigsites.json") => Some(SITES.to_owned()),
            ("sample.squig.link", path) => page(path),
            _ => return Err(unknown()),
        };
        Ok(match body {
            Some(body) => answer(request, 200, body),
            None => answer(request, 404, String::new()),
        })
    }
}

fn answer(request: &Request, status: u16, body: String) -> Response {
    Response {
        status,
        url: request.url.clone(),
        body: body.into_bytes(),
        ..Response::default()
    }
}

fn page(path: &str) -> Option<String> {
    let name = percent_decode_str(path).decode_utf8_lossy();
    let file = name.rsplit('/').next()?;
    match name.as_ref() {
        "/" => Some(r#"<script src="config.js"></script>"#.to_owned()),
        "/config.js" => Some(CONFIG.to_owned()),
        "/data/phone_book.json" => Some(PHONE_BOOK.to_owned()),
        // One model has a measurement of the left side only, and one has none.
        "/data/Mini R.txt" | "/data/Teapot L.txt" | "/data/Teapot R.txt" => None,
        _ => measurement(file.strip_suffix(".txt")?),
    }
}

/// A bump of `gain` dB at `freq`, `width` octaves wide.
type Bump = (f64, f64, f64);

/// The rise that an ear adds.
const EAR: [Bump; 3] = [(3000.0, 11.0, 0.9), (1500.0, 2.5, 0.8), (9000.0, 3.0, 0.5)];

fn target(name: &str) -> Option<(f64, Vec<Bump>)> {
    let bumps: BTreeMap<&str, (f64, Vec<Bump>)> = BTreeMap::from([
        (
            "Studio",
            (0.0, vec![(30.0, 5.0, 1.6), (12000.0, -3.0, 0.9)]),
        ),
        (
            "Living Room",
            (-0.4, vec![(25.0, 7.5, 1.9), (11000.0, -4.0, 1.0)]),
        ),
        ("Diffuse Field", (0.0, vec![])),
        (
            "Coupler Difference",
            (0.0, vec![(8000.0, 3.0, 0.7), (60.0, -1.5, 1.2)]),
        ),
        ("Warm Evening", (-0.8, vec![(40.0, 7.0, 2.0)])),
        (
            "Bright Morning",
            (0.3, vec![(25.0, 3.0, 1.2), (7000.0, 2.0, 0.8)]),
        ),
    ]);
    bumps.get(name).cloned()
}

/// The text of a measurement file. The same name always gives the same curve.
fn measurement(name: &str) -> Option<String> {
    let curve = if let Some(name) = name.strip_suffix(" Target") {
        let (tilt, bumps) = target(name)?;
        let ear = if name == "Coupler Difference" {
            Vec::new()
        } else {
            EAR.to_vec()
        };
        (tilt, [bumps, ear].concat())
    } else if name.starts_with("Preference Bounds") {
        let up = if name.ends_with(" L") { 1.0 } else { -1.0 };
        (
            0.0,
            vec![(20.0, 4.0 * up + 3.0, 2.5), (12000.0, 4.0 * up - 1.0, 2.0)],
        )
    } else {
        let model = name.strip_suffix(" L").or(name.strip_suffix(" R"))?;
        let mut random = Random::new(model);
        let mut bumps = EAR.to_vec();
        bumps.push((35.0, random.between(-7.0, 6.0), random.between(0.8, 1.6)));
        bumps.push((150.0, random.between(-1.0, 4.0), 1.0));
        for _ in 0..5 {
            let freq = 300.0 * 2_f64.powf(random.between(0.0, 5.6));
            let width = random.between(0.12, 0.6);
            bumps.push((freq, random.between(-4.5, 4.5), width));
        }
        if name.ends_with(" R") {
            let mut random = Random::new(name);
            bumps.push((250.0, random.between(-0.6, 0.6), 1.2));
            bumps.push((6000.0, random.between(-1.6, 1.6), 0.4));
        }
        (random.between(-0.5, 0.3), bumps)
    };
    let (tilt, bumps) = curve;
    let mut text = String::from("* made-up data\n");
    for n in 0..=480 {
        let freq = 20.0 * 2_f64.powf(f64::from(n) / 48.0);
        let level: f64 = bumps
            .iter()
            .map(|&(center, gain, width)| {
                let distance = (freq / center).log2() / width;
                gain * (-distance * distance).exp()
            })
            .sum();
        let level = 75.0 + level + tilt * (freq / 1000.0).log2();
        let _ = writeln!(text, "{freq:.3}\t{level:.3}");
    }
    Some(text)
}

/// Numbers that depend only on a name.
struct Random(u64);

impl Random {
    fn new(seed: &str) -> Self {
        let hash = seed.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
        });
        Self(hash)
    }

    fn between(&mut self, low: f64, high: f64) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        low + (high - low) * (self.0 % 10_000) as f64 / 10_000.0
    }
}
