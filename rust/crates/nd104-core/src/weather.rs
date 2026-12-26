//! Open-Meteo weather (no API key) and city search.
use crate::protocol::ForecastDay;
use serde_json::Value;

const UA: &str = "nd104/0.1";

fn get(url: &str) -> anyhow::Result<Value> {
    Ok(ureq::get(url).set("User-Agent", UA).timeout(std::time::Duration::from_secs(10)).call()?.into_json()?)
}

/// Screen icon for an Open-Meteo WMO weather code.
pub fn wmo_icon(code: i64, is_day: bool) -> u8 {
    match code {
        0 => if is_day { 0 } else { 6 },
        1 | 2 => if is_day { 2 } else { 7 },
        3 => if is_day { 1 } else { 7 },
        45 | 48 => 8,
        95 | 96 | 99 => 9,
        71 | 73 | 75 | 77 | 85 | 86 | 66 | 67 => 5,
        _ => 4,
    }
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct Now { pub current: f64, pub max: f64, pub min: f64, pub code: i64, pub is_day: bool }

pub fn fetch(lat: f64, lon: f64) -> anyhow::Result<Now> {
    let d = get(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}\
        &current=temperature_2m,weather_code,is_day&daily=temperature_2m_max,temperature_2m_min&timezone=auto&forecast_days=1"))?;
    let c = &d["current"];
    Ok(Now {
        current: c["temperature_2m"].as_f64().unwrap_or(0.0),
        max: d["daily"]["temperature_2m_max"][0].as_f64().unwrap_or(0.0),
        min: d["daily"]["temperature_2m_min"][0].as_f64().unwrap_or(0.0),
        code: c["weather_code"].as_i64().unwrap_or(0),
        is_day: c["is_day"].as_i64().unwrap_or(1) == 1,
    })
}

pub fn forecast(lat: f64, lon: f64, fahrenheit: bool) -> anyhow::Result<Vec<ForecastDay>> {
    let unit = if fahrenheit { "fahrenheit" } else { "celsius" };
    let d = get(&format!("https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}\
        &daily=weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max\
        &temperature_unit={unit}&timezone=auto&forecast_days=7"))?;
    let d = &d["daily"];
    let mut out = Vec::new();
    for (i, date) in d["time"].as_array().cloned().unwrap_or_default().iter().enumerate() {
        let name = if i == 0 { "Today".to_string() } else {
            chrono::NaiveDate::parse_from_str(date.as_str().unwrap_or(""), "%Y-%m-%d")
                .map(|x| x.format("%a").to_string()).unwrap_or_default()
        };
        out.push(ForecastDay {
            name,
            icon: wmo_icon(d["weather_code"][i].as_i64().unwrap_or(0), true),
            hi: d["temperature_2m_max"][i].as_f64().unwrap_or(0.0).round() as i32,
            lo: d["temperature_2m_min"][i].as_f64().unwrap_or(0.0).round() as i32,
            precip: d["precipitation_probability_max"][i].as_f64().unwrap_or(0.0) as u8,
        });
    }
    Ok(out)
}

#[derive(Clone, Debug)]
pub struct Place { pub name: String, pub lat: f64, pub lon: f64, pub detail: String }

/// City search. Returns rounded coordinates only (about 1 km) — enough for weather, not an address.
pub fn geocode(query: &str) -> anyhow::Result<Vec<Place>> {
    let q = url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>();
    let d = get(&format!("https://geocoding-api.open-meteo.com/v1/search?name={q}&count=8"))?;
    // a postal (ZIP) code exists in several countries: places that really have exactly that code come first
    let mut res = d["results"].as_array().cloned().unwrap_or_default();
    let code = query.trim();
    res.sort_by_key(|r| !r["postcodes"].as_array().is_some_and(|p| p.iter().any(|c| c.as_str() == Some(code))));
    Ok(res.iter().map(|r| Place {
        name: r["name"].as_str().unwrap_or("").to_string(),
        lat: (r["latitude"].as_f64().unwrap_or(0.0) * 100.0).round() / 100.0,
        lon: (r["longitude"].as_f64().unwrap_or(0.0) * 100.0).round() / 100.0,
        detail: [r["admin1"].as_str(), r["country"].as_str()].iter().flatten().cloned().collect::<Vec<_>>().join(", "),
    }).collect())
}
